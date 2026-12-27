// Linux receiver glue: HEVC decode (VAAPI when available) and an SDL3 window.
// The language side hands over complete access units; this file shows them.
#include <SDL3/SDL.h>
#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext.h>
#include <libavutil/pixfmt.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../bm_shim.h"

static SDL_Window *g_win;
static SDL_Renderer *g_ren;
static SDL_Texture *g_tex;
static int g_tw, g_th, g_tfmt;
static AVCodecContext *g_ctx;
static AVBufferRef *g_hw;
static AVFrame *g_frame, *g_sw;
static AVPacket *g_pkt;
static uint8_t *g_in;
static size_t g_in_cap;

int bm_win_open(int width, int height, const char *title) {
    SDL_SetAppMetadata("bloodmoon-view", "0.1", "dev.bloodmoon.view");
    if (!SDL_Init(SDL_INIT_VIDEO)) { fprintf(stderr, "bloodmoon: SDL_Init: %s\n", SDL_GetError()); return -1; }
    // Not resizable: the compositor floats fixed-size windows instead of tiling them.
    g_win = SDL_CreateWindow(title, width, height, SDL_WINDOW_HIGH_PIXEL_DENSITY);
    if (!g_win) { fprintf(stderr, "bloodmoon: window: %s\n", SDL_GetError()); return -2; }
    g_ren = SDL_CreateRenderer(g_win, NULL);
    if (!g_ren) { fprintf(stderr, "bloodmoon: renderer: %s\n", SDL_GetError()); return -3; }
    SDL_SetRenderVSync(g_ren, 0);
    SDL_SetRenderDrawColor(g_ren, 0, 0, 0, 255);
    SDL_RenderClear(g_ren);
    SDL_RenderPresent(g_ren);
    fprintf(stderr, "bloodmoon: video driver %s, renderer %s\n", SDL_GetCurrentVideoDriver(), SDL_GetRendererName(g_ren));
    return 0;
}

static enum AVPixelFormat bm_pick(AVCodecContext *c, const enum AVPixelFormat *fmts) {
    (void)c;
    for (const enum AVPixelFormat *p = fmts; *p != AV_PIX_FMT_NONE; p++)
        if (*p == AV_PIX_FMT_VAAPI) return *p;
    return fmts[0];
}

int bm_dec_open(int use_vaapi) {
    const AVCodec *codec = avcodec_find_decoder(AV_CODEC_ID_HEVC);
    if (!codec) return -1;
    g_ctx = avcodec_alloc_context3(codec);
    g_ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
    g_ctx->thread_count = 1;
    if (use_vaapi) {
        if (av_hwdevice_ctx_create(&g_hw, AV_HWDEVICE_TYPE_VAAPI, NULL, NULL, 0) == 0) {
            g_ctx->hw_device_ctx = av_buffer_ref(g_hw);
            g_ctx->get_format = bm_pick;
        } else {
            fprintf(stderr, "bloodmoon: VAAPI unavailable, decoding on the CPU\n");
        }
    }
    if (avcodec_open2(g_ctx, codec, NULL) < 0) return -2;
    g_frame = av_frame_alloc(); g_sw = av_frame_alloc(); g_pkt = av_packet_alloc();
    return 0;
}

int bm_decode_present(const uint8_t *data, size_t len, uint32_t *decode_us, uint32_t *present_us) {
    uint64_t t0 = bm_mono_us();
    if (len + AV_INPUT_BUFFER_PADDING_SIZE > g_in_cap) {
        g_in_cap = (len + AV_INPUT_BUFFER_PADDING_SIZE) * 2;
        g_in = realloc(g_in, g_in_cap);
    }
    memcpy(g_in, data, len);
    memset(g_in + len, 0, AV_INPUT_BUFFER_PADDING_SIZE);
    g_pkt->data = g_in; g_pkt->size = (int)len;
    if (avcodec_send_packet(g_ctx, g_pkt) < 0) return -1;
    int r = avcodec_receive_frame(g_ctx, g_frame);
    if (r == AVERROR(EAGAIN)) return 1;
    if (r < 0) return -2;
    AVFrame *f = g_frame;
    if (f->format == AV_PIX_FMT_VAAPI) {
        av_frame_unref(g_sw);
        g_sw->format = AV_PIX_FMT_NV12;
        if (av_hwframe_transfer_data(g_sw, g_frame, 0) < 0) { av_frame_unref(g_frame); return -3; }
        f = g_sw;
    }
    uint64_t t1 = bm_mono_us();
    int nv12 = f->format == AV_PIX_FMT_NV12;
    if (!nv12 && f->format != AV_PIX_FMT_YUV420P && f->format != AV_PIX_FMT_YUVJ420P) {
        fprintf(stderr, "bloodmoon: unexpected pixel format %d\n", f->format);
        av_frame_unref(g_frame);
        return -4;
    }
    if (!g_tex || g_tw != f->width || g_th != f->height || g_tfmt != f->format) {
        if (g_tex) SDL_DestroyTexture(g_tex);
        g_tex = SDL_CreateTexture(g_ren, nv12 ? SDL_PIXELFORMAT_NV12 : SDL_PIXELFORMAT_IYUV, SDL_TEXTUREACCESS_STREAMING, f->width, f->height);
        g_tw = f->width; g_th = f->height; g_tfmt = f->format;
        if (!g_tex) { fprintf(stderr, "bloodmoon: texture: %s\n", SDL_GetError()); return -5; }
        SDL_SetTextureScaleMode(g_tex, SDL_SCALEMODE_LINEAR);
    }
    if (nv12) SDL_UpdateNVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1]);
    else SDL_UpdateYUVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1], f->data[2], f->linesize[2]);
    SDL_RenderTexture(g_ren, g_tex, NULL, NULL);
    SDL_RenderPresent(g_ren);
    uint64_t t2 = bm_mono_us();
    av_frame_unref(g_frame);
    *decode_us = (uint32_t)(t1 - t0);
    *present_us = (uint32_t)(t2 - t1);
    return 0;
}

int bm_win_poll(void) {
    int out = 0;
    SDL_Event e;
    while (SDL_PollEvent(&e)) {
        if (e.type == SDL_EVENT_QUIT || e.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED) out |= 1;
    }
    return out;
}

void bm_close(void) {
    if (g_tex) SDL_DestroyTexture(g_tex);
    if (g_ren) SDL_DestroyRenderer(g_ren);
    if (g_win) SDL_DestroyWindow(g_win);
    SDL_Quit();
    if (g_ctx) avcodec_free_context(&g_ctx);
    if (g_hw) av_buffer_unref(&g_hw);
}

// ---- v2: window options, input capture, and a decode/present split for a two-thread viewer ----
// The network thread calls bm_decode(); the main thread waits in bm_win_wait() and calls bm_present().

#include <pthread.h>

#define BM_EVQ 256
static uint8_t g_evq[BM_EVQ][BM_INPUT_EVENT_SIZE];
static int g_evq_len;
static int g_grab, g_fullscreen;
static int g_swallow_scancode = -1;
static float g_wheel_rx, g_wheel_ry;
static pthread_mutex_t g_frame_mu = PTHREAD_MUTEX_INITIALIZER;
static AVFrame *g_ready;       // newest decoded frame not shown yet (guarded by g_frame_mu)
static AVFrame *g_dec_sw;      // network thread only
static Uint32 g_wake_event;
static SDL_FRect g_dst = {0, 0, 1, 1}; // picture rectangle in window coordinates

static void bm_ev_push(uint8_t kind, uint8_t a, uint16_t code, int32_t x, int32_t y) {
    if (kind == BM_IN_MOVE && g_evq_len > 0 && g_evq[g_evq_len - 1][0] == BM_IN_MOVE) g_evq_len--; // keep only the newest position
    if (g_evq_len == BM_EVQ) return;
    uint8_t *e = g_evq[g_evq_len++];
    e[0] = kind; e[1] = a; e[2] = (uint8_t)(code & 0xFF); e[3] = (uint8_t)(code >> 8);
    memcpy(e + 4, &x, 4); memcpy(e + 8, &y, 4);
}

static void bm_layout(void) {
    int ww = 0, wh = 0;
    SDL_GetWindowSize(g_win, &ww, &wh);
    if (ww <= 0 || wh <= 0 || g_tw <= 0 || g_th <= 0) { g_dst = (SDL_FRect){0, 0, (float)(ww > 0 ? ww : 1), (float)(wh > 0 ? wh : 1)}; return; }
    float s = SDL_min((float)ww / g_tw, (float)wh / g_th);
    g_dst.w = g_tw * s; g_dst.h = g_th * s;
    g_dst.x = (ww - g_dst.w) / 2; g_dst.y = (wh - g_dst.h) / 2;
}

static void bm_norm(float mx, float my, int32_t *x, int32_t *y) {
    float fx = (mx - g_dst.x) / g_dst.w, fy = (my - g_dst.y) / g_dst.h;
    fx = fx < 0 ? 0 : (fx > 1 ? 1 : fx); fy = fy < 0 ? 0 : (fy > 1 ? 1 : fy);
    *x = (int32_t)(fx * 65535.0f); *y = (int32_t)(fy * 65535.0f);
}

int bm_win_open2(int width, int height, const char *title, int flags) {
    int r = bm_win_open(width, height, title);
    if (r != 0) return r;
    g_wake_event = SDL_RegisterEvents(1);
    if (flags & 1) { SDL_SetWindowFullscreen(g_win, true); g_fullscreen = 1; }
    bm_layout();
    return 0;
}

// Handles one SDL event. Returns bit 0 when the user asked to quit.
static int bm_handle(const SDL_Event *e) {
    switch (e->type) {
    case SDL_EVENT_QUIT:
    case SDL_EVENT_WINDOW_CLOSE_REQUESTED:
        bm_ev_push(BM_IN_RELEASE_ALL, 0, 0, 0, 0);
        return 1;
    case SDL_EVENT_WINDOW_FOCUS_LOST:
        bm_ev_push(BM_IN_RELEASE_ALL, 0, 0, 0, 0);
        return 0;
    case SDL_EVENT_WINDOW_RESIZED:
    case SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED:
        bm_layout();
        return 0;
    case SDL_EVENT_KEY_DOWN: {
        if (e->key.repeat) return 0; // the host repeats held keys by itself
        SDL_Keymod m = e->key.mod;
        if ((m & SDL_KMOD_CTRL) && (m & SDL_KMOD_ALT) && (m & SDL_KMOD_SHIFT)) {
            SDL_Scancode sc = e->key.scancode;
            if (sc == SDL_SCANCODE_Q) { bm_ev_push(BM_IN_RELEASE_ALL, 0, 0, 0, 0); return 1; }
            if (sc == SDL_SCANCODE_X) { g_fullscreen = !g_fullscreen; SDL_SetWindowFullscreen(g_win, g_fullscreen); g_swallow_scancode = sc; return 0; }
            if (sc == SDL_SCANCODE_G) { g_grab = !g_grab; SDL_SetWindowKeyboardGrab(g_win, g_grab); g_swallow_scancode = sc; return 0; }
        }
        bm_ev_push(BM_IN_KEY, 1, (uint16_t)e->key.scancode, 0, 0);
        return 0;
    }
    case SDL_EVENT_KEY_UP:
        if ((int)e->key.scancode == g_swallow_scancode) { g_swallow_scancode = -1; return 0; }
        bm_ev_push(BM_IN_KEY, 0, (uint16_t)e->key.scancode, 0, 0);
        return 0;
    case SDL_EVENT_MOUSE_MOTION: {
        int32_t x, y; bm_norm(e->motion.x, e->motion.y, &x, &y);
        bm_ev_push(BM_IN_MOVE, 0, 0, x, y);
        return 0;
    }
    case SDL_EVENT_MOUSE_BUTTON_DOWN:
    case SDL_EVENT_MOUSE_BUTTON_UP: {
        if (e->button.button < 1 || e->button.button > 3) return 0;
        int32_t x, y; bm_norm(e->button.x, e->button.y, &x, &y);
        bm_ev_push(BM_IN_BUTTON, e->button.button, e->type == SDL_EVENT_MOUSE_BUTTON_DOWN ? 1 : 0, x, y);
        return 0;
    }
    case SDL_EVENT_MOUSE_WHEEL: {
        g_wheel_rx += -e->wheel.x * 40.0f; g_wheel_ry += e->wheel.y * 40.0f;
        int32_t dx = (int32_t)g_wheel_rx, dy = (int32_t)g_wheel_ry;
        g_wheel_rx -= dx; g_wheel_ry -= dy;
        if (dx || dy) bm_ev_push(BM_IN_WHEEL, 0, 0, dx, dy);
        return 0;
    }
    default:
        return 0;
    }
}

// Waits up to timeout_ms for something to do. Bits: 1 quit, 2 a frame is waiting, 4 input is waiting.
int bm_win_wait(int timeout_ms) {
    int out = 0;
    SDL_Event e;
    if (SDL_WaitEventTimeout(&e, timeout_ms)) {
        do { out |= bm_handle(&e) & 1; } while (SDL_PollEvent(&e));
    }
    pthread_mutex_lock(&g_frame_mu);
    if (g_ready) out |= 2;
    pthread_mutex_unlock(&g_frame_mu);
    if (g_evq_len > 0) out |= 4;
    return out;
}

int bm_input_take(uint8_t *buf, size_t cap_events) {
    size_t n = (size_t)g_evq_len < cap_events ? (size_t)g_evq_len : cap_events;
    memcpy(buf, g_evq, n * BM_INPUT_EVENT_SIZE);
    if (n < (size_t)g_evq_len) memmove(g_evq, g_evq + n, ((size_t)g_evq_len - n) * BM_INPUT_EVENT_SIZE);
    g_evq_len -= (int)n;
    return (int)n;
}

// Network thread: decode one access unit and park the picture for the main thread.
int bm_decode(const uint8_t *data, size_t len, uint32_t *decode_us) {
    uint64_t t0 = bm_mono_us();
    if (len + AV_INPUT_BUFFER_PADDING_SIZE > g_in_cap) {
        g_in_cap = (len + AV_INPUT_BUFFER_PADDING_SIZE) * 2;
        g_in = realloc(g_in, g_in_cap);
    }
    memcpy(g_in, data, len);
    memset(g_in + len, 0, AV_INPUT_BUFFER_PADDING_SIZE);
    g_pkt->data = g_in; g_pkt->size = (int)len;
    if (avcodec_send_packet(g_ctx, g_pkt) < 0) return -1;
    int r = avcodec_receive_frame(g_ctx, g_frame);
    if (r == AVERROR(EAGAIN)) return 1;
    if (r < 0) return -2;
    if (!g_dec_sw) g_dec_sw = av_frame_alloc();
    AVFrame *out = av_frame_alloc();
    if (g_frame->format == AV_PIX_FMT_VAAPI) {
        out->format = AV_PIX_FMT_NV12;
        if (av_hwframe_transfer_data(out, g_frame, 0) < 0) { av_frame_free(&out); av_frame_unref(g_frame); return -3; }
    } else {
        av_frame_move_ref(out, g_frame);
    }
    av_frame_unref(g_frame);
    pthread_mutex_lock(&g_frame_mu);
    AVFrame *old = g_ready;
    g_ready = out; // a picture nobody showed yet is simply replaced by the newer one
    pthread_mutex_unlock(&g_frame_mu);
    if (old) av_frame_free(&old);
    *decode_us = (uint32_t)(bm_mono_us() - t0);
    SDL_Event wake; SDL_zero(wake); wake.type = g_wake_event;
    SDL_PushEvent(&wake);
    return 0;
}

// Main thread: show the parked picture. 0 = shown, 1 = nothing waiting, <0 = error.
int bm_present(uint32_t *present_us) {
    pthread_mutex_lock(&g_frame_mu);
    AVFrame *f = g_ready; g_ready = NULL;
    pthread_mutex_unlock(&g_frame_mu);
    if (!f) return 1;
    uint64_t t1 = bm_mono_us();
    int nv12 = f->format == AV_PIX_FMT_NV12;
    if (!nv12 && f->format != AV_PIX_FMT_YUV420P && f->format != AV_PIX_FMT_YUVJ420P) { av_frame_free(&f); return -4; }
    if (!g_tex || g_tw != f->width || g_th != f->height || g_tfmt != f->format) {
        if (g_tex) SDL_DestroyTexture(g_tex);
        g_tex = SDL_CreateTexture(g_ren, nv12 ? SDL_PIXELFORMAT_NV12 : SDL_PIXELFORMAT_IYUV, SDL_TEXTUREACCESS_STREAMING, f->width, f->height);
        g_tw = f->width; g_th = f->height; g_tfmt = f->format;
        if (!g_tex) { av_frame_free(&f); return -5; }
        SDL_SetTextureScaleMode(g_tex, SDL_SCALEMODE_LINEAR);
        bm_layout();
    }
    if (nv12) SDL_UpdateNVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1]);
    else SDL_UpdateYUVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1], f->data[2], f->linesize[2]);
    av_frame_free(&f);
    // Draw into the picture rectangle, in renderer (pixel) units.
    int ow = 0, oh = 0, ww = 1, wh = 1;
    SDL_GetCurrentRenderOutputSize(g_ren, &ow, &oh);
    SDL_GetWindowSize(g_win, &ww, &wh);
    float sx = ww > 0 ? (float)ow / ww : 1, sy = wh > 0 ? (float)oh / wh : 1;
    SDL_FRect dst = { g_dst.x * sx, g_dst.y * sy, g_dst.w * sx, g_dst.h * sy };
    SDL_RenderClear(g_ren);
    SDL_RenderTexture(g_ren, g_tex, NULL, &dst);
    SDL_RenderPresent(g_ren);
    *present_us = (uint32_t)(bm_mono_us() - t1);
    return 0;
}
