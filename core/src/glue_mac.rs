//! macOS sender glue in Rust: screen capture (ScreenCaptureKit), HEVC encode (VideoToolbox), and
//! keyboard and mouse injection (CoreGraphics). Round 1 of rewriting shim/mac/sk_cap.m and sk_input.c.
//! What changed on the way:
//!   * An encoded frame is handed to the caller on the encoder's own thread, as a borrowed slice.
//!     The C version copied it into a queue and woke a second thread that polled for it.
//!   * No allocation per frame: one buffer is reused for the Annex B stream.
//!   * Input state (held keys, buttons, click counting) is a value the caller owns, not globals.
//! Round 3 (back from Blood): the statistics are counters that only grow.
//! Sound: the system's output is read from a Core Audio tap (ScreenCaptureKit where there is none) and
//! handed to the caller 10 ms at a time; an Opus encoder is here for the caller to compress it with.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::Mutex;

type Id = *mut c_void;
type Sel = *mut c_void;
type CFRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CMTime { value: i64, timescale: i32, flags: u32, epoch: i64 }
const fn cmtime(value: i64, timescale: i32) -> CMTime { CMTime { value, timescale, flags: 1, epoch: 0 } }
const CMTIME_INVALID: CMTime = CMTime { value: 0, timescale: 0, flags: 0, epoch: 0 };

/// AudioStreamBasicDescription.
#[repr(C)]
struct AudioFormat { sample_rate: f64, format_id: u32, flags: u32, bytes_per_packet: u32, frames_per_packet: u32, bytes_per_frame: u32, channels: u32, bits: u32, reserved: u32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint { x: f64, y: f64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect { x: f64, y: f64, w: f64, h: f64 }

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(cls: Id);
    fn class_addMethod(cls: Id, sel: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_getProtocol(name: *const c_char) -> Id;
    fn class_addProtocol(cls: Id, proto: Id) -> bool;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_retain(obj: Id) -> Id;
    fn objc_release(obj: Id);
    static _NSConcreteStackBlock: [*const c_void; 32];
}

extern "C" {
    // libdispatch
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_queue_attr_make_with_qos_class(attr: *const c_void, qos: u32, relative: c_int) -> *const c_void;
    fn dispatch_semaphore_create(value: isize) -> *mut c_void;
    fn dispatch_semaphore_wait(sem: *mut c_void, timeout: u64) -> isize;
    fn dispatch_semaphore_signal(sem: *mut c_void) -> isize;
    fn dispatch_time(when: u64, delta_ns: i64) -> u64;
    fn dispatch_after_f(when: u64, queue: *mut c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_sync_f(queue: *mut c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_release(object: *mut c_void);
    // CoreFoundation
    static kCFBooleanTrue: CFRef;
    static kCFBooleanFalse: CFRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(obj: CFRef);
    fn CFRetain(obj: CFRef) -> CFRef;
    fn CFNumberCreate(alloc: CFRef, kind: isize, value: *const c_void) -> CFRef;
    fn CFNumberGetValue(number: CFRef, kind: isize, value: *mut c_void) -> bool;
    fn CFBooleanGetValue(boolean: CFRef) -> bool;
    fn CFDictionaryCreate(alloc: CFRef, keys: *const CFRef, values: *const CFRef, count: isize, key_cb: *const c_void, value_cb: *const c_void) -> CFRef;
    fn CFDictionaryGetValue(dict: CFRef, key: CFRef) -> CFRef;
    fn CFArrayGetCount(array: CFRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFRef, index: isize) -> CFRef;
    // CoreMedia
    static kCMSampleAttachmentKey_NotSync: CFRef;
    fn CMSampleBufferGetSampleAttachmentsArray(sample: CFRef, create: bool) -> CFRef;
    fn CMSampleBufferGetImageBuffer(sample: CFRef) -> CFRef;
    fn CMSampleBufferGetPresentationTimeStamp(sample: CFRef) -> CMTime;
    fn CMSampleBufferDataIsReady(sample: CFRef) -> bool;
    fn CMSampleBufferGetDataBuffer(sample: CFRef) -> CFRef;
    fn CMSampleBufferGetFormatDescription(sample: CFRef) -> CFRef;
    fn CMBlockBufferGetDataLength(block: CFRef) -> usize;
    fn CMBlockBufferCopyDataBytes(block: CFRef, offset: usize, length: usize, dst: *mut u8) -> i32;
    fn CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(desc: CFRef, index: usize, set: *mut *const u8, size: *mut usize, count: *mut usize, nal_header: *mut c_int) -> i32;
    fn CMClockGetHostTimeClock() -> CFRef;
    fn CMClockGetTime(clock: CFRef) -> CMTime;
    fn CMTimeGetSeconds(time: CMTime) -> f64;
    fn CMSampleBufferGetNumSamples(sample: CFRef) -> isize;
    fn CMAudioFormatDescriptionGetStreamBasicDescription(desc: CFRef) -> *const AudioFormat;
    // VideoToolbox
    static kVTCompressionPropertyKey_RealTime: CFRef;
    static kVTCompressionPropertyKey_AllowFrameReordering: CFRef;
    static kVTCompressionPropertyKey_ProfileLevel: CFRef;
    static kVTCompressionPropertyKey_AverageBitRate: CFRef;
    static kVTCompressionPropertyKey_ExpectedFrameRate: CFRef;
    static kVTCompressionPropertyKey_MaxKeyFrameInterval: CFRef;
    static kVTProfileLevel_HEVC_Main_AutoLevel: CFRef;
    static kVTEncodeFrameOptionKey_ForceKeyFrame: CFRef;
    fn VTCompressionSessionCreate(alloc: CFRef, width: i32, height: i32, codec: u32, spec: CFRef, source_attrs: CFRef, data_alloc: CFRef,
        output: extern "C" fn(*mut c_void, *mut c_void, i32, u32, CFRef), refcon: *mut c_void, session: *mut *mut c_void) -> i32;
    fn VTSessionSetProperty(session: *mut c_void, key: CFRef, value: CFRef) -> i32;
    fn VTCompressionSessionPrepareToEncodeFrames(session: *mut c_void) -> i32;
    fn VTCompressionSessionEncodeFrame(session: *mut c_void, image: CFRef, pts: CMTime, duration: CMTime, props: CFRef, source: *mut c_void, info: *mut u32) -> i32;
    fn VTCompressionSessionCompleteFrames(session: *mut c_void, until: CMTime) -> i32;
    fn VTCompressionSessionInvalidate(session: *mut c_void);
    // ScreenCaptureKit
    static SCStreamFrameInfoStatus: CFRef;
    // CoreGraphics / ApplicationServices
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFRef;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayPixelsWide(display: u32) -> usize;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
    fn CGDisplayCopyDisplayMode(display: u32) -> CFRef;
    fn CGDisplayModeGetPixelWidth(mode: CFRef) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: CFRef) -> usize;
    fn CGDisplayModeRelease(mode: CFRef);
    fn CGEventCreateKeyboardEvent(source: CFRef, key: u16, down: bool) -> CFRef;
    fn CGEventCreateMouseEvent(source: CFRef, kind: u32, position: CGPoint, button: u32) -> CFRef;
    fn CGEventCreateScrollWheelEvent2(source: CFRef, units: u32, wheels: u32, wheel1: i32, wheel2: i32, wheel3: i32) -> CFRef;
    fn CGEventSetIntegerValueField(event: CFRef, field: u32, value: i64);
    fn CGEventSetFlags(event: CFRef, flags: u64);
    fn CGEventPost(tap: u32, event: CFRef);
    // libc and the shared C core
    fn gethostname(name: *mut c_char, len: usize) -> c_int;
    fn sk_now_us() -> u64;
    fn sk_mono_us() -> u64;
}

unsafe fn sel(name: &std::ffi::CStr) -> Sel { sel_registerName(name.as_ptr()) }

/// `msg!(Ret, receiver, c"selector:", Type: value, ...)` sends an Objective-C message.
macro_rules! msg {
    ($ret:ty, $obj:expr, $sel:expr $(, $t:ty : $a:expr)*) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $ret = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($obj, sel($sel) $(, $a)*)
    }};
}

// ---- a block that hands one or two objects to a waiting thread ----

#[repr(C)]
struct BlockDesc { reserved: usize, size: usize }
#[repr(C)]
struct Block { isa: *const c_void, flags: i32, reserved: i32, invoke: *const c_void, descriptor: *const BlockDesc, wait: *const Wait }
static BLOCK_DESC: BlockDesc = BlockDesc { reserved: 0, size: std::mem::size_of::<Block>() };

struct Wait { sem: *mut c_void, first: Cell<Id>, error: Cell<Id> }
impl Wait {
    unsafe fn new() -> Wait { Wait { sem: dispatch_semaphore_create(0), first: Cell::new(null_mut()), error: Cell::new(null_mut()) } }
    unsafe fn block(&self, invoke: *const c_void) -> Block {
        Block { isa: _NSConcreteStackBlock.as_ptr() as *const c_void, flags: 0, reserved: 0, invoke, descriptor: &BLOCK_DESC, wait: self }
    }
    /// True when the block ran within `seconds`.
    unsafe fn done(&self, seconds: i64) -> bool { dispatch_semaphore_wait(self.sem, dispatch_time(0, seconds * 1_000_000_000)) == 0 }
}
impl Drop for Wait {
    fn drop(&mut self) { unsafe { dispatch_release(self.sem) } }
}
/// For completion handlers shaped (object, error): keeps the object alive for the waiter.
extern "C" fn block_object_error(block: *const Block, object: Id, error: Id) {
    unsafe {
        let w = &*(*block).wait;
        if !object.is_null() { w.first.set(objc_retain(object)); }
        w.error.set(error);
        dispatch_semaphore_signal(w.sem);
    }
}
/// For completion handlers shaped (error).
extern "C" fn block_error(block: *const Block, error: Id) {
    unsafe {
        let w = &*(*block).wait;
        w.error.set(error);
        dispatch_semaphore_signal(w.sem);
    }
}

// ---- capture and encode ----

/// One encoded frame: an HEVC access unit in Annex B form. Valid only during the callback.
pub struct Encoded<'a> {
    pub data: &'a [u8],
    /// When the picture was on the Mac's display (wall clock, microseconds).
    pub capture_us: u64,
    pub keyframe: bool,
}

type Sink = Box<dyn FnMut(&Encoded) + Send>;
/// Gets the system's sound as 48 kHz stereo, 16-bit, left and right alternating, and when its first sample was played.
pub type AudioSink = Box<dyn FnMut(&[i16], u64) + Send>;

struct State {
    session: *mut c_void,
    stream: Id,
    output: Id,
    queue: *mut c_void,
    audio_queue: *mut c_void,
    audio: Mutex<Option<Sound>>,
    /// The Core Audio tap, when the sound comes from one. Set while starting, read while stopping.
    tap: Option<Tap>,
    timeline: i32,
    want_idr: AtomicBool,
    stopped: AtomicBool,
    /// Touched only on the capture queue: the newest picture (for a keyframe while the screen is still) and the last timestamp.
    last_picture: Cell<CFRef>,
    last_pts: Cell<i64>,
    sink: Mutex<(Sink, Vec<u8>)>,
    frames: AtomicU64,
    deliver_us: AtomicU64,
    encode_us: AtomicU64,
    /// Sound: blocks delivered, frames in them, the loudest sample (0..32767), blocks skipped for their format.
    audio_blocks: AtomicU64,
    audio_frames: AtomicU64,
    audio_peak: AtomicU64,
    audio_skipped: AtomicU64,
}

static STATE: AtomicPtr<State> = AtomicPtr::new(null_mut());

/// A running capture. Frames arrive on the encoder's thread until `stop`.
pub struct Capture { state: *mut State }
unsafe impl Send for Capture {}

struct Tag { capture_us: u64, submitted_us: u64 }

unsafe fn encode(s: &State, picture: CFRef, capture_us: u64, force_key: bool) {
    let pts = s.last_pts.get() + 1;
    s.last_pts.set(pts);
    let props = if force_key {
        CFDictionaryCreate(null(), &kVTEncodeFrameOptionKey_ForceKeyFrame, &kCFBooleanTrue, 1, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks)
    } else { null() };
    let tag = Box::into_raw(Box::new(Tag { capture_us, submitted_us: sk_now_us() }));
    if VTCompressionSessionEncodeFrame(s.session, picture, cmtime(pts, s.timeline), CMTIME_INVALID, props, tag as *mut c_void, null_mut()) != 0 {
        drop(Box::from_raw(tag));
    }
    if !props.is_null() { CFRelease(props); }
}

/// SCStreamOutput: a new picture of the screen.
extern "C" fn did_output(_this: Id, _cmd: Sel, _stream: Id, sample: CFRef, kind: isize) {
    unsafe {
        let s = STATE.load(Ordering::Acquire);
        if s.is_null() { return; }
        let s = &*s;
        if s.stopped.load(Ordering::Relaxed) { return; }
        if kind == 1 { return audio_output(s, sample); }
        if kind != 0 { return; }
        let info = CMSampleBufferGetSampleAttachmentsArray(sample, false);
        if info.is_null() || CFArrayGetCount(info) == 0 { return; }
        let status = CFDictionaryGetValue(CFArrayGetValueAtIndex(info, 0), SCStreamFrameInfoStatus);
        let mut code: i64 = -1;
        if status.is_null() || !CFNumberGetValue(status, 4, &mut code as *mut i64 as *mut c_void) || code != 0 { return; } // 0 = a complete new frame
        let picture = CMSampleBufferGetImageBuffer(sample);
        if picture.is_null() { return; }
        let age = CMTimeGetSeconds(CMClockGetTime(CMClockGetHostTimeClock())) - CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample));
        let now = sk_now_us();
        let capture_us = if age > 0.0 && age < 1.0 { now - (age * 1e6) as u64 } else { now };
        let old = s.last_picture.replace(CFRetain(picture));
        if !old.is_null() { CFRelease(old); }
        encode(s, picture, capture_us, s.want_idr.swap(false, Ordering::Relaxed));
    }
}

/// 32-bit float sample to 16-bit.
fn to_i16(x: f32) -> i16 { (x.clamp(-1.0, 1.0) * 32767.0) as i16 }

/// What the sound passes through on its way out: the sink, the block as 16-bit samples (left and right
/// alternating), the floats as ScreenCaptureKit delivered them, and how many frames of silence have
/// gone out since the last sound.
struct Sound { sink: AudioSink, pcm: Vec<i16>, raw: Vec<f32>, quiet: usize }

/// The end of both sound sources: counts, leaves silence out, hands the rest to the sink.
/// `a.pcm` holds the block; `capture_us` is when its first frame was played.
fn sound_out(s: &State, a: &mut Sound, capture_us: u64) {
    let frames = a.pcm.len() / 2;
    let peak = a.pcm.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0);
    s.audio_blocks.fetch_add(1, Ordering::Relaxed);
    s.audio_frames.fetch_add(frames as u64, Ordering::Relaxed);
    s.audio_peak.fetch_max(peak as u64, Ordering::Relaxed);
    // Silence is not sent: while nothing plays, the sound costs no datagrams at all. The first 20 ms
    // of a silence still go out, so that an encoder can finish what it holds of the sound before it.
    if peak > 0 { a.quiet = 0; } else if a.quiet >= 960 { return; } else { a.quiet += frames; }
    (a.sink)(&a.pcm, capture_us);
}

/// SCStreamOutput, audio: a block of the system's sound. Arrives on the audio queue.
unsafe fn audio_output(s: &State, sample: CFRef) {
    let mut guard = s.audio.lock().unwrap();
    let Some(a) = guard.as_mut() else { return };
    let frames = CMSampleBufferGetNumSamples(sample);
    let format = CMAudioFormatDescriptionGetStreamBasicDescription(CMSampleBufferGetFormatDescription(sample));
    let block = CMSampleBufferGetDataBuffer(sample);
    if frames <= 0 || format.is_null() || block.is_null() { return; }
    let (frames, format) = (frames as usize, &*format);
    let channels = format.channels.max(1) as usize;
    // Linear PCM in 32-bit floats is what ScreenCaptureKit delivers; anything else is skipped.
    let total = CMBlockBufferGetDataLength(block);
    if format.format_id != 0x6C70636D || format.flags & 1 == 0 || format.bits != 32 || total < frames * channels * 4 {
        s.audio_skipped.fetch_add(1, Ordering::Relaxed);
        return;
    }
    a.raw.clear();
    a.raw.resize(frames * channels, 0.0);
    if CMBlockBufferCopyDataBytes(block, 0, frames * channels * 4, a.raw.as_mut_ptr() as *mut u8) != 0 { return; }
    // Either one channel after the other (flag 32, the usual case) or the channels side by side.
    // Mono is copied to both sides; more than two channels keep the first two.
    let planar = format.flags & 32 != 0;
    a.pcm.clear();
    a.pcm.resize(frames * 2, 0);
    for f in 0..frames {
        let at = |channel: usize| if planar { a.raw[channel * frames + f] } else { a.raw[f * channels + channel] };
        let (left, right) = (to_i16(at(0)), to_i16(at(if channels > 1 { 1 } else { 0 })));
        a.pcm[f * 2] = left;
        a.pcm[f * 2 + 1] = right;
    }
    let age = CMTimeGetSeconds(CMClockGetTime(CMClockGetHostTimeClock())) - CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample));
    let now = sk_now_us();
    sound_out(s, a, if age > 0.0 && age < 1.0 { now - (age * 1e6) as u64 } else { now });
}

/// SCStreamDelegate: the system ended the capture.
extern "C" fn did_stop(_this: Id, _cmd: Sel, _stream: Id, _error: Id) {
    let s = STATE.load(Ordering::Acquire);
    if !s.is_null() { unsafe { (*s).stopped.store(true, Ordering::Relaxed) }; }
    eprintln!("sk: the system stopped the capture");
}

/// VideoToolbox: a frame is encoded. Runs on the encoder's thread, one frame at a time.
extern "C" fn encoded(refcon: *mut c_void, source: *mut c_void, status: i32, _flags: u32, sample: CFRef) {
    unsafe {
        let tag = Box::from_raw(source as *mut Tag);
        let s = &*(refcon as *const State);
        if status != 0 || sample.is_null() || !CMSampleBufferDataIsReady(sample) { return; }
        let now = sk_now_us();
        s.frames.fetch_add(1, Ordering::Relaxed);
        s.deliver_us.fetch_add(tag.submitted_us.saturating_sub(tag.capture_us), Ordering::Relaxed);
        s.encode_us.fetch_add(now.saturating_sub(tag.submitted_us), Ordering::Relaxed);
        let mut keyframe = true;
        let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, false);
        if !attachments.is_null() && CFArrayGetCount(attachments) > 0 {
            let not_sync = CFDictionaryGetValue(CFArrayGetValueAtIndex(attachments, 0), kCMSampleAttachmentKey_NotSync);
            if !not_sync.is_null() && CFBooleanGetValue(not_sync) { keyframe = false; }
        }
        let mut guard = s.sink.lock().unwrap();
        let (sink, buf) = &mut *guard;
        buf.clear();
        if keyframe {
            // The parameter sets travel in front of every keyframe.
            let format = CMSampleBufferGetFormatDescription(sample);
            let mut count = 0usize;
            CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(format, 0, null_mut(), null_mut(), &mut count, null_mut());
            for i in 0..count {
                let (mut set, mut size) = (null::<u8>(), 0usize);
                if CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(format, i, &mut set, &mut size, null_mut(), null_mut()) != 0 { continue; }
                buf.extend_from_slice(&[0, 0, 0, 1]);
                buf.extend_from_slice(std::slice::from_raw_parts(set, size));
            }
        }
        let block = CMSampleBufferGetDataBuffer(sample);
        let total = CMBlockBufferGetDataLength(block);
        let start = buf.len();
        buf.resize(start + total, 0);
        if CMBlockBufferCopyDataBytes(block, 0, total, buf[start..].as_mut_ptr()) != 0 { return; }
        // Length-prefixed NAL units become Annex B start codes (the same four bytes, rewritten in place).
        let mut at = start;
        while at + 4 <= start + total {
            let len = u32::from_be_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]) as usize;
            buf[at..at + 4].copy_from_slice(&[0, 0, 0, 1]);
            at += 4 + len;
        }
        sink(&Encoded { data: buf, capture_us: tag.capture_us, keyframe });
    }
}

/// The class ScreenCaptureKit delivers to, registered once.
unsafe fn output_class() -> Id {
    let existing = objc_getClass(c"SkScreenOutput".as_ptr());
    if !existing.is_null() { return existing; }
    let cls = objc_allocateClassPair(objc_getClass(c"NSObject".as_ptr()), c"SkScreenOutput".as_ptr(), 0);
    class_addMethod(cls, sel(c"stream:didOutputSampleBuffer:ofType:"), did_output as *const c_void, c"v@:@^{opaqueCMSampleBuffer=}q".as_ptr());
    class_addMethod(cls, sel(c"stream:didStopWithError:"), did_stop as *const c_void, c"v@:@@".as_ptr());
    for name in [c"SCStreamOutput", c"SCStreamDelegate"] {
        let protocol = objc_getProtocol(name.as_ptr());
        if !protocol.is_null() { class_addProtocol(cls, protocol); }
    }
    objc_registerClassPair(cls);
    cls
}

unsafe fn set(session: *mut c_void, key: CFRef, value: CFRef, what: &str) {
    let status = VTSessionSetProperty(session, key, value);
    if status != 0 { eprintln!("sk: the encoder refused {what} ({status})"); }
}
unsafe fn number(value: i32) -> CFRef { CFNumberCreate(null(), 9, &value as *const i32 as *const c_void) }

extern "C" fn nothing(_ctx: *mut c_void) {}

/// Re-encodes the newest picture as a keyframe when no new picture came since the request (a still screen).
extern "C" fn keyframe_from_last(_ctx: *mut c_void) {
    unsafe {
        let s = STATE.load(Ordering::Acquire);
        if s.is_null() { return; }
        let s = &*s;
        if s.stopped.load(Ordering::Relaxed) || s.last_picture.get().is_null() || !s.want_idr.swap(false, Ordering::Relaxed) { return; }
        encode(s, s.last_picture.get(), sk_now_us(), true);
    }
}

impl Capture {
    /// Starts capturing the main display, scaled to width x height, and encoding it. `sink` gets every frame.
    /// With `audio`, the system's sound is captured too (everything except this program's own); with `mute`
    /// as well, the Mac itself stays silent meanwhile (only where the sound comes from a tap).
    pub fn start(width: i32, height: i32, fps: i32, kbps: i32, sink: Sink, audio: Option<AudioSink>, mute: bool) -> Result<Capture, String> {
        unsafe {
            if !STATE.load(Ordering::Acquire).is_null() { return Err("a capture is already running".into()); }
            let pool = objc_autoreleasePoolPush();
            let result = Self::start_inner(width, height, fps, kbps, sink, audio, mute);
            objc_autoreleasePoolPop(pool);
            result
        }
    }

    unsafe fn start_inner(width: i32, height: i32, fps: i32, kbps: i32, sink: Sink, audio: Option<AudioSink>, mute: bool) -> Result<Capture, String> {
        // The display to capture.
        let wait = Wait::new();
        let block = wait.block(block_object_error as *const c_void);
        msg!((), objc_getClass(c"SCShareableContent".as_ptr()), c"getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:", bool: false, bool: true, *const Block: &block);
        if !wait.done(10) || wait.first.get().is_null() { return Err("no display to capture (is screen recording allowed?)".into()); }
        let content = wait.first.get();
        let display = msg!(Id, msg!(Id, content, c"displays"), c"firstObject");
        if display.is_null() { objc_release(content); return Err("no display to capture".into()); }

        // The encoder. Standard rate control on a timeline faster than the stream: the encoder paces
        // itself to that timeline (steady-state encode time was 8.0 ms at 2x, 6.8 ms at 4x, 6.0 ms at 8x).
        let timeline = std::env::var("SK_VT_TL").ok().and_then(|v| v.parse().ok()).unwrap_or(fps * 8);
        let state = Box::into_raw(Box::new(State {
            session: null_mut(), stream: null_mut(), output: null_mut(), queue: null_mut(), audio_queue: null_mut(),
            audio: Mutex::new(audio.map(|sink| Sound { sink, pcm: Vec::with_capacity(4096), raw: Vec::with_capacity(4096), quiet: 960 })), tap: None, timeline,
            want_idr: AtomicBool::new(false), stopped: AtomicBool::new(false),
            last_picture: Cell::new(null()), last_pts: Cell::new(0),
            sink: Mutex::new((sink, Vec::with_capacity(1 << 20))),
            frames: AtomicU64::new(0), deliver_us: AtomicU64::new(0), encode_us: AtomicU64::new(0),
            audio_blocks: AtomicU64::new(0), audio_frames: AtomicU64::new(0), audio_peak: AtomicU64::new(0), audio_skipped: AtomicU64::new(0),
        }));
        let s = &mut *state;
        let fail = |state: *mut State, content: Id, why: String| -> Result<Capture, String> {
            let s = Box::from_raw(state);
            if let Some(tap) = s.tap.as_ref() { tap.stop(); }
            if !s.session.is_null() { VTCompressionSessionInvalidate(s.session); CFRelease(s.session); }
            if !s.stream.is_null() { objc_release(s.stream); }
            if !s.output.is_null() { objc_release(s.output); }
            if !s.queue.is_null() { dispatch_release(s.queue); }
            if !s.audio_queue.is_null() { dispatch_release(s.audio_queue); }
            objc_release(content);
            Err(why)
        };
        let status = VTCompressionSessionCreate(null(), width, height, 0x68766331 /* 'hvc1' */, null(), null(), null(), encoded, state as *mut c_void, &mut s.session);
        if status != 0 { return fail(state, content, format!("the encoder could not be created ({status})")); }
        // Frames arrive slower than the timeline says, so the session bitrate is scaled to land on the requested one.
        let (bitrate, rate, forever) = (number(kbps * 1000 * (timeline / fps).max(1)), number(timeline), number(1_000_000));
        set(s.session, kVTCompressionPropertyKey_RealTime, kCFBooleanTrue, "real-time mode");
        set(s.session, kVTCompressionPropertyKey_AllowFrameReordering, kCFBooleanFalse, "no reordering");
        set(s.session, kVTCompressionPropertyKey_ProfileLevel, kVTProfileLevel_HEVC_Main_AutoLevel, "the HEVC main profile");
        set(s.session, kVTCompressionPropertyKey_AverageBitRate, bitrate, "the bitrate");
        set(s.session, kVTCompressionPropertyKey_ExpectedFrameRate, rate, "the frame rate");
        set(s.session, kVTCompressionPropertyKey_MaxKeyFrameInterval, forever, "the keyframe interval");
        for n in [bitrate, rate, forever] { CFRelease(n); }
        VTCompressionSessionPrepareToEncodeFrames(s.session);

        // The capture stream.
        s.queue = dispatch_queue_create(c"sk.capture".as_ptr(), dispatch_queue_attr_make_with_qos_class(null(), 0x21 /* user interactive */, 0));
        s.output = msg!(Id, msg!(Id, output_class(), c"alloc"), c"init");
        let filter = msg!(Id, msg!(Id, objc_getClass(c"SCContentFilter".as_ptr()), c"alloc"), c"initWithDisplay:excludingWindows:", Id: display, Id: msg!(Id, objc_getClass(c"NSArray".as_ptr()), c"array"));
        let config = msg!(Id, msg!(Id, objc_getClass(c"SCStreamConfiguration".as_ptr()), c"alloc"), c"init");
        msg!((), config, c"setWidth:", usize: width as usize);
        msg!((), config, c"setHeight:", usize: height as usize);
        // Slightly under the frame interval: at exactly 1/fps the window server suppresses pictures
        // that arrive a hair early, and each suppressed picture shows up one display refresh late.
        msg!((), config, c"setMinimumFrameInterval:", CMTime: cmtime(9, fps * 10));
        msg!((), config, c"setPixelFormat:", u32: 0x34323076 /* '420v' */);
        msg!((), config, c"setQueueDepth:", isize: 8);
        msg!((), config, c"setShowsCursor:", bool: true);
        msg!((), config, c"setScalesToFit:", bool: true);
        // The sound comes from a Core Audio tap where there is one (less delay), else from this stream.
        let with_audio = s.audio.lock().unwrap().is_some();
        if with_audio && !std::env::var("SK_NO_TAP").is_ok_and(|v| v == "1") {
            match Tap::start(tap_io, state as *mut c_void, 480, mute) {
                Ok(tap) => s.tap = Some(tap),
                Err(why) => eprintln!("sk: {why}: taking the sound from ScreenCaptureKit"),
            }
        }
        let with_audio = with_audio && s.tap.is_none();
        if with_audio {
            msg!((), config, c"setCapturesAudio:", bool: true);
            msg!((), config, c"setSampleRate:", isize: 48000);
            msg!((), config, c"setChannelCount:", isize: 2);
            msg!((), config, c"setExcludesCurrentProcessAudio:", bool: true);
        }
        s.stream = msg!(Id, msg!(Id, objc_getClass(c"SCStream".as_ptr()), c"alloc"), c"initWithFilter:configuration:delegate:", Id: filter, Id: config, Id: s.output);
        objc_release(filter);
        objc_release(config);
        let mut error: Id = null_mut();
        if s.stream.is_null() || !msg!(bool, s.stream, c"addStreamOutput:type:sampleHandlerQueue:error:", Id: s.output, isize: 0, *mut c_void: s.queue, *mut Id: &mut error) {
            return fail(state, content, "the capture stream refused its output".into());
        }
        if with_audio {
            s.audio_queue = dispatch_queue_create(c"sk.audio".as_ptr(), dispatch_queue_attr_make_with_qos_class(null(), 0x21, 0));
            if !msg!(bool, s.stream, c"addStreamOutput:type:sampleHandlerQueue:error:", Id: s.output, isize: 1, *mut c_void: s.audio_queue, *mut Id: &mut error) {
                eprintln!("sk: the capture stream refused the audio output, continuing without sound");
            }
        }
        STATE.store(state, Ordering::Release);
        let started = Wait::new();
        let block = started.block(block_error as *const c_void);
        msg!((), s.stream, c"startCaptureWithCompletionHandler:", *const Block: &block);
        if !started.done(10) || !started.error.get().is_null() {
            STATE.store(null_mut(), Ordering::Release);
            return fail(state, content, "the capture did not start (is screen recording allowed?)".into());
        }
        objc_release(content);
        Ok(Capture { state })
    }

    /// Asks for a keyframe: the next picture becomes one, or the newest picture is encoded again if the screen is still.
    pub fn request_keyframe(&self) {
        unsafe {
            let s = &*self.state;
            s.want_idr.store(true, Ordering::Relaxed);
            dispatch_after_f(dispatch_time(0, 25_000_000), s.queue, null_mut(), keyframe_from_last);
        }
    }

    /// Totals since the capture started: frames encoded, microseconds from display to capture, and from
    /// capture to encoded. The encoder thread only ever adds to them; the caller works with differences.
    pub fn totals(&self) -> (u64, u64, u64) {
        let s = unsafe { &*self.state };
        (s.frames.load(Ordering::Relaxed), s.deliver_us.load(Ordering::Relaxed), s.encode_us.load(Ordering::Relaxed))
    }

    /// Sound since the last call: blocks, frames, the loudest sample (0..32767), blocks skipped for their format.
    pub fn take_audio_stats(&self) -> (u64, u64, u64, u64) {
        let s = unsafe { &*self.state };
        (s.audio_blocks.swap(0, Ordering::Relaxed), s.audio_frames.swap(0, Ordering::Relaxed), s.audio_peak.swap(0, Ordering::Relaxed), s.audio_skipped.swap(0, Ordering::Relaxed))
    }

    /// True while the Mac's own output is kept silent.
    pub fn speakers_muted(&self) -> bool { unsafe { (*self.state).tap.as_ref().is_some_and(|tap| tap.muted) } }

    /// Where the sound comes from.
    pub fn sound_source(&self) -> &'static str {
        let s = unsafe { &*self.state };
        if s.tap.is_some() { "Core Audio tap" } else if !s.audio_queue.is_null() { "ScreenCaptureKit" } else { "nowhere" }
    }

    /// True when the system ended the capture by itself.
    pub fn ended(&self) -> bool { unsafe { (*self.state).stopped.load(Ordering::Relaxed) } }

    pub fn stop(self) {
        unsafe {
            let s = &*self.state;
            s.stopped.store(true, Ordering::Relaxed);
            if let Some(tap) = s.tap.as_ref() { tap.stop(); }
            let stopped = Wait::new();
            let block = stopped.block(block_error as *const c_void);
            msg!((), s.stream, c"stopCaptureWithCompletionHandler:", *const Block: &block);
            stopped.done(3);
            // Let a picture that is being handled finish, then the encoder: no callback runs after this.
            dispatch_sync_f(s.queue, null_mut(), nothing);
            VTCompressionSessionCompleteFrames(s.session, CMTIME_INVALID);
            VTCompressionSessionInvalidate(s.session);
            STATE.store(null_mut(), Ordering::Release);
            dispatch_sync_f(s.queue, null_mut(), nothing);
            CFRelease(s.session);
            if !s.last_picture.get().is_null() { CFRelease(s.last_picture.get()); }
            objc_release(s.stream);
            objc_release(s.output);
            dispatch_release(s.queue);
            if !s.audio_queue.is_null() {
                dispatch_sync_f(s.audio_queue, null_mut(), nothing);
                dispatch_release(s.audio_queue);
            }
            drop(Box::from_raw(self.state));
        }
    }
}

// ---- the system's sound from a Core Audio tap (macOS 14.2 and later) ----
// ScreenCaptureKit hands the sound over 20 ms at a time and about 34 ms late. A tap on everything the
// system plays is read like a sound card instead, a few milliseconds at a time. macOS asks for a
// permission of its own for it (System Audio Recording Only); without it the tap delivers silence.

#[repr(C)]
struct Address { selector: u32, scope: u32, element: u32 }
const fn fourcc(s: &[u8; 4]) -> u32 { ((s[0] as u32) << 24) | ((s[1] as u32) << 16) | ((s[2] as u32) << 8) | s[3] as u32 }
const fn global(selector: &[u8; 4]) -> Address { Address { selector: fourcc(selector), scope: fourcc(b"glob"), element: 0 } }
/// AudioTimeStamp, as far as it is read (and only ever through a pointer).
#[repr(C)]
struct AudioTimeStamp { sample_time: f64, host_time: u64 }
#[repr(C)]
struct AudioBuffer { channels: u32, bytes: u32, data: *const c_void }
#[repr(C)]
struct AudioBufferList { count: u32, buffers: [AudioBuffer; 1] }
type IoProc = extern "C" fn(u32, *const AudioTimeStamp, *const AudioBufferList, *const AudioTimeStamp, *mut AudioBufferList, *const AudioTimeStamp, *mut c_void) -> i32;

extern "C" {
    fn AudioHardwareCreateAggregateDevice(description: CFRef, device: *mut u32) -> i32;
    fn AudioHardwareDestroyAggregateDevice(device: u32) -> i32;
    fn AudioDeviceCreateIOProcID(device: u32, io: IoProc, client: *mut c_void, id: *mut *mut c_void) -> i32;
    fn AudioDeviceDestroyIOProcID(device: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStart(device: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStop(device: u32, id: *mut c_void) -> i32;
    fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: u32, data: *const c_void) -> i32;
    fn AudioConvertHostTimeToNanos(host: u64) -> u64;
    fn AudioGetCurrentHostTime() -> u64;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
/// RTLD_DEFAULT: look a symbol up in everything that is loaded.
const EVERYWHERE: *mut c_void = -2isize as *mut c_void;

unsafe fn ns(text: &std::ffi::CStr) -> Id { msg!(Id, objc_getClass(c"NSString".as_ptr()), c"stringWithUTF8String:", *const c_char: text.as_ptr()) }
unsafe fn ns_flag(on: bool) -> Id { msg!(Id, objc_getClass(c"NSNumber".as_ptr()), c"numberWithBool:", bool: on) }
unsafe fn put(dictionary: Id, key: &std::ffi::CStr, value: Id) { msg!((), dictionary, c"setObject:forKey:", Id: value, Id: ns(key)) }

/// A running tap: the tap itself, the device it is read through, and the registered callback.
struct Tap { tap: u32, device: u32, io: *mut c_void, frames: u32, muted: bool }

impl Tap {
    /// Taps everything the system plays, as stereo, and starts calling `io` with it, `frames` frames at a time.
    /// With `mute`, what the tap captures is not played on the Mac itself for as long as the tap is read.
    unsafe fn start(io: IoProc, client: *mut c_void, frames: u32, mute: bool) -> Result<Tap, String> {
        // Looked up by name: they are missing before macOS 14.2.
        let create = dlsym(EVERYWHERE, c"AudioHardwareCreateProcessTap".as_ptr());
        let destroy = dlsym(EVERYWHERE, c"AudioHardwareDestroyProcessTap".as_ptr());
        let class = objc_getClass(c"CATapDescription".as_ptr());
        if create.is_null() || destroy.is_null() || class.is_null() { return Err("this macOS has no audio taps".into()); }
        let create: unsafe extern "C" fn(Id, *mut u32) -> i32 = std::mem::transmute(create);
        let destroy: unsafe extern "C" fn(u32) -> i32 = std::mem::transmute(destroy);
        let pool = objc_autoreleasePoolPush();
        let result = (|| {
            let description = msg!(Id, msg!(Id, class, c"alloc"), c"initStereoGlobalTapButExcludeProcesses:", Id: msg!(Id, objc_getClass(c"NSArray".as_ptr()), c"array"));
            if description.is_null() { return Err("no tap description".to_string()); }
            msg!((), description, c"setName:", Id: ns(c"sakusaku"));
            msg!((), description, c"setPrivate:", bool: true);
            // "Muted when tapped" (2): the sound stays away from the speakers only while somebody reads the tap,
            // so it comes back by itself when the reading stops, whatever the reason.
            if mute { msg!((), description, c"setMuteBehavior:", isize: 2); }
            let mut tap = 0u32;
            let status = create(description, &mut tap);
            let uuid = msg!(Id, msg!(Id, description, c"UUID"), c"UUIDString");
            objc_release(description);
            if status != 0 { return Err(format!("the tap could not be created ({status})")); }
            // What the tap delivers. Only 48 kHz floats are taken; for anything else the caller has ScreenCaptureKit.
            let mut format: AudioFormat = std::mem::zeroed();
            let mut size = std::mem::size_of::<AudioFormat>() as u32;
            let status = AudioObjectGetPropertyData(tap, &global(b"tfmt"), 0, null(), &mut size, &mut format as *mut AudioFormat as *mut c_void);
            if status != 0 || format.sample_rate != 48000.0 || format.format_id != 0x6C70636D || format.flags & 1 == 0 || format.bits != 32 {
                destroy(tap);
                return Err(format!("the tap delivers {} Hz, {} bits (status {status}), not 48000 Hz floats", format.sample_rate, format.bits));
            }
            // What the system made of the wish to mute: asked back from the tap itself.
            let mut made: Id = null_mut();
            let mut size = std::mem::size_of::<Id>() as u32;
            let muted = if AudioObjectGetPropertyData(tap, &global(b"tdsc"), 0, null(), &mut size, &mut made as *mut Id as *mut c_void) == 0 && !made.is_null() {
                let behavior = msg!(isize, made, c"isMuted");
                objc_release(made);
                behavior != 0
            } else { mute };
            // A device of this process alone that holds nothing but the tap: the tap is read through it.
            let entry = msg!(Id, objc_getClass(c"NSMutableDictionary".as_ptr()), c"dictionary");
            put(entry, c"uid", uuid);
            put(entry, c"drift", ns_flag(false));
            let device_description = msg!(Id, objc_getClass(c"NSMutableDictionary".as_ptr()), c"dictionary");
            put(device_description, c"uid", msg!(Id, msg!(Id, objc_getClass(c"NSUUID".as_ptr()), c"UUID"), c"UUIDString"));
            put(device_description, c"name", ns(c"sakusaku"));
            put(device_description, c"private", ns_flag(true));
            put(device_description, c"stacked", ns_flag(false));
            put(device_description, c"tapautostart", ns_flag(true));
            put(device_description, c"taps", msg!(Id, objc_getClass(c"NSArray".as_ptr()), c"arrayWithObject:", Id: entry));
            let mut device = 0u32;
            let status = AudioHardwareCreateAggregateDevice(device_description as CFRef, &mut device);
            if status != 0 { destroy(tap); return Err(format!("the device for the tap could not be created ({status})")); }
            let mut got = frames;
            AudioObjectSetPropertyData(device, &global(b"fsiz"), 0, null(), 4, &frames as *const u32 as *const c_void);
            let mut size = 4u32;
            AudioObjectGetPropertyData(device, &global(b"fsiz"), 0, null(), &mut size, &mut got as *mut u32 as *mut c_void);
            let mut id = null_mut();
            let mut status = AudioDeviceCreateIOProcID(device, io, client, &mut id);
            if status == 0 { status = AudioDeviceStart(device, id); }
            if status != 0 {
                if !id.is_null() { AudioDeviceDestroyIOProcID(device, id); }
                AudioHardwareDestroyAggregateDevice(device);
                destroy(tap);
                return Err(format!("the tap did not start ({status})"));
            }
            Ok(Tap { tap, device, io: id, frames: got, muted })
        })();
        objc_autoreleasePoolPop(pool);
        result
    }

    /// Stops the callback (none runs after this) and removes the device and the tap.
    unsafe fn stop(&self) {
        AudioDeviceStop(self.device, self.io);
        AudioDeviceDestroyIOProcID(self.device, self.io);
        AudioHardwareDestroyAggregateDevice(self.device);
        let destroy = dlsym(EVERYWHERE, c"AudioHardwareDestroyProcessTap".as_ptr());
        if !destroy.is_null() {
            let destroy: unsafe extern "C" fn(u32) -> i32 = std::mem::transmute(destroy);
            destroy(self.tap);
        }
    }
}

/// How old the first sample of a callback's input is, in microseconds.
unsafe fn input_age_us(input_time: *const AudioTimeStamp) -> u64 {
    let (now, then) = (AudioGetCurrentHostTime(), (*input_time).host_time);
    if then == 0 || then > now { 0 } else { AudioConvertHostTimeToNanos(now - then) / 1000 }
}

/// The tap's callback: 10 ms of what the system plays. Runs on Core Audio's own thread for the device.
extern "C" fn tap_io(_device: u32, _now: *const AudioTimeStamp, input: *const AudioBufferList, input_time: *const AudioTimeStamp, _output: *mut AudioBufferList, _output_time: *const AudioTimeStamp, client: *mut c_void) -> i32 {
    unsafe {
        let s = &*(client as *const State);
        let mut guard = s.audio.lock().unwrap();
        let Some(a) = guard.as_mut() else { return 0 };
        let count = (*input).count as usize;
        let buffers = std::slice::from_raw_parts(std::ptr::addr_of!((*input).buffers) as *const AudioBuffer, count);
        if count == 0 || buffers[0].data.is_null() { return 0; }
        // Either one buffer with the channels side by side, or one buffer per channel.
        let side_by_side = buffers[0].channels.max(1) as usize;
        let frames = buffers[0].bytes as usize / 4 / side_by_side;
        let left = std::slice::from_raw_parts(buffers[0].data as *const f32, frames * side_by_side);
        let right = if side_by_side == 1 && count > 1 && !buffers[1].data.is_null() && buffers[1].bytes as usize >= frames * 4 {
            Some(std::slice::from_raw_parts(buffers[1].data as *const f32, frames))
        } else { None };
        a.pcm.clear();
        a.pcm.resize(frames * 2, 0);
        for f in 0..frames {
            a.pcm[f * 2] = to_i16(left[f * side_by_side]);
            a.pcm[f * 2 + 1] = to_i16(match right { Some(right) => right[f], None => left[f * side_by_side + (side_by_side > 1) as usize] });
        }
        sound_out(s, a, sk_now_us().saturating_sub(input_age_us(input_time)));
    }
    0
}

// Measurement aid (sk-send --tap-test): what a tap delivers.
static TAP_TEST: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
extern "C" fn tap_test_io(_device: u32, _now: *const AudioTimeStamp, input: *const AudioBufferList, input_time: *const AudioTimeStamp, _output: *mut AudioBufferList, _output_time: *const AudioTimeStamp, _client: *mut c_void) -> i32 {
    unsafe {
        let list = &*input;
        if list.count == 0 || list.buffers[0].data.is_null() { return 0; }
        let first = &list.buffers[0];
        let samples = std::slice::from_raw_parts(first.data as *const f32, first.bytes as usize / 4);
        let peak = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
        TAP_TEST[0].fetch_add(1, Ordering::Relaxed);
        TAP_TEST[1].fetch_add((samples.len() / first.channels.max(1) as usize) as u64, Ordering::Relaxed);
        TAP_TEST[2].fetch_max((peak * 32767.0) as u64, Ordering::Relaxed);
        TAP_TEST[3].fetch_add(input_age_us(input_time), Ordering::Relaxed);
        TAP_TEST[4].store(list.count as u64, Ordering::Relaxed);
        TAP_TEST[5].store(first.channels as u64, Ordering::Relaxed);
        if peak > 0.0 { TAP_TEST[6].fetch_add(1, Ordering::Relaxed); }
    }
    0
}

/// Taps the system's sound for `seconds` and says what arrived.
pub fn tap_test(seconds: u64, frames: u32, mute: bool) -> String {
    unsafe {
        let tap = match Tap::start(tap_test_io, null_mut(), frames, mute) { Ok(tap) => tap, Err(why) => return why };
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        tap.stop();
        let v: Vec<u64> = TAP_TEST.iter().map(|x| x.load(Ordering::Relaxed)).collect();
        let calls = v[0].max(1);
        format!("tap: {}{} frames per callback (asked {frames}, device says {}), {:.1} callbacks/s, {} buffers of {} channels, first sample {:.2} ms old, loudest {} of 32767, {} of {} callbacks with sound",
            if tap.muted { "the Mac itself muted, " } else { "" }, v[1] / calls, tap.frames, v[0] as f64 / seconds as f64, v[4], v[5], v[3] as f64 / calls as f64 / 1000.0, v[2], v[6], v[0])
    }
}

// ---- Opus (libopus, linked in when the build finds it) ----

/// True when this build can compress the sound.
pub const OPUS: bool = cfg!(sk_opus);

#[cfg(sk_opus)]
extern "C" {
    fn opus_encoder_create(rate: i32, channels: c_int, application: c_int, error: *mut c_int) -> *mut c_void;
    fn opus_encoder_ctl(encoder: *mut c_void, request: c_int, ...) -> c_int;
    fn opus_encode(encoder: *mut c_void, pcm: *const i16, frames: c_int, out: *mut u8, room: i32) -> i32;
    fn opus_encoder_destroy(encoder: *mut c_void);
}

/// An Opus encoder for 48 kHz stereo.
pub struct SoundEncoder { encoder: *mut c_void }
unsafe impl Send for SoundEncoder {}

impl SoundEncoder {
    /// None when this build has no Opus.
    pub fn new(kbps: i32) -> Option<SoundEncoder> {
        #[cfg(sk_opus)]
        unsafe {
            // "Restricted low delay" (2051): the music coder alone, which looks 2.5 ms ahead instead of 6.5.
            let mut error = 0;
            let encoder = opus_encoder_create(48000, 2, 2051, &mut error);
            if encoder.is_null() || error != 0 { return None; }
            opus_encoder_ctl(encoder, 4002 /* bitrate */, kbps * 1000);
            // Half the default effort: one 10 ms frame took about 250 us to encode instead of 320, and at this
            // bitrate the effort is spent on details nobody hears.
            opus_encoder_ctl(encoder, 4010 /* complexity */, 5);
            Some(SoundEncoder { encoder })
        }
        #[cfg(not(sk_opus))]
        { let _ = kbps; None }
    }

    /// Encodes one frame (`pcm` = left and right alternating, 480 of each for 10 ms) into `out`.
    /// Returns the length of the packet, 0 when it failed.
    pub fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> usize {
        #[cfg(sk_opus)]
        unsafe { return opus_encode(self.encoder, pcm.as_ptr(), (pcm.len() / 2) as c_int, out.as_mut_ptr(), out.len() as i32).max(0) as usize; }
        #[cfg(not(sk_opus))]
        { let _ = (pcm, out); 0 }
    }

    /// Forgets the sound so far: what comes next does not continue it.
    pub fn reset(&mut self) {
        #[cfg(sk_opus)]
        unsafe { opus_encoder_ctl(self.encoder, 4028 /* reset state */); }
    }
}

impl Drop for SoundEncoder {
    fn drop(&mut self) {
        #[cfg(sk_opus)]
        unsafe { opus_encoder_destroy(self.encoder) }
    }
}

// ---- permissions ----

/// True when macOS lets this program record the screen (and the system's sound).
pub fn screen_allowed() -> bool { unsafe { CGPreflightScreenCaptureAccess() } }

/// Makes macOS show its two permission dialogs (once each) and list this program in
/// System Settings > Privacy & Security, under Screen & System Audio Recording and Accessibility.
pub fn request_access() {
    unsafe {
        CGRequestScreenCaptureAccess();
        let options = CFDictionaryCreate(null(), &kAXTrustedCheckOptionPrompt, &kCFBooleanTrue, 1, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        AXIsProcessTrustedWithOptions(options);
        CFRelease(options);
    }
}

// ---- keyboard and mouse ----

/// USB HID keyboard usage -> macOS virtual keycode. 0xFF = no mapping.
const HID_TO_MAC: [u8; 256] = {
    let mut t = [0xFFu8; 256];
    let pairs: [(usize, u8); 106] = [
        (4, 0x00), (5, 0x0B), (6, 0x08), (7, 0x02), (8, 0x0E), (9, 0x03), (10, 0x05), (11, 0x04), (12, 0x22), (13, 0x26), (14, 0x28), (15, 0x25),
        (16, 0x2E), (17, 0x2D), (18, 0x1F), (19, 0x23), (20, 0x0C), (21, 0x0F), (22, 0x01), (23, 0x11), (24, 0x20), (25, 0x09), (26, 0x0D), (27, 0x07),
        (28, 0x10), (29, 0x06), (30, 0x12), (31, 0x13), (32, 0x14), (33, 0x15), (34, 0x17), (35, 0x16), (36, 0x1A), (37, 0x1C), (38, 0x19), (39, 0x1D),
        (40, 0x24), (41, 0x35), (42, 0x33), (43, 0x30), (44, 0x31), (45, 0x1B), (46, 0x18), (47, 0x21), (48, 0x1E), (49, 0x2A), (50, 0x2A), (51, 0x29),
        (52, 0x27), (53, 0x32), (54, 0x2B), (55, 0x2F), (56, 0x2C), (57, 0x39), (58, 0x7A), (59, 0x78), (60, 0x63), (61, 0x76), (62, 0x60), (63, 0x61),
        (64, 0x62), (65, 0x64), (66, 0x65), (67, 0x6D), (68, 0x67), (69, 0x6F), (73, 0x72), (74, 0x73), (75, 0x74), (76, 0x75), (77, 0x77), (78, 0x79),
        (79, 0x7C), (80, 0x7B), (81, 0x7D), (82, 0x7E), (84, 0x4B), (85, 0x43), (86, 0x4E), (87, 0x45), (88, 0x4C), (89, 0x53), (90, 0x54), (91, 0x55),
        (92, 0x56), (93, 0x57), (94, 0x58), (95, 0x59), (96, 0x5B), (97, 0x5C), (98, 0x52), (99, 0x41), (100, 0x0A), (103, 0x51), (135, 0x5E), (137, 0x5D),
        (144, 0x68), (145, 0x66), (224, 0x3B), (225, 0x38), (226, 0x3A), (227, 0x37), (228, 0x3E), (229, 0x3C), (230, 0x3D), (231, 0x36),
    ];
    let mut i = 0;
    while i < pairs.len() { t[pairs[i].0] = pairs[i].1; i += 1; }
    t
};

/// Turns the viewer's input events into real keyboard and mouse events. Needs the Accessibility permission.
pub struct Input {
    key_down: [bool; 256],
    buttons: u8,
    position: CGPoint,
    last_click_us: u64,
    last_click: CGPoint,
    clicks: i64,
}

pub fn input_allowed() -> bool { unsafe { AXIsProcessTrusted() } }

impl Default for Input {
    fn default() -> Input { Input { key_down: [false; 256], buttons: 0, position: CGPoint { x: 0.0, y: 0.0 }, last_click_us: 0, last_click: CGPoint { x: 0.0, y: 0.0 }, clicks: 0 } }
}

impl Input {
    fn flags(&self) -> u64 {
        let held = |a: usize, b: usize| self.key_down[a] || self.key_down[b];
        let mut f = 0u64;
        if held(225, 229) { f |= 0x20000; }  // shift
        if held(224, 228) { f |= 0x40000; }  // control
        if held(226, 230) { f |= 0x80000; }  // option
        if held(227, 231) { f |= 0x100000; } // command
        f
    }

    unsafe fn key(&mut self, usage: usize, down: bool) {
        let code = HID_TO_MAC[usage & 0xFF];
        if code == 0xFF { return; }
        self.key_down[usage & 0xFF] = down;
        let event = CGEventCreateKeyboardEvent(null(), code as u16, down);
        if event.is_null() { return; }
        CGEventSetFlags(event, self.flags());
        CGEventPost(0, event);
        CFRelease(event);
    }

    unsafe fn mouse(&self, kind: u32, button: u32, clicks: i64) {
        let event = CGEventCreateMouseEvent(null(), kind, self.position, button);
        if event.is_null() { return; }
        if clicks > 0 { CGEventSetIntegerValueField(event, 1, clicks); }
        CGEventSetFlags(event, self.flags());
        CGEventPost(0, event);
        CFRelease(event);
    }

    unsafe fn point(x: i32, y: i32) -> CGPoint {
        let b = CGDisplayBounds(CGMainDisplayID());
        let (fx, fy) = (x.clamp(0, 65535) as f64 / 65535.0, y.clamp(0, 65535) as f64 / 65535.0);
        CGPoint { x: b.x + fx * (b.w - 1.0), y: b.y + fy * (b.h - 1.0) }
    }

    pub fn release_all(&mut self) {
        unsafe {
            for usage in 0..256 { if self.key_down[usage] { self.key(usage, false); } }
            if self.buttons & 1 != 0 { self.mouse(2, 0, 1); }
            if self.buttons & 2 != 0 { self.mouse(4, 1, 1); }
            if self.buttons & 4 != 0 { self.mouse(26, 2, 1); }
            self.buttons = 0;
        }
    }

    /// Applies one 12-byte event: kind u8 | a u8 | code u16 | x i32 | y i32.
    pub fn apply(&mut self, e: &[u8]) {
        if e.len() < 12 { return; }
        let (kind, a, code) = (e[0], e[1], u16::from_le_bytes([e[2], e[3]]));
        let (x, y) = (i32::from_le_bytes(e[4..8].try_into().unwrap()), i32::from_le_bytes(e[8..12].try_into().unwrap()));
        unsafe {
            match kind {
                1 => self.key(code as usize, a != 0),
                2 => {
                    self.position = Self::point(x, y);
                    // A move with a button held is a drag.
                    let (kind, button) = if self.buttons & 1 != 0 { (6, 0) } else if self.buttons & 2 != 0 { (7, 1) } else if self.buttons & 4 != 0 { (27, 2) } else { (5, 0) };
                    self.mouse(kind, button, 0);
                }
                3 => {
                    self.position = Self::point(x, y);
                    let down = code != 0;
                    let (bit, button, kind) = match a { 1 => (1, 0, if down { 1 } else { 2 }), 3 => (2, 1, if down { 3 } else { 4 }), _ => (4, 2, if down { 25 } else { 26 }) };
                    if down {
                        let now = sk_mono_us();
                        let (dx, dy) = (self.position.x - self.last_click.x, self.position.y - self.last_click.y);
                        self.clicks = if now - self.last_click_us < 400_000 && dx * dx + dy * dy < 25.0 { self.clicks + 1 } else { 1 };
                        self.last_click_us = now;
                        self.last_click = self.position;
                        self.buttons |= bit;
                    } else {
                        self.buttons &= !bit;
                    }
                    self.mouse(kind, button, self.clicks.max(1));
                }
                4 => {
                    let event = CGEventCreateScrollWheelEvent2(null(), 0, 2, y, x, 0);
                    if !event.is_null() { CGEventSetFlags(event, self.flags()); CGEventPost(0, event); CFRelease(event); }
                }
                5 => self.release_all(),
                _ => {}
            }
        }
    }
}

/// The main display's size in pixels.
pub fn display_size() -> (u16, u16) {
    unsafe {
        let display = CGMainDisplayID();
        let (mut w, mut h) = (CGDisplayPixelsWide(display), CGDisplayPixelsHigh(display));
        let mode = CGDisplayCopyDisplayMode(display);
        if !mode.is_null() {
            w = CGDisplayModeGetPixelWidth(mode);
            h = CGDisplayModeGetPixelHeight(mode);
            CGDisplayModeRelease(mode);
        }
        (w as u16, h as u16)
    }
}

/// This machine's name, without the domain.
pub fn hostname() -> String {
    let mut name = [0u8; 256];
    if unsafe { gethostname(name.as_mut_ptr() as *mut c_char, name.len()) } != 0 { return String::new(); }
    let end = name.iter().position(|b| *b == 0 || *b == b'.').unwrap_or(0);
    String::from_utf8_lossy(&name[..end]).into_owned()
}
