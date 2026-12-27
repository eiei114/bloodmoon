// Prints the constants and struct offsets the Rust (and Blood) viewer glue needs from the SDL3 and
// FFmpeg headers installed on this machine. core/build.rs compiles and runs it, so the glue never
// carries numbers copied from a header by hand.
#include <SDL3/SDL.h>
#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_drm.h>
#include <libavutil/pixfmt.h>
#include <errno.h>
#include <stddef.h>
#include <stdio.h>

#define C(name, value) printf("pub const %s: i64 = %lld;\n", name, (long long)(value))
#define V(x) C(#x, x)
#define OFF(name, type, field) C(name, offsetof(type, field))

int main(void) {
    V(SDL_INIT_VIDEO); V(SDL_WINDOW_OPENGL); V(SDL_WINDOW_HIGH_PIXEL_DENSITY);
    V(SDL_GL_CONTEXT_PROFILE_MASK); V(SDL_GL_CONTEXT_PROFILE_ES); V(SDL_GL_CONTEXT_MAJOR_VERSION); V(SDL_GL_CONTEXT_MINOR_VERSION);
    V(SDL_EVENT_QUIT); V(SDL_EVENT_WINDOW_CLOSE_REQUESTED); V(SDL_EVENT_WINDOW_FOCUS_LOST); V(SDL_EVENT_WINDOW_RESIZED);
    V(SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED); V(SDL_EVENT_KEY_DOWN); V(SDL_EVENT_KEY_UP); V(SDL_EVENT_MOUSE_MOTION);
    V(SDL_EVENT_MOUSE_BUTTON_DOWN); V(SDL_EVENT_MOUSE_BUTTON_UP); V(SDL_EVENT_MOUSE_WHEEL);
    V(SDL_KMOD_CTRL); V(SDL_KMOD_ALT); V(SDL_KMOD_SHIFT);
    V(SDL_SCANCODE_Q); V(SDL_SCANCODE_X); V(SDL_SCANCODE_G);
    C("SDL_EVENT_SIZE", sizeof(SDL_Event));
    OFF("KEY_SCANCODE", SDL_KeyboardEvent, scancode); OFF("KEY_MOD", SDL_KeyboardEvent, mod); OFF("KEY_REPEAT", SDL_KeyboardEvent, repeat);
    OFF("MOTION_X", SDL_MouseMotionEvent, x); OFF("MOTION_Y", SDL_MouseMotionEvent, y);
    OFF("BUTTON_BUTTON", SDL_MouseButtonEvent, button); OFF("BUTTON_X", SDL_MouseButtonEvent, x); OFF("BUTTON_Y", SDL_MouseButtonEvent, y);
    OFF("WHEEL_X", SDL_MouseWheelEvent, x); OFF("WHEEL_Y", SDL_MouseWheelEvent, y);

    V(AV_CODEC_ID_HEVC); V(AV_HWDEVICE_TYPE_VAAPI); V(AV_PIX_FMT_NONE); V(AV_PIX_FMT_VAAPI); V(AV_PIX_FMT_DRM_PRIME);
    V(AV_PIX_FMT_NV12); V(AV_PIX_FMT_YUV420P); V(AV_PIX_FMT_YUVJ420P);
    V(AV_CODEC_FLAG_LOW_DELAY); V(AV_INPUT_BUFFER_PADDING_SIZE); V(AV_HWFRAME_MAP_READ);
    C("AVERROR_EAGAIN", AVERROR(EAGAIN));
    OFF("CTX_FLAGS", AVCodecContext, flags); OFF("CTX_THREAD_COUNT", AVCodecContext, thread_count);
    OFF("CTX_HW_DEVICE_CTX", AVCodecContext, hw_device_ctx); OFF("CTX_GET_FORMAT", AVCodecContext, get_format);
    OFF("CTX_EXTRA_HW_FRAMES", AVCodecContext, extra_hw_frames);
    OFF("PKT_DATA", AVPacket, data); OFF("PKT_SIZE", AVPacket, size);
    OFF("FRAME_DATA", AVFrame, data); OFF("FRAME_LINESIZE", AVFrame, linesize); OFF("FRAME_WIDTH", AVFrame, width);
    OFF("FRAME_HEIGHT", AVFrame, height); OFF("FRAME_FORMAT", AVFrame, format);
    C("DRM_DESC_SIZE", sizeof(AVDRMFrameDescriptor)); C("DRM_MAX_PLANES", AV_DRM_MAX_PLANES);
    return 0;
}
