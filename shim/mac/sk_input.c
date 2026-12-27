// macOS sender glue, input side: turns the viewer's input events into real keyboard and mouse events.
// Needs the Accessibility permission (System Settings > Privacy & Security) for the process that runs it.
#include <ApplicationServices/ApplicationServices.h>
#include <string.h>
#include <unistd.h>
#include "../sk_shim.h"

// USB HID keyboard usage -> macOS virtual keycode. 0xFF = no mapping.
static const uint8_t HID_TO_MAC[256] = {
    [0 ... 255] = 0xFF,
    [4] = 0x00, [5] = 0x0B, [6] = 0x08, [7] = 0x02, [8] = 0x0E, [9] = 0x03, [10] = 0x05, [11] = 0x04, [12] = 0x22,
    [13] = 0x26, [14] = 0x28, [15] = 0x25, [16] = 0x2E, [17] = 0x2D, [18] = 0x1F, [19] = 0x23, [20] = 0x0C,
    [21] = 0x0F, [22] = 0x01, [23] = 0x11, [24] = 0x20, [25] = 0x09, [26] = 0x0D, [27] = 0x07, [28] = 0x10, [29] = 0x06,
    [30] = 0x12, [31] = 0x13, [32] = 0x14, [33] = 0x15, [34] = 0x17, [35] = 0x16, [36] = 0x1A, [37] = 0x1C, [38] = 0x19, [39] = 0x1D,
    [40] = 0x24, [41] = 0x35, [42] = 0x33, [43] = 0x30, [44] = 0x31, [45] = 0x1B, [46] = 0x18, [47] = 0x21, [48] = 0x1E,
    [49] = 0x2A, [50] = 0x2A, [51] = 0x29, [52] = 0x27, [53] = 0x32, [54] = 0x2B, [55] = 0x2F, [56] = 0x2C, [57] = 0x39,
    [58] = 0x7A, [59] = 0x78, [60] = 0x63, [61] = 0x76, [62] = 0x60, [63] = 0x61, [64] = 0x62, [65] = 0x64, [66] = 0x65,
    [67] = 0x6D, [68] = 0x67, [69] = 0x6F,
    [73] = 0x72, [74] = 0x73, [75] = 0x74, [76] = 0x75, [77] = 0x77, [78] = 0x79, [79] = 0x7C, [80] = 0x7B, [81] = 0x7D, [82] = 0x7E,
    [84] = 0x4B, [85] = 0x43, [86] = 0x4E, [87] = 0x45, [88] = 0x4C,
    [89] = 0x53, [90] = 0x54, [91] = 0x55, [92] = 0x56, [93] = 0x57, [94] = 0x58, [95] = 0x59, [96] = 0x5B, [97] = 0x5C, [98] = 0x52, [99] = 0x41,
    [100] = 0x0A, [103] = 0x51,
    [135] = 0x5E, [137] = 0x5D, [144] = 0x68, [145] = 0x66,
    [224] = 0x3B, [225] = 0x38, [226] = 0x3A, [227] = 0x37, [228] = 0x3E, [229] = 0x3C, [230] = 0x3D, [231] = 0x36,
};

static uint8_t g_key_down[256];   // by HID usage
static int g_buttons;             // bit 0 left, 1 right, 2 middle
static CGPoint g_pos;
static uint64_t g_last_click_us;
static CGPoint g_last_click_pos;
static int g_click_count;

static CGEventFlags flags_for(uint32_t mods) {
    CGEventFlags f = 0;
    if (mods & 1) f |= kCGEventFlagMaskShift;
    if (mods & 2) f |= kCGEventFlagMaskControl;
    if (mods & 4) f |= kCGEventFlagMaskAlternate;
    if (mods & 8) f |= kCGEventFlagMaskCommand;
    if (mods & 16) f |= kCGEventFlagMaskAlphaShift;
    return f;
}

static uint32_t held_mods(void) {
    uint32_t m = 0;
    if (g_key_down[225] || g_key_down[229]) m |= 1;
    if (g_key_down[224] || g_key_down[228]) m |= 2;
    if (g_key_down[226] || g_key_down[230]) m |= 4;
    if (g_key_down[227] || g_key_down[231]) m |= 8;
    return m;
}

static void post_key(int usage, int down) {
    uint8_t vk = HID_TO_MAC[usage & 0xFF];
    if (vk == 0xFF) return;
    g_key_down[usage & 0xFF] = down ? 1 : 0;
    CGEventRef ev = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)vk, down ? true : false);
    if (!ev) return;
    CGEventSetFlags(ev, flags_for(held_mods()));
    CGEventPost(kCGHIDEventTap, ev);
    CFRelease(ev);
}

static CGPoint to_point(int32_t x, int32_t y) {
    CGRect b = CGDisplayBounds(CGMainDisplayID());
    double fx = x < 0 ? 0 : (x > 65535 ? 65535 : x), fy = y < 0 ? 0 : (y > 65535 ? 65535 : y);
    return CGPointMake(b.origin.x + fx / 65535.0 * (b.size.width - 1), b.origin.y + fy / 65535.0 * (b.size.height - 1));
}

static void post_mouse(CGEventType type, CGMouseButton button, int clicks) {
    CGEventRef ev = CGEventCreateMouseEvent(NULL, type, g_pos, button);
    if (!ev) return;
    if (clicks > 0) CGEventSetIntegerValueField(ev, kCGMouseEventClickState, clicks);
    CGEventSetFlags(ev, flags_for(held_mods()));
    CGEventPost(kCGHIDEventTap, ev);
    CFRelease(ev);
}

static void release_all(void) {
    for (int u = 0; u < 256; u++) if (g_key_down[u]) post_key(u, 0);
    if (g_buttons & 1) post_mouse(kCGEventLeftMouseUp, kCGMouseButtonLeft, 1);
    if (g_buttons & 2) post_mouse(kCGEventRightMouseUp, kCGMouseButtonRight, 1);
    if (g_buttons & 4) post_mouse(kCGEventOtherMouseUp, kCGMouseButtonCenter, 1);
    g_buttons = 0;
}

int sk_input_allowed(void) { return AXIsProcessTrusted() ? 1 : 0; }

void sk_input_apply(const uint8_t *events, size_t count) {
    for (size_t i = 0; i < count; i++) {
        const uint8_t *e = events + i * SK_INPUT_EVENT_SIZE;
        uint8_t kind = e[0], a = e[1];
        uint16_t code = (uint16_t)(e[2] | (e[3] << 8));
        int32_t x, y;
        memcpy(&x, e + 4, 4); memcpy(&y, e + 8, 4);
        switch (kind) {
        case SK_IN_KEY:
            post_key(code, a);
            break;
        case SK_IN_MOVE: {
            g_pos = to_point(x, y);
            CGEventType t = kCGEventMouseMoved; CGMouseButton b = kCGMouseButtonLeft;
            if (g_buttons & 1) t = kCGEventLeftMouseDragged;
            else if (g_buttons & 2) { t = kCGEventRightMouseDragged; b = kCGMouseButtonRight; }
            else if (g_buttons & 4) { t = kCGEventOtherMouseDragged; b = kCGMouseButtonCenter; }
            post_mouse(t, b, 0);
            break;
        }
        case SK_IN_BUTTON: {
            g_pos = to_point(x, y);
            int down = code ? 1 : 0, bit = a == 1 ? 1 : (a == 3 ? 2 : 4);
            CGMouseButton b = a == 1 ? kCGMouseButtonLeft : (a == 3 ? kCGMouseButtonRight : kCGMouseButtonCenter);
            CGEventType t = a == 1 ? (down ? kCGEventLeftMouseDown : kCGEventLeftMouseUp)
                          : a == 3 ? (down ? kCGEventRightMouseDown : kCGEventRightMouseUp)
                                   : (down ? kCGEventOtherMouseDown : kCGEventOtherMouseUp);
            if (down) {
                uint64_t now = sk_mono_us();
                double dx = g_pos.x - g_last_click_pos.x, dy = g_pos.y - g_last_click_pos.y;
                g_click_count = (now - g_last_click_us < 400000 && dx * dx + dy * dy < 25.0) ? g_click_count + 1 : 1;
                g_last_click_us = now; g_last_click_pos = g_pos;
                g_buttons |= bit;
            } else {
                g_buttons &= ~bit;
            }
            post_mouse(t, b, g_click_count > 0 ? g_click_count : 1);
            break;
        }
        case SK_IN_WHEEL: {
            CGEventRef ev = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 2, y, x);
            if (ev) { CGEventSetFlags(ev, flags_for(held_mods())); CGEventPost(kCGHIDEventTap, ev); CFRelease(ev); }
            break;
        }
        case SK_IN_RELEASE_ALL:
            release_all();
            break;
        default:
            break;
        }
    }
}

void sk_input_release_all(void) { release_all(); }

int sk_display_size(int *width, int *height) {
    CGDirectDisplayID d = CGMainDisplayID();
    *width = (int)CGDisplayPixelsWide(d);
    *height = (int)CGDisplayPixelsHigh(d);
    CGDisplayModeRef mode = CGDisplayCopyDisplayMode(d);
    if (mode) {
        *width = (int)CGDisplayModeGetPixelWidth(mode);
        *height = (int)CGDisplayModeGetPixelHeight(mode);
        CGDisplayModeRelease(mode);
    }
    return 0;
}

int sk_hostname(uint8_t *buf, size_t cap) {
    char name[256];
    if (gethostname(name, sizeof name) != 0) return 0;
    name[sizeof name - 1] = 0;
    char *dot = strchr(name, '.');
    if (dot) *dot = 0;
    size_t n = strlen(name);
    if (n > cap) n = cap;
    memcpy(buf, name, n);
    return (int)n;
}
