// Linux receiver glue: HEVC decode (VAAPI when available) and an SDL3 window.
// The language side hands over complete access units; this file shows them.
#include <SDL3/SDL.h>
#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext.h>
#include <libavutil/pixfmt.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../sk_shim.h"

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

int sk_win_open(int width, int height, const char *title) {
    SDL_SetAppMetadata("sakusaku-view", "0.1", "dev.sakusaku.view");
    if (!SDL_Init(SDL_INIT_VIDEO)) { fprintf(stderr, "sk: SDL_Init: %s\n", SDL_GetError()); return -1; }
    // Not resizable: the compositor floats fixed-size windows instead of tiling them.
    g_win = SDL_CreateWindow(title, width, height, SDL_WINDOW_HIGH_PIXEL_DENSITY);
    if (!g_win) { fprintf(stderr, "sk: window: %s\n", SDL_GetError()); return -2; }
    g_ren = SDL_CreateRenderer(g_win, NULL);
    if (!g_ren) { fprintf(stderr, "sk: renderer: %s\n", SDL_GetError()); return -3; }
    SDL_SetRenderVSync(g_ren, 0);
    SDL_SetRenderDrawColor(g_ren, 0, 0, 0, 255);
    SDL_RenderClear(g_ren);
    SDL_RenderPresent(g_ren);
    fprintf(stderr, "sk: video driver %s, renderer %s\n", SDL_GetCurrentVideoDriver(), SDL_GetRendererName(g_ren));
    return 0;
}

static enum AVPixelFormat sk_pick(AVCodecContext *c, const enum AVPixelFormat *fmts) {
    (void)c;
    for (const enum AVPixelFormat *p = fmts; *p != AV_PIX_FMT_NONE; p++)
        if (*p == AV_PIX_FMT_VAAPI) return *p;
    return fmts[0];
}

int sk_dec_open(int use_vaapi) {
    const AVCodec *codec = avcodec_find_decoder(AV_CODEC_ID_HEVC);
    if (!codec) return -1;
    g_ctx = avcodec_alloc_context3(codec);
    g_ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
    g_ctx->thread_count = 1;
    if (use_vaapi) {
        if (av_hwdevice_ctx_create(&g_hw, AV_HWDEVICE_TYPE_VAAPI, NULL, NULL, 0) == 0) {
            g_ctx->hw_device_ctx = av_buffer_ref(g_hw);
            g_ctx->get_format = sk_pick;
        } else {
            fprintf(stderr, "sk: VAAPI unavailable, decoding on the CPU\n");
        }
    }
    if (avcodec_open2(g_ctx, codec, NULL) < 0) return -2;
    g_frame = av_frame_alloc(); g_sw = av_frame_alloc(); g_pkt = av_packet_alloc();
    return 0;
}

int sk_decode_present(const uint8_t *data, size_t len, uint32_t *decode_us, uint32_t *present_us) {
    uint64_t t0 = sk_mono_us();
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
    uint64_t t1 = sk_mono_us();
    int nv12 = f->format == AV_PIX_FMT_NV12;
    if (!nv12 && f->format != AV_PIX_FMT_YUV420P && f->format != AV_PIX_FMT_YUVJ420P) {
        fprintf(stderr, "sk: unexpected pixel format %d\n", f->format);
        av_frame_unref(g_frame);
        return -4;
    }
    if (!g_tex || g_tw != f->width || g_th != f->height || g_tfmt != f->format) {
        if (g_tex) SDL_DestroyTexture(g_tex);
        g_tex = SDL_CreateTexture(g_ren, nv12 ? SDL_PIXELFORMAT_NV12 : SDL_PIXELFORMAT_IYUV, SDL_TEXTUREACCESS_STREAMING, f->width, f->height);
        g_tw = f->width; g_th = f->height; g_tfmt = f->format;
        if (!g_tex) { fprintf(stderr, "sk: texture: %s\n", SDL_GetError()); return -5; }
        SDL_SetTextureScaleMode(g_tex, SDL_SCALEMODE_LINEAR);
    }
    if (nv12) SDL_UpdateNVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1]);
    else SDL_UpdateYUVTexture(g_tex, NULL, f->data[0], f->linesize[0], f->data[1], f->linesize[1], f->data[2], f->linesize[2]);
    SDL_RenderTexture(g_ren, g_tex, NULL, NULL);
    SDL_RenderPresent(g_ren);
    uint64_t t2 = sk_mono_us();
    av_frame_unref(g_frame);
    *decode_us = (uint32_t)(t1 - t0);
    *present_us = (uint32_t)(t2 - t1);
    return 0;
}

int sk_win_poll(void) {
    int out = 0;
    SDL_Event e;
    while (SDL_PollEvent(&e)) {
        if (e.type == SDL_EVENT_QUIT || e.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED) out |= 1;
    }
    return out;
}

void sk_close(void) {
    if (g_tex) SDL_DestroyTexture(g_tex);
    if (g_ren) SDL_DestroyRenderer(g_ren);
    if (g_win) SDL_DestroyWindow(g_win);
    SDL_Quit();
    if (g_ctx) avcodec_free_context(&g_ctx);
    if (g_hw) av_buffer_unref(&g_hw);
}
