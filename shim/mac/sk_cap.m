// macOS sender glue: ScreenCaptureKit capture -> VideoToolbox HEVC -> a small queue.
// The language side only pulls finished access units with sk_cap_next().
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <VideoToolbox/VideoToolbox.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include "../sk_shim.h"

typedef struct { uint8_t *data; size_t len; uint64_t capture_us, encoded_us; int key; } sk_frame;
#define SK_QCAP 8
static sk_frame g_q[SK_QCAP];
static int g_qhead, g_qlen;
static pthread_mutex_t g_mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_cv = PTHREAD_COND_INITIALIZER;
static atomic_int g_want_idr, g_stopped;
static VTCompressionSessionRef g_vt;
static SCStream *g_stream;
static dispatch_queue_t g_queue;
static CVImageBufferRef g_last_pb; // touched only on g_queue
static int64_t g_last_pts_value;
static int g_h264, g_timeline, g_flush;
typedef struct { uint64_t capture_us, callback_us; } sk_tag;
static _Atomic uint64_t g_stat_n, g_stat_deliver_us, g_stat_encode_us;

static void sk_push(uint8_t *data, size_t len, uint64_t capture_us, int key) {
    pthread_mutex_lock(&g_mu);
    if (g_qlen == SK_QCAP) {
        // The consumer fell behind: the reference chain is broken, start over from a keyframe.
        for (int i = 0; i < g_qlen; i++) free(g_q[(g_qhead + i) % SK_QCAP].data);
        g_qhead = 0; g_qlen = 0;
        if (!key) { free(data); atomic_store(&g_want_idr, 1); pthread_mutex_unlock(&g_mu); return; }
    }
    sk_frame *f = &g_q[(g_qhead + g_qlen) % SK_QCAP];
    f->data = data; f->len = len; f->capture_us = capture_us; f->encoded_us = sk_now_us(); f->key = key;
    g_qlen++;
    pthread_cond_signal(&g_cv);
    pthread_mutex_unlock(&g_mu);
}

static void sk_vt_out(void *refcon, void *src, OSStatus status, VTEncodeInfoFlags flags, CMSampleBufferRef sb) {
    (void)refcon; (void)flags;
    if (status != noErr || !sb || !CMSampleBufferDataIsReady(sb)) return;
    sk_tag *tag = (sk_tag *)src;
    uint64_t capture_us = tag->capture_us;
    atomic_fetch_add(&g_stat_n, 1);
    atomic_fetch_add(&g_stat_deliver_us, tag->callback_us - tag->capture_us);
    atomic_fetch_add(&g_stat_encode_us, sk_now_us() - tag->callback_us);
    free(tag);
    int key = 1;
    CFArrayRef atts = CMSampleBufferGetSampleAttachmentsArray(sb, false);
    if (atts && CFArrayGetCount(atts) > 0) {
        CFDictionaryRef d = CFArrayGetValueAtIndex(atts, 0);
        CFBooleanRef notSync = CFDictionaryGetValue(d, kCMSampleAttachmentKey_NotSync);
        if (notSync && CFBooleanGetValue(notSync)) key = 0;
    }
    CMBlockBufferRef bb = CMSampleBufferGetDataBuffer(sb);
    size_t total = CMBlockBufferGetDataLength(bb);
    uint8_t *out = malloc(total + 1024);
    size_t n = 0;
    if (key) {
        CMFormatDescriptionRef fmt = CMSampleBufferGetFormatDescription(sb);
        size_t count = 0;
        if (g_h264) CMVideoFormatDescriptionGetH264ParameterSetAtIndex(fmt, 0, NULL, NULL, &count, NULL);
        else CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(fmt, 0, NULL, NULL, &count, NULL);
        for (size_t i = 0; i < count; i++) {
            const uint8_t *p = NULL; size_t sz = 0;
            OSStatus ps = g_h264 ? CMVideoFormatDescriptionGetH264ParameterSetAtIndex(fmt, i, &p, &sz, NULL, NULL) : CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(fmt, i, &p, &sz, NULL, NULL);
            if (ps != noErr) continue;
            if (n + 4 + sz > 1024) break;
            out[n] = 0; out[n + 1] = 0; out[n + 2] = 0; out[n + 3] = 1; n += 4;
            memcpy(out + n, p, sz); n += sz;
        }
    }
    if (CMBlockBufferCopyDataBytes(bb, 0, total, out + n) != noErr) { free(out); return; }
    // Length-prefixed NAL units -> Annex B start codes (same 4 bytes, rewritten in place).
    size_t off = 0;
    while (off + 4 <= total) {
        uint8_t *p = out + n + off;
        uint32_t len = ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
        p[0] = 0; p[1] = 0; p[2] = 0; p[3] = 1;
        off += 4 + (size_t)len;
    }
    sk_push(out, n + total, capture_us, key);
}

static void sk_encode(CVImageBufferRef pb, CMTime pts, uint64_t capture_us, int force_key) {
    if (g_timeline > 0) pts = CMTimeMake(g_last_pts_value + 1, g_timeline);
    if (pts.value <= g_last_pts_value) pts.value = g_last_pts_value + 1;
    g_last_pts_value = pts.value;
    CFDictionaryRef props = NULL;
    if (force_key) {
        const void *k[] = { kVTEncodeFrameOptionKey_ForceKeyFrame };
        const void *v[] = { kCFBooleanTrue };
        props = CFDictionaryCreate(NULL, k, v, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    }
    sk_tag *tag = malloc(sizeof *tag);
    tag->capture_us = capture_us; tag->callback_us = sk_now_us();
    if (VTCompressionSessionEncodeFrame(g_vt, pb, pts, kCMTimeInvalid, props, tag, NULL) != noErr) free(tag);
    else if (g_flush) VTCompressionSessionCompleteFrames(g_vt, kCMTimeInvalid);
    if (props) CFRelease(props);
}

// Experiment knobs: encode on a thread of our own (SK_ENC_THREAD), task timer/throughput tier (SK_LATQOS), task role (SK_ROLE).
#include <mach/mach.h>
#include <mach/task_policy.h>
#include <pthread/qos.h>
static dispatch_semaphore_t g_enc_sem;
static CVImageBufferRef g_enc_pb; static CMTime g_enc_pts; static uint64_t g_enc_cap;
static void *sk_enc_thread(void *arg) {
    (void)arg;
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    for (;;) {
        dispatch_semaphore_wait(g_enc_sem, DISPATCH_TIME_FOREVER);
        pthread_mutex_lock(&g_mu);
        CVImageBufferRef pb = g_enc_pb; g_enc_pb = NULL; CMTime pts = g_enc_pts; uint64_t cap = g_enc_cap;
        pthread_mutex_unlock(&g_mu);
        if (!pb || atomic_load(&g_stopped)) { if (pb) CVBufferRelease(pb); continue; }
        sk_encode(pb, pts, cap, atomic_exchange(&g_want_idr, 0));
        CVBufferRelease(pb);
    }
    return NULL;
}
static void sk_policy(void) {
    if (getenv("SK_LATQOS")) {
        struct task_qos_policy q = { LATENCY_QOS_TIER_0, THROUGHPUT_QOS_TIER_0 };
        fprintf(stderr, "sk: task latency/throughput tier 0 -> %d\n", task_policy_set(mach_task_self(), TASK_OVERRIDE_QOS_POLICY, (task_policy_t)&q, TASK_QOS_POLICY_COUNT));
    }
    if (getenv("SK_ROLE")) {
        struct task_category_policy c = { TASK_FOREGROUND_APPLICATION };
        fprintf(stderr, "sk: task role foreground -> %d\n", task_policy_set(mach_task_self(), TASK_CATEGORY_POLICY, (task_policy_t)&c, TASK_CATEGORY_POLICY_COUNT));
    }
    if (getenv("SK_ENC_THREAD") && !g_enc_sem) { g_enc_sem = dispatch_semaphore_create(0); pthread_t t; pthread_create(&t, NULL, sk_enc_thread, NULL); }
}

@interface SkOutput : NSObject <SCStreamOutput, SCStreamDelegate>
@end
@implementation SkOutput
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sb ofType:(SCStreamOutputType)type {
    if (type != SCStreamOutputTypeScreen || atomic_load(&g_stopped)) return;
    CFArrayRef atts = CMSampleBufferGetSampleAttachmentsArray(sb, false);
    if (!atts || CFArrayGetCount(atts) == 0) return;
    NSDictionary *info = (__bridge NSDictionary *)CFArrayGetValueAtIndex(atts, 0);
    NSNumber *st = info[SCStreamFrameInfoStatus];
    if (!st || st.integerValue != SCFrameStatusComplete) return;
    CVImageBufferRef pb = CMSampleBufferGetImageBuffer(sb);
    if (!pb) return;
    static int told;
    if (!told && getenv("SK_CAP_TELL")) { told = 1; OSType f = CVPixelBufferGetPixelFormatType(pb); fprintf(stderr, "sk: captured %zux%zu format %c%c%c%c iosurface=%d\n", CVPixelBufferGetWidth(pb), CVPixelBufferGetHeight(pb), (char)(f >> 24), (char)(f >> 16), (char)(f >> 8), (char)f, CVPixelBufferGetIOSurface(pb) != NULL); }
    CMTime pts = CMSampleBufferGetPresentationTimeStamp(sb);
    double age = CMTimeGetSeconds(CMTimeSubtract(CMClockGetTime(CMClockGetHostTimeClock()), pts));
    uint64_t now = sk_now_us();
    uint64_t capture_us = (age > 0 && age < 1.0) ? now - (uint64_t)(age * 1e6) : now;
    if (g_last_pb) CVBufferRelease(g_last_pb);
    g_last_pb = CVBufferRetain(pb);
    if (g_enc_sem) {
        pthread_mutex_lock(&g_mu);
        if (g_enc_pb) CVBufferRelease(g_enc_pb);
        g_enc_pb = CVBufferRetain(pb); g_enc_pts = pts; g_enc_cap = capture_us;
        pthread_mutex_unlock(&g_mu);
        dispatch_semaphore_signal(g_enc_sem);
        return;
    }
    sk_encode(pb, pts, capture_us, atomic_exchange(&g_want_idr, 0));
}
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    fprintf(stderr, "sk: capture stopped: %s\n", error.localizedDescription.UTF8String);
    atomic_store(&g_stopped, 1);
    pthread_mutex_lock(&g_mu); pthread_cond_broadcast(&g_cv); pthread_mutex_unlock(&g_mu);
}
@end
static SkOutput *g_out;

static void sk_set(CFStringRef key, CFTypeRef value) {
    OSStatus s = VTSessionSetProperty(g_vt, key, value);
    if (s != noErr) fprintf(stderr, "sk: encoder property %s refused (%d)\n", CFStringGetCStringPtr(key, kCFStringEncodingUTF8) ?: "?", (int)s);
}

int sk_cap_running(void) { return g_stream != nil && !atomic_load(&g_stopped); }

int sk_cap_start(int width, int height, int fps, int bitrate_kbps) {
    @autoreleasepool {
        sk_policy();
        if (g_stream) return -5; // already running: stop first
        atomic_store(&g_stopped, 0); atomic_store(&g_want_idr, 0);
        atomic_store(&g_stat_n, 0); atomic_store(&g_stat_deliver_us, 0); atomic_store(&g_stat_encode_us, 0);
        g_last_pts_value = 0;
        __block SCDisplay *display = nil;
        __block NSError *err = nil;
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *c, NSError *e) {
            err = e; display = c.displays.firstObject; dispatch_semaphore_signal(sem);
        }];
        if (dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) != 0 || !display) {
            fprintf(stderr, "sk: no display (screen recording permission?): %s\n", err.localizedDescription.UTF8String ?: "timeout");
            return -1;
        }
        CFMutableDictionaryRef spec = CFDictionaryCreateMutable(NULL, 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        CFDictionarySetValue(spec, kVTVideoEncoderSpecification_EnableLowLatencyRateControl, kCFBooleanTrue);
        int require_hw = getenv("SK_VT_HW") ? atoi(getenv("SK_VT_HW")) : 0;
        CFMutableDictionaryRef hw_spec = CFDictionaryCreateMutable(NULL, 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        if (require_hw) CFDictionarySetValue(hw_spec, kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder, kCFBooleanTrue);
        g_h264 = getenv("SK_VT_CODEC") && !strcmp(getenv("SK_VT_CODEC"), "h264");
        CMVideoCodecType codec = g_h264 ? kCMVideoCodecType_H264 : kCMVideoCodecType_HEVC;
        // Defaults follow what measured fastest here (and what Sunshine does on Apple silicon): standard rate
        // control on a timeline faster than the stream. The encoder paces itself to that timeline: steady-state
        // encode time was 8.0 ms at 2x, 6.8 ms at 4x and 6.0 ms at 8x. Low-latency rate control was slower still.
        int llrc = getenv("SK_VT_LLRC") ? atoi(getenv("SK_VT_LLRC")) : 0;
        g_flush = getenv("SK_VT_FLUSH") ? atoi(getenv("SK_VT_FLUSH")) : 0;
        g_timeline = getenv("SK_VT_TL") ? atoi(getenv("SK_VT_TL")) : fps * 8;
        int efr = getenv("SK_VT_EFR") ? atoi(getenv("SK_VT_EFR")) : (g_timeline > 0 ? g_timeline : fps);
        OSStatus s = llrc ? VTCompressionSessionCreate(NULL, width, height, codec, spec, NULL, NULL, sk_vt_out, NULL, &g_vt) : -1;
        CFRelease(spec);
        if (s != noErr) {
            if (llrc) fprintf(stderr, "sk: low-latency rate control unavailable (%d), using the default\n", (int)s);
            s = VTCompressionSessionCreate(NULL, width, height, codec, hw_spec, NULL, NULL, sk_vt_out, NULL, &g_vt);
        }
        if (s != noErr) { fprintf(stderr, "sk: encoder create failed (%d)\n", (int)s); return -2; }
        // Frames arrive slower than the timeline says, so scale the session bitrate to land on the requested one.
        int bps = bitrate_kbps * 1000 * (g_timeline > fps ? g_timeline / fps : 1), gop = 1000000, zero = 0;
        CFNumberRef nBps = CFNumberCreate(NULL, kCFNumberIntType, &bps);
        CFNumberRef nFps = CFNumberCreate(NULL, kCFNumberIntType, &efr);
        CFNumberRef nGop = CFNumberCreate(NULL, kCFNumberIntType, &gop);
        CFNumberRef nZero = CFNumberCreate(NULL, kCFNumberIntType, &zero);
        sk_set(kVTCompressionPropertyKey_RealTime, (getenv("SK_VT_RT") && !atoi(getenv("SK_VT_RT"))) ? kCFBooleanFalse : kCFBooleanTrue);
        if (getenv("SK_VT_PWR")) sk_set(kVTCompressionPropertyKey_MaximizePowerEfficiency, atoi(getenv("SK_VT_PWR")) ? kCFBooleanTrue : kCFBooleanFalse);
        sk_set(kVTCompressionPropertyKey_AllowFrameReordering, kCFBooleanFalse);
        sk_set(kVTCompressionPropertyKey_ProfileLevel, g_h264 ? kVTProfileLevel_H264_High_AutoLevel : kVTProfileLevel_HEVC_Main_AutoLevel);
        sk_set(kVTCompressionPropertyKey_AverageBitRate, nBps);
        sk_set(kVTCompressionPropertyKey_ExpectedFrameRate, nFps);
        sk_set(kVTCompressionPropertyKey_MaxKeyFrameInterval, nGop);
        CFRelease(nBps); CFRelease(nFps); CFRelease(nGop); CFRelease(nZero);
        if (getenv("SK_VT_DRL") && atoi(getenv("SK_VT_DRL"))) {
            int64_t bytes = (int64_t)bps * 3 / 2 / 8, one = 1;
            CFNumberRef nb = CFNumberCreate(NULL, kCFNumberSInt64Type, &bytes), ns = CFNumberCreate(NULL, kCFNumberSInt64Type, &one);
            const void *lv[] = { nb, ns };
            CFArrayRef limits = CFArrayCreate(NULL, lv, 2, &kCFTypeArrayCallBacks);
            sk_set(kVTCompressionPropertyKey_DataRateLimits, limits);
            CFRelease(limits); CFRelease(nb); CFRelease(ns);
        }
        if (getenv("SK_VT_COLOR")) {
            sk_set(kVTCompressionPropertyKey_ColorPrimaries, kCVImageBufferColorPrimaries_ITU_R_709_2);
            sk_set(kVTCompressionPropertyKey_TransferFunction, kCVImageBufferTransferFunction_ITU_R_709_2);
            sk_set(kVTCompressionPropertyKey_YCbCrMatrix, kCVImageBufferYCbCrMatrix_ITU_R_709_2);
        }
        VTCompressionSessionPrepareToEncodeFrames(g_vt);

        g_queue = dispatch_queue_create("sk.capture", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
        g_out = [[SkOutput alloc] init];
        SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:display excludingWindows:@[]];
        SCStreamConfiguration *cfg = [[SCStreamConfiguration alloc] init];
        cfg.width = width; cfg.height = height;
        // Slightly under the frame interval. At exactly 1/fps the window server suppresses frames that
        // arrive a hair early, and each suppressed frame shows up one display refresh late (the same
        // discipline Sunshine and OBS follow). SK_CAP_EXACT=1 restores the exact interval for comparison.
        cfg.minimumFrameInterval = getenv("SK_CAP_EXACT") ? CMTimeMake(1, fps) : CMTimeMake(9, fps * 10);
        cfg.pixelFormat = getenv("SK_CAP_FULL") ? kCVPixelFormatType_420YpCbCr8BiPlanarFullRange : (getenv("SK_CAP_BGRA") ? kCVPixelFormatType_32BGRA : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        cfg.queueDepth = 8;
        if (getenv("SK_CAP_BEST")) cfg.captureResolution = SCCaptureResolutionBest;
        if (getenv("SK_CAP_ASPECT")) cfg.preservesAspectRatio = YES;
        cfg.showsCursor = YES;
        cfg.scalesToFit = YES;
        g_stream = [[SCStream alloc] initWithFilter:filter configuration:cfg delegate:g_out];
        NSError *e2 = nil;
        if (![g_stream addStreamOutput:g_out type:SCStreamOutputTypeScreen sampleHandlerQueue:(getenv("SK_CAP_NILQ") ? nil : g_queue) error:&e2]) {
            fprintf(stderr, "sk: add output failed: %s\n", e2.localizedDescription.UTF8String);
            return -3;
        }
        __block NSError *e3 = nil;
        [g_stream startCaptureWithCompletionHandler:^(NSError *e) { e3 = e; dispatch_semaphore_signal(sem); }];
        if (dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) != 0 || e3) {
            fprintf(stderr, "sk: start capture failed: %s\n", e3.localizedDescription.UTF8String ?: "timeout");
            return -4;
        }
        return 0;
    }
}

int sk_cap_next(uint8_t *buf, size_t cap, int timeout_ms, uint64_t *capture_us, uint64_t *encoded_us, int *keyframe) {
    struct timeval tv; gettimeofday(&tv, NULL);
    struct timespec until;
    uint64_t ns = (uint64_t)tv.tv_usec * 1000ull + (uint64_t)timeout_ms * 1000000ull;
    until.tv_sec = tv.tv_sec + (time_t)(ns / 1000000000ull);
    until.tv_nsec = (long)(ns % 1000000000ull);
    pthread_mutex_lock(&g_mu);
    while (g_qlen == 0 && !atomic_load(&g_stopped)) {
        if (pthread_cond_timedwait(&g_cv, &g_mu, &until) != 0) break;
    }
    if (g_qlen == 0) { int st = atomic_load(&g_stopped); pthread_mutex_unlock(&g_mu); return st ? -2 : 0; }
    sk_frame f = g_q[g_qhead];
    g_qhead = (g_qhead + 1) % SK_QCAP; g_qlen--;
    pthread_mutex_unlock(&g_mu);
    int n = -1;
    if (f.len <= cap) {
        memcpy(buf, f.data, f.len);
        n = (int)f.len;
        *capture_us = f.capture_us; *encoded_us = f.encoded_us; *keyframe = f.key;
    }
    free(f.data);
    return n;
}

void sk_cap_request_idr(void) {
    atomic_store(&g_want_idr, 1);
    if (!g_queue) return;
    // If the screen is static no new frame will come, so re-encode the last one shortly.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_MSEC), g_queue, ^{
        if (!atomic_load(&g_want_idr) || !g_last_pb || atomic_load(&g_stopped)) return;
        atomic_store(&g_want_idr, 0);
        sk_encode(g_last_pb, CMClockGetTime(CMClockGetHostTimeClock()), sk_now_us(), 1);
    });
}

void sk_cap_stop(void) {
    atomic_store(&g_stopped, 1);
    uint64_t n = atomic_load(&g_stat_n);
    if (n) fprintf(stderr, "sk: %llu frames, display->delivered %.2fms, delivered->encoded %.2fms (avg)\n", (unsigned long long)n,
                   atomic_load(&g_stat_deliver_us) / 1000.0 / n, atomic_load(&g_stat_encode_us) / 1000.0 / n);
    if (g_stream) {
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [g_stream stopCaptureWithCompletionHandler:^(NSError *e) { (void)e; dispatch_semaphore_signal(sem); }];
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC));
        g_stream = nil;
    }
    if (g_vt) { VTCompressionSessionInvalidate(g_vt); CFRelease(g_vt); g_vt = NULL; }
    if (g_queue) dispatch_sync(g_queue, ^{ if (g_last_pb) { CVBufferRelease(g_last_pb); g_last_pb = NULL; } });
    pthread_mutex_lock(&g_mu);
    for (int i = 0; i < g_qlen; i++) free(g_q[(g_qhead + i) % SK_QCAP].data);
    g_qhead = 0; g_qlen = 0;
    pthread_mutex_unlock(&g_mu);
    pthread_mutex_lock(&g_mu); pthread_cond_broadcast(&g_cv); pthread_mutex_unlock(&g_mu);
}
