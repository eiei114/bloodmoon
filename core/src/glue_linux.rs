//! Linux viewer glue in Rust: the SDL3 window, input capture, HEVC decode, and the picture on screen.
//! Round 1 of rewriting the C glue (shim/linux/sk_view.c). What changed on the way:
//!   * No copy of the picture through main memory. The VAAPI surface is handed to OpenGL as dmabufs
//!     (one image for luma, one for chroma) and a small shader does the colour conversion. The C
//!     version read every frame back to RAM and uploaded it again as a texture.
//!   * Numbers from the SDL3 and FFmpeg headers come from tools/gen-ffi.c at build time.
//! Round 3 (back from Blood): one thread. The window exposes the Wayland connection so the caller
//! can sleep on it together with the socket, and a picture goes from decode to screen directly.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr::{null, null_mut};

#[allow(dead_code)]
mod k { include!(concat!(env!("OUT_DIR"), "/ffi_consts.rs")); }

pub const EVENT: usize = 12;
const IN_KEY: u8 = 1;
const IN_MOVE: u8 = 2;
const IN_BUTTON: u8 = 3;
const IN_WHEEL: u8 = 4;
const IN_RELEASE_ALL: u8 = 5;

#[link(name = "SDL3")]
extern "C" {
    fn SDL_SetAppMetadata(name: *const c_char, version: *const c_char, id: *const c_char) -> bool;
    fn SDL_Init(flags: u32) -> bool;
    fn SDL_Quit();
    fn SDL_GetError() -> *const c_char;
    fn SDL_GL_SetAttribute(attr: c_int, value: c_int) -> bool;
    fn SDL_CreateWindow(title: *const c_char, w: c_int, h: c_int, flags: u64) -> *mut c_void;
    fn SDL_DestroyWindow(window: *mut c_void);
    fn SDL_GL_CreateContext(window: *mut c_void) -> *mut c_void;
    fn SDL_GL_SetSwapInterval(interval: c_int) -> bool;
    fn SDL_GL_SwapWindow(window: *mut c_void) -> bool;
    fn SDL_GetWindowSize(window: *mut c_void, w: *mut c_int, h: *mut c_int) -> bool;
    fn SDL_GetWindowSizeInPixels(window: *mut c_void, w: *mut c_int, h: *mut c_int) -> bool;
    fn SDL_SetWindowFullscreen(window: *mut c_void, fullscreen: bool) -> bool;
    fn SDL_SetWindowKeyboardGrab(window: *mut c_void, grabbed: bool) -> bool;
    fn SDL_PumpEvents();
    fn SDL_GetWindowProperties(window: *mut c_void) -> u32;
    fn SDL_GetPointerProperty(props: u32, name: *const c_char, fallback: *mut c_void) -> *mut c_void;
    fn SDL_PollEvent(event: *mut u8) -> bool;
}

#[link(name = "wayland-client")]
extern "C" {
    fn wl_display_get_fd(display: *mut c_void) -> c_int;
}

#[link(name = "avcodec")]
extern "C" {
    fn avcodec_find_decoder(id: c_int) -> *const c_void;
    fn avcodec_alloc_context3(codec: *const c_void) -> *mut u8;
    fn avcodec_open2(ctx: *mut u8, codec: *const c_void, options: *mut c_void) -> c_int;
    fn avcodec_send_packet(ctx: *mut u8, pkt: *const u8) -> c_int;
    fn avcodec_receive_frame(ctx: *mut u8, frame: *mut u8) -> c_int;
    fn av_packet_alloc() -> *mut u8;
}

#[link(name = "avutil")]
extern "C" {
    fn av_frame_alloc() -> *mut u8;
    fn av_frame_free(frame: *mut *mut u8);
    fn av_frame_unref(frame: *mut u8);
    fn av_frame_move_ref(dst: *mut u8, src: *mut u8);
    fn av_hwdevice_ctx_create(ctx: *mut *mut c_void, kind: c_int, device: *const c_char, opts: *mut c_void, flags: c_int) -> c_int;
    fn av_buffer_ref(buf: *mut c_void) -> *mut c_void;
    fn av_hwframe_map(dst: *mut u8, src: *const u8, flags: c_int) -> c_int;
    fn av_hwframe_transfer_data(dst: *mut u8, src: *const u8, flags: c_int) -> c_int;
}

#[link(name = "EGL")]
extern "C" {
    fn eglGetCurrentDisplay() -> *mut c_void;
    fn eglCreateImage(dpy: *mut c_void, ctx: *mut c_void, target: u32, buffer: *mut c_void, attribs: *const isize) -> *mut c_void;
    fn eglDestroyImage(dpy: *mut c_void, image: *mut c_void) -> u32;
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
}

#[link(name = "GLESv2")]
extern "C" {
    fn glGenTextures(n: i32, textures: *mut u32);
    fn glBindTexture(target: u32, texture: u32);
    fn glTexParameteri(target: u32, pname: u32, param: i32);
    fn glActiveTexture(texture: u32);
    fn glTexImage2D(target: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, pixels: *const c_void);
    fn glPixelStorei(pname: u32, param: i32);
    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(shader: u32, count: i32, string: *const *const c_char, length: *const i32);
    fn glCompileShader(shader: u32);
    fn glGetShaderiv(shader: u32, pname: u32, params: *mut i32);
    fn glCreateProgram() -> u32;
    fn glAttachShader(program: u32, shader: u32);
    fn glBindAttribLocation(program: u32, index: u32, name: *const c_char);
    fn glLinkProgram(program: u32);
    fn glGetProgramiv(program: u32, pname: u32, params: *mut i32);
    fn glUseProgram(program: u32);
    fn glGetUniformLocation(program: u32, name: *const c_char) -> i32;
    fn glUniform1i(location: i32, v: i32);
    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glVertexAttribPointer(index: u32, size: i32, kind: u32, normalized: u8, stride: i32, pointer: *const c_void);
    fn glEnableVertexAttribArray(index: u32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
}

extern "C" { fn sk_mono_us() -> u64; }

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_LINEAR: i32 = 0x2601;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
const EGL_LINUX_DMA_BUF_EXT: u32 = 0x3270;
const DRM_FORMAT_R8: u32 = 0x2020_3852;
const DRM_FORMAT_GR88: u32 = 0x3838_5247;

#[repr(C)]
#[derive(Clone, Copy)]
struct DrmObject { fd: c_int, size: usize, modifier: u64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmPlane { object_index: c_int, offset: isize, pitch: isize }
#[repr(C)]
#[derive(Clone, Copy)]
struct DrmLayer { format: u32, nb_planes: c_int, planes: [DrmPlane; 4] }
#[repr(C)]
struct DrmDesc { nb_objects: c_int, objects: [DrmObject; 4], nb_layers: c_int, layers: [DrmLayer; 4] }

unsafe fn rd_i32(p: *const u8, off: i64) -> i32 { (p.offset(off as isize) as *const i32).read_unaligned() }
unsafe fn wr_i32(p: *mut u8, off: i64, v: i32) { (p.offset(off as isize) as *mut i32).write_unaligned(v) }
unsafe fn rd_ptr(p: *const u8, off: i64) -> *mut u8 { (p.offset(off as isize) as *const *mut u8).read_unaligned() }
unsafe fn wr_ptr(p: *mut u8, off: i64, v: *mut c_void) { (p.offset(off as isize) as *mut *mut c_void).write_unaligned(v) }
unsafe fn rd_f32(p: *const u8, off: i64) -> f32 { (p.offset(off as isize) as *const f32).read_unaligned() }

fn sdl_error() -> String { unsafe { std::ffi::CStr::from_ptr(SDL_GetError()).to_string_lossy().into_owned() } }

/// A decoded picture, on its way to the window.
pub struct Picture { frame: *mut u8, width: i32, height: i32, format: i32 }
impl Drop for Picture {
    fn drop(&mut self) { unsafe { av_frame_free(&mut self.frame) } }
}

// ---- decode ----

pub struct Decoder { ctx: *mut u8, pkt: *mut u8, frame: *mut u8, input: Vec<u8>, zero_copy: bool }

impl Decoder {
    pub fn open(use_vaapi: bool) -> Result<Decoder, String> {
        unsafe {
            let codec = avcodec_find_decoder(k::AV_CODEC_ID_HEVC as c_int);
            if codec.is_null() { return Err("no HEVC decoder".into()); }
            let ctx = avcodec_alloc_context3(codec);
            wr_i32(ctx, k::CTX_FLAGS, rd_i32(ctx, k::CTX_FLAGS) | k::AV_CODEC_FLAG_LOW_DELAY as i32);
            wr_i32(ctx, k::CTX_THREAD_COUNT, 1);
            let mut hw = false;
            if use_vaapi {
                let mut device: *mut c_void = null_mut();
                if av_hwdevice_ctx_create(&mut device, k::AV_HWDEVICE_TYPE_VAAPI as c_int, null(), null_mut(), 0) == 0 {
                    wr_ptr(ctx, k::CTX_HW_DEVICE_CTX, av_buffer_ref(device));
                    // No get_format callback: with a device set, FFmpeg picks the VAAPI format by itself.
                    // Two pictures stay mapped for the window (the one shown and the one waiting).
                    wr_i32(ctx, k::CTX_EXTRA_HW_FRAMES, 4);
                    hw = true;
                } else {
                    eprintln!("sk: VAAPI unavailable, decoding on the CPU");
                }
            }
            if avcodec_open2(ctx, codec, null_mut()) < 0 { return Err("decoder failed to open".into()); }
            Ok(Decoder { ctx, pkt: av_packet_alloc(), frame: av_frame_alloc(), input: Vec::new(), zero_copy: hw && std::env::var("SK_NO_ZERO_COPY").is_err() })
        }
    }

    /// Decodes one access unit. Ok(None) = the decoder wants more data, Err = ask the sender for a keyframe.
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Picture>, ()> {
        unsafe {
            let pad = k::AV_INPUT_BUFFER_PADDING_SIZE as usize;
            self.input.clear();
            self.input.extend_from_slice(data);
            self.input.resize(data.len() + pad, 0);
            wr_ptr(self.pkt, k::PKT_DATA, self.input.as_mut_ptr() as *mut c_void);
            wr_i32(self.pkt, k::PKT_SIZE, data.len() as i32);
            if avcodec_send_packet(self.ctx, self.pkt) < 0 { return Err(()); }
            let r = avcodec_receive_frame(self.ctx, self.frame);
            if r == k::AVERROR_EAGAIN as c_int { return Ok(None); }
            if r < 0 { return Err(()); }
            let (w, h, format) = (rd_i32(self.frame, k::FRAME_WIDTH), rd_i32(self.frame, k::FRAME_HEIGHT), rd_i32(self.frame, k::FRAME_FORMAT));
            let mut out = av_frame_alloc();
            let mut out_format = format;
            if format == k::AV_PIX_FMT_VAAPI as i32 {
                // Hand the surface over as dmabufs. If the driver refuses, copy it to memory instead.
                wr_i32(out, k::FRAME_FORMAT, k::AV_PIX_FMT_DRM_PRIME as i32);
                if self.zero_copy && av_hwframe_map(out, self.frame, k::AV_HWFRAME_MAP_READ as c_int) == 0 {
                    out_format = k::AV_PIX_FMT_DRM_PRIME as i32;
                } else {
                    if self.zero_copy { eprintln!("sk: this driver cannot share surfaces, copying frames through memory"); self.zero_copy = false; }
                    av_frame_unref(out);
                    wr_i32(out, k::FRAME_FORMAT, k::AV_PIX_FMT_NV12 as i32);
                    if av_hwframe_transfer_data(out, self.frame, 0) < 0 { av_frame_free(&mut out); av_frame_unref(self.frame); return Err(()); }
                    out_format = k::AV_PIX_FMT_NV12 as i32;
                }
            } else {
                av_frame_move_ref(out, self.frame);
            }
            av_frame_unref(self.frame);
            Ok(Some(Picture { frame: out, width: w, height: h, format: out_format }))
        }
    }
}

// ---- window, input and drawing ----

const VERTEX: &str = "#version 300 es\nin vec2 pos; in vec2 uv; out vec2 v;\nvoid main() { v = uv; gl_Position = vec4(pos, 0.0, 1.0); }\n";
// BT.709, limited range. mode 0: chroma interleaved in one texture (NV12). mode 1: three planes (I420).
const FRAGMENT: &str = "#version 300 es\nprecision mediump float;\nuniform sampler2D ty; uniform sampler2D tuv; uniform sampler2D tv; uniform int mode;\nin vec2 v; out vec4 o;\nvoid main() {\n  float y = (texture(ty, v).r - 0.0627451) * 1.1643836;\n  vec2 c = mode == 0 ? texture(tuv, v).rg : vec2(texture(tuv, v).r, texture(tv, v).r);\n  c = (c - 0.5019608) * 1.1383929;\n  o = vec4(y + 1.5748 * c.y, y - 0.1873 * c.x - 0.4681 * c.y, y + 1.8556 * c.x, 1.0);\n}\n";

pub struct Window {
    win: *mut c_void,
    textures: [u32; 3],
    mode_uniform: i32,
    image_target: unsafe extern "C" fn(u32, *mut c_void),
    shown: Option<Picture>,
    queue: Vec<[u8; EVENT]>,
    picture: (i32, i32),
    dst: (f32, f32, f32, f32),
    fullscreen: bool,
    grab: bool,
    swallow: i32,
    wheel: (f32, f32),
    wl_fd: c_int,
    display: *mut c_void,
    feedback: Option<Feedback>,
}

unsafe fn shader(kind: u32, source: &str) -> Result<u32, String> {
    let s = glCreateShader(kind);
    let text = CString::new(source).unwrap();
    let ptr = text.as_ptr();
    glShaderSource(s, 1, &ptr, null());
    glCompileShader(s);
    let mut ok = 0;
    glGetShaderiv(s, 0x8B81, &mut ok);
    if ok == 0 { Err("shader failed to compile".into()) } else { Ok(s) }
}

impl Window {
    pub fn open(width: i32, height: i32, title: &str, fullscreen: bool) -> Result<Window, String> {
        unsafe {
            SDL_SetAppMetadata(c"sakusaku-view".as_ptr(), c"0.2".as_ptr(), c"dev.sakusaku.view".as_ptr());
            if !SDL_Init(k::SDL_INIT_VIDEO as u32) { return Err(format!("SDL_Init: {}", sdl_error())); }
            SDL_GL_SetAttribute(k::SDL_GL_CONTEXT_PROFILE_MASK as c_int, k::SDL_GL_CONTEXT_PROFILE_ES as c_int);
            SDL_GL_SetAttribute(k::SDL_GL_CONTEXT_MAJOR_VERSION as c_int, 3);
            SDL_GL_SetAttribute(k::SDL_GL_CONTEXT_MINOR_VERSION as c_int, 0);
            let title = CString::new(title).unwrap_or_default();
            // Not resizable: the compositor floats fixed-size windows instead of tiling them.
            let density = if std::env::var("SK_NO_HIDPI").is_ok() { 0 } else { k::SDL_WINDOW_HIGH_PIXEL_DENSITY };
            let win = SDL_CreateWindow(title.as_ptr(), width, height, (k::SDL_WINDOW_OPENGL | density) as u64);
            if win.is_null() { return Err(format!("window: {}", sdl_error())); }
            if SDL_GL_CreateContext(win).is_null() { return Err(format!("OpenGL ES context: {}", sdl_error())); }
            SDL_GL_SetSwapInterval(0);
            let target = eglGetProcAddress(c"glEGLImageTargetTexture2DOES".as_ptr());
            if target.is_null() { return Err("the OpenGL driver lacks EGL image textures".into()); }
            let program = glCreateProgram();
            glAttachShader(program, shader(0x8B31, VERTEX)?);
            glAttachShader(program, shader(0x8B30, FRAGMENT)?);
            glBindAttribLocation(program, 0, c"pos".as_ptr());
            glBindAttribLocation(program, 1, c"uv".as_ptr());
            glLinkProgram(program);
            let mut ok = 0;
            glGetProgramiv(program, 0x8B82, &mut ok);
            if ok == 0 { return Err("shader program failed to link".into()); }
            glUseProgram(program);
            glUniform1i(glGetUniformLocation(program, c"ty".as_ptr()), 0);
            glUniform1i(glGetUniformLocation(program, c"tuv".as_ptr()), 1);
            glUniform1i(glGetUniformLocation(program, c"tv".as_ptr()), 2);
            let mode_uniform = glGetUniformLocation(program, c"mode".as_ptr());
            let mut textures = [0u32; 3];
            glGenTextures(3, textures.as_mut_ptr());
            for (i, t) in textures.iter().enumerate() {
                glActiveTexture(GL_TEXTURE0 + i as u32);
                glBindTexture(GL_TEXTURE_2D, *t);
                for (name, value) in [(0x2801, GL_LINEAR), (0x2800, GL_LINEAR), (0x2802, GL_CLAMP_TO_EDGE), (0x2803, GL_CLAMP_TO_EDGE)] {
                    glTexParameteri(GL_TEXTURE_2D, name, value);
                }
            }
            // One full-window quad: position and texture coordinate per corner.
            static QUAD: [f32; 16] = [-1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0];
            glVertexAttribPointer(0, 2, 0x1406, 0, 16, QUAD.as_ptr() as *const c_void);
            glVertexAttribPointer(1, 2, 0x1406, 0, 16, QUAD.as_ptr().add(2) as *const c_void);
            glEnableVertexAttribArray(0);
            glEnableVertexAttribArray(1);
            glClearColor(0.0, 0.0, 0.0, 1.0);
            glClear(0x4000);
            SDL_GL_SwapWindow(win);
            let display = SDL_GetPointerProperty(SDL_GetWindowProperties(win), c"SDL.window.wayland.display".as_ptr(), null_mut());
            let mut w = Window {
                win, textures, mode_uniform, image_target: std::mem::transmute::<*const c_void, unsafe extern "C" fn(u32, *mut c_void)>(target),
                shown: None, queue: Vec::with_capacity(64), picture: (0, 0), dst: (0.0, 0.0, 1.0, 1.0),
                fullscreen: false, grab: false, swallow: -1, wheel: (0.0, 0.0),
                wl_fd: if display.is_null() { -1 } else { wl_display_get_fd(display) },
                display, feedback: None,
            };
            if fullscreen { SDL_SetWindowFullscreen(win, true); w.fullscreen = true; }
            w.layout();
            Ok(w)
        }
    }

    /// Where the picture sits inside the window (window coordinates), keeping its shape.
    fn layout(&mut self) {
        let (mut ww, mut wh) = (0, 0);
        unsafe { SDL_GetWindowSize(self.win, &mut ww, &mut wh) };
        let (ww, wh) = (ww.max(1) as f32, wh.max(1) as f32);
        if self.picture.0 <= 0 || self.picture.1 <= 0 { self.dst = (0.0, 0.0, ww, wh); return; }
        let (pw, ph) = (self.picture.0 as f32, self.picture.1 as f32);
        let s = (ww / pw).min(wh / ph);
        self.dst = ((ww - pw * s) / 2.0, (wh - ph * s) / 2.0, pw * s, ph * s);
    }

    fn norm(&self, x: f32, y: f32) -> (i32, i32) {
        let fx = ((x - self.dst.0) / self.dst.2).clamp(0.0, 1.0);
        let fy = ((y - self.dst.1) / self.dst.3).clamp(0.0, 1.0);
        ((fx * 65535.0) as i32, (fy * 65535.0) as i32)
    }

    fn push(&mut self, kind: u8, a: u8, code: u16, x: i32, y: i32) {
        // Keep only the newest pointer position.
        if kind == IN_MOVE && self.queue.last().is_some_and(|e| e[0] == IN_MOVE) { self.queue.pop(); }
        if self.queue.len() >= 256 { return; }
        let mut e = [0u8; EVENT];
        e[0] = kind; e[1] = a; e[2..4].copy_from_slice(&code.to_le_bytes());
        e[4..8].copy_from_slice(&x.to_le_bytes()); e[8..12].copy_from_slice(&y.to_le_bytes());
        self.queue.push(e);
    }

    /// Handles one SDL event. Returns true when the user asked to quit.
    unsafe fn handle(&mut self, e: &[u8; 128]) -> bool {
        let p = e.as_ptr();
        let kind = rd_i32(p, 0) as i64;
        if kind == k::SDL_EVENT_QUIT || kind == k::SDL_EVENT_WINDOW_CLOSE_REQUESTED {
            self.push(IN_RELEASE_ALL, 0, 0, 0, 0);
            return true;
        }
        if kind == k::SDL_EVENT_WINDOW_FOCUS_LOST {
            self.push(IN_RELEASE_ALL, 0, 0, 0, 0);
        } else if kind == k::SDL_EVENT_WINDOW_RESIZED || kind == k::SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED {
            self.layout();
        } else if kind == k::SDL_EVENT_KEY_DOWN {
            if *p.offset(k::KEY_REPEAT as isize) != 0 { return false; } // the host repeats held keys by itself
            let scancode = rd_i32(p, k::KEY_SCANCODE);
            let mods = (p.offset(k::KEY_MOD as isize) as *const u16).read_unaligned() as i64;
            if mods & k::SDL_KMOD_CTRL != 0 && mods & k::SDL_KMOD_ALT != 0 && mods & k::SDL_KMOD_SHIFT != 0 {
                if scancode as i64 == k::SDL_SCANCODE_Q { self.push(IN_RELEASE_ALL, 0, 0, 0, 0); return true; }
                if scancode as i64 == k::SDL_SCANCODE_X { self.fullscreen = !self.fullscreen; SDL_SetWindowFullscreen(self.win, self.fullscreen); self.swallow = scancode; return false; }
                if scancode as i64 == k::SDL_SCANCODE_G { self.grab = !self.grab; SDL_SetWindowKeyboardGrab(self.win, self.grab); self.swallow = scancode; return false; }
            }
            self.push(IN_KEY, 1, scancode as u16, 0, 0);
        } else if kind == k::SDL_EVENT_KEY_UP {
            let scancode = rd_i32(p, k::KEY_SCANCODE);
            if scancode == self.swallow { self.swallow = -1; return false; }
            self.push(IN_KEY, 0, scancode as u16, 0, 0);
        } else if kind == k::SDL_EVENT_MOUSE_MOTION {
            let (x, y) = self.norm(rd_f32(p, k::MOTION_X), rd_f32(p, k::MOTION_Y));
            self.push(IN_MOVE, 0, 0, x, y);
        } else if kind == k::SDL_EVENT_MOUSE_BUTTON_DOWN || kind == k::SDL_EVENT_MOUSE_BUTTON_UP {
            let button = *p.offset(k::BUTTON_BUTTON as isize);
            if (1..=3).contains(&button) {
                let (x, y) = self.norm(rd_f32(p, k::BUTTON_X), rd_f32(p, k::BUTTON_Y));
                self.push(IN_BUTTON, button, (kind == k::SDL_EVENT_MOUSE_BUTTON_DOWN) as u16, x, y);
            }
        } else if kind == k::SDL_EVENT_MOUSE_WHEEL {
            self.wheel.0 += -rd_f32(p, k::WHEEL_X) * 40.0;
            self.wheel.1 += rd_f32(p, k::WHEEL_Y) * 40.0;
            let (dx, dy) = (self.wheel.0 as i32, self.wheel.1 as i32);
            self.wheel.0 -= dx as f32; self.wheel.1 -= dy as f32;
            if dx != 0 || dy != 0 { self.push(IN_WHEEL, 0, 0, dx, dy); }
        }
        false
    }

    /// Starts asking the compositor when each picture reaches the screen. False when it cannot tell.
    pub fn enable_feedback(&mut self) -> bool {
        unsafe {
            let surface = SDL_GetPointerProperty(SDL_GetWindowProperties(self.win), c"SDL.window.wayland.surface".as_ptr(), null_mut());
            self.feedback = Feedback::connect(self.display, surface);
        }
        self.feedback.is_some()
    }

    /// What the compositor reported since the last call.
    pub fn take_feedback(&mut self) -> FeedbackStats {
        match &self.feedback {
            Some(fb) => unsafe { std::mem::take(&mut *fb.stats) },
            None => FeedbackStats::default(),
        }
    }

    /// The Wayland connection's descriptor, for sleeping on window events and the network at once (-1 = unknown).
    pub fn fd(&self) -> c_int { self.wl_fd }

    /// Takes in every window event that has arrived. Returns true when the user asked to quit.
    pub fn pump(&mut self) -> bool {
        let mut quit = false;
        let mut e = [0u8; 128];
        unsafe {
            SDL_PumpEvents();
            while SDL_PollEvent(e.as_mut_ptr()) {
                if self.handle(&e) { quit = true; }
            }
        }
        quit
    }

    pub fn take_input(&mut self) -> Vec<[u8; EVENT]> { std::mem::take(&mut self.queue) }

    /// Shows a picture. Returns the time it took in microseconds.
    pub fn present(&mut self, pic: Picture) -> u32 {
        unsafe {
            let t0 = sk_mono_us();
            if self.picture != (pic.width, pic.height) { self.picture = (pic.width, pic.height); self.layout(); }
            let mut images: [*mut c_void; 2] = [null_mut(); 2];
            let dpy = eglGetCurrentDisplay();
            let f = pic.frame;
            if pic.format == k::AV_PIX_FMT_DRM_PRIME as i32 {
                let desc = &*(rd_ptr(f, k::FRAME_DATA) as *const DrmDesc);
                let mut plane = 0usize;
                for layer in desc.layers.iter().take(desc.nb_layers.clamp(0, 4) as usize) {
                    for (i, pl) in layer.planes.iter().take(layer.nb_planes.clamp(0, 4) as usize).enumerate() {
                        if plane >= 2 { break; }
                        let object = desc.objects[pl.object_index.clamp(0, 3) as usize];
                        // Separate layers already say R8 / GR88; a combined NV12 layer is split the same way.
                        let fourcc = if layer.nb_planes == 1 { layer.format } else if i == 0 { DRM_FORMAT_R8 } else { DRM_FORMAT_GR88 };
                        let (w, h) = if plane == 0 { (pic.width, pic.height) } else { ((pic.width + 1) / 2, (pic.height + 1) / 2) };
                        let attribs: [isize; 17] = [
                            0x3057, w as isize, 0x3056, h as isize, 0x3271, fourcc as isize,
                            0x3272, object.fd as isize, 0x3273, pl.offset, 0x3274, pl.pitch,
                            0x3443, (object.modifier & 0xffff_ffff) as isize, 0x3444, (object.modifier >> 32) as isize,
                            0x3038,
                        ];
                        let image = eglCreateImage(dpy, null_mut(), EGL_LINUX_DMA_BUF_EXT, null_mut(), attribs.as_ptr());
                        if image.is_null() { continue; }
                        glActiveTexture(GL_TEXTURE0 + plane as u32);
                        glBindTexture(GL_TEXTURE_2D, self.textures[plane]);
                        (self.image_target)(GL_TEXTURE_2D, image);
                        images[plane] = image;
                        plane += 1;
                    }
                }
                glUniform1i(self.mode_uniform, 0);
            } else {
                // A frame in main memory (CPU decode, or a driver that cannot share surfaces).
                let nv12 = pic.format == k::AV_PIX_FMT_NV12 as i32;
                let planes: &[(i32, i32, i32, u32)] = if nv12 {
                    &[(pic.width, pic.height, 0x8229, 0x1903), ((pic.width + 1) / 2, (pic.height + 1) / 2, 0x822B, 0x8227)]
                } else {
                    &[(pic.width, pic.height, 0x8229, 0x1903), ((pic.width + 1) / 2, (pic.height + 1) / 2, 0x8229, 0x1903), ((pic.width + 1) / 2, (pic.height + 1) / 2, 0x8229, 0x1903)]
                };
                glPixelStorei(0x0CF5, 1);
                for (i, (w, h, internal, format)) in planes.iter().enumerate() {
                    let stride = rd_i32(f, k::FRAME_LINESIZE + 4 * i as i64);
                    glPixelStorei(0x0CF2, if nv12 && i == 1 { stride / 2 } else { stride });
                    glActiveTexture(GL_TEXTURE0 + i as u32);
                    glBindTexture(GL_TEXTURE_2D, self.textures[i]);
                    glTexImage2D(GL_TEXTURE_2D, 0, *internal, *w, *h, 0, *format, 0x1401, rd_ptr(f, k::FRAME_DATA + 8 * i as i64) as *const c_void);
                }
                glPixelStorei(0x0CF2, 0);
                glUniform1i(self.mode_uniform, if nv12 { 0 } else { 1 });
            }
            let (mut ww, mut wh, mut pw, mut ph) = (1, 1, 1, 1);
            SDL_GetWindowSize(self.win, &mut ww, &mut wh);
            SDL_GetWindowSizeInPixels(self.win, &mut pw, &mut ph);
            let (sx, sy) = (pw as f32 / ww.max(1) as f32, ph as f32 / wh.max(1) as f32);
            glViewport(0, 0, pw, ph);
            glClear(0x4000);
            // OpenGL counts rows from the bottom.
            glViewport((self.dst.0 * sx) as i32, ph - ((self.dst.1 + self.dst.3) * sy) as i32, (self.dst.2 * sx) as i32, (self.dst.3 * sy) as i32);
            glDrawArrays(0x0005, 0, 4);
            if let Some(fb) = &self.feedback { fb.request(); }
            SDL_GL_SwapWindow(self.win);
            for image in images { if !image.is_null() { eglDestroyImage(dpy, image); } }
            // The surface stays alive until the next picture replaces it on screen.
            self.shown = Some(pic);
            (sk_mono_us() - t0) as u32
        }
    }

    pub fn close(mut self) {
        self.shown = None;
        unsafe { SDL_DestroyWindow(self.win); SDL_Quit(); }
    }
}

// ---- sound ----
// The Mac's sound arrives as 48 kHz stereo, 16-bit, a few milliseconds per datagram, and goes to the
// default output through SDL. How much is still queued when a datagram arrives is the cushion against
// late datagrams, and it is all delay: it starts small, grows when datagrams do come late, shrinks
// again when they stop doing so, and whatever the queue holds beyond it is cut away.

#[repr(C)]
struct AudioSpec { format: u32, channels: c_int, freq: c_int }

extern "C" {
    fn SDL_InitSubSystem(flags: u32) -> bool;
    fn SDL_SetHint(name: *const c_char, value: *const c_char) -> bool;
    fn SDL_OpenAudioDeviceStream(device: u32, spec: *const AudioSpec, callback: *const c_void, userdata: *mut c_void) -> *mut c_void;
    fn SDL_ResumeAudioStreamDevice(stream: *mut c_void) -> bool;
    fn SDL_PutAudioStreamData(stream: *mut c_void, data: *const c_void, len: c_int) -> bool;
    fn SDL_GetAudioStreamQueued(stream: *mut c_void) -> c_int;
    fn SDL_ClearAudioStream(stream: *mut c_void) -> bool;
    fn SDL_DestroyAudioStream(stream: *mut c_void);
}

const AUDIO_MS: i32 = 48 * 4; // bytes per millisecond
const CUSHION_MAX: i32 = 80 * AUDIO_MS;
const CUSHION_STEP: i32 = 5 * AUDIO_MS;

pub struct Audio {
    stream: *mut c_void,
    silence: Vec<u8>,
    /// The smallest cushion (what was asked for) and the one in use now, in bytes.
    floor: i32,
    cushion: i32,
    /// The lowest queue seen on arrival and the bytes that arrived, in the current stretch of two seconds of sound.
    low: i32,
    seen: u32,
    /// Bytes of sound since a datagram last came late, and how many of them it takes before a smaller
    /// cushion is tried again: a minute at first, twice as long after every late datagram (up to 16 minutes),
    /// so that a network that needs the larger cushion is not tested again and again.
    calm: u32,
    patience: u32,
    /// Bytes of arriving sound still to be left out, to shorten a queue that is longer than the cushion.
    skip: i32,
    /// Since the last `take_stats`: datagrams played, sum of the queue length seen on arrival (bytes),
    /// datagrams that came too late, times the queue was shortened.
    stats: (u64, u64, u64, u64),
    /// Measurement aid (SK_AUDIO_DUMP=path): everything that is played is also written to this file.
    dump: Option<std::fs::File>,
}

impl Audio {
    /// Opens the default output. `cushion_ms` is the smallest cushion.
    pub fn open(cushion_ms: i32) -> Result<Audio, String> {
        unsafe {
            // A small device buffer: the default adds about 20 ms.
            SDL_SetHint(c"SDL_AUDIO_DEVICE_SAMPLE_FRAMES".as_ptr(), c"256".as_ptr());
            if !SDL_InitSubSystem(k::SDL_INIT_AUDIO as u32) { return Err(format!("sound: {}", sdl_error())); }
            let spec = AudioSpec { format: k::SDL_AUDIO_S16LE as u32, channels: 2, freq: 48000 };
            let stream = SDL_OpenAudioDeviceStream(k::SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK as u32, &spec, null(), null_mut());
            if stream.is_null() { return Err(format!("sound: {}", sdl_error())); }
            SDL_ResumeAudioStreamDevice(stream);
            let floor = cushion_ms.clamp(0, 80) * AUDIO_MS;
            Ok(Audio { stream, silence: vec![0u8; CUSHION_MAX as usize], floor, cushion: floor, low: i32::MAX, seen: 0, calm: 0, patience: 60_000 * AUDIO_MS as u32, skip: 0, stats: (0, 0, 0, 0),
                dump: std::env::var("SK_AUDIO_DUMP").ok().and_then(|path| std::fs::File::create(path).ok()) })
        }
    }

    /// Queues samples (16-bit little-endian, left and right alternating). `follows` says that they
    /// continue the datagram before without a gap: then an empty queue means they came late, and not
    /// that the Mac was silent in between.
    pub fn push(&mut self, pcm: &[u8], follows: bool) {
        unsafe {
            let mut queued = SDL_GetAudioStreamQueued(self.stream).max(0);
            if queued > self.cushion + 150 * AUDIO_MS {
                // A stall on this side: what piled up is old.
                SDL_ClearAudioStream(self.stream);
                queued = 0;
                self.stats.3 += 1;
            } else if queued == 0 && follows {
                self.stats.2 += 1;
                if self.calm < self.patience { self.patience = (self.patience * 2).min(960_000 * AUDIO_MS as u32); }
                self.calm = 0;
                self.cushion = (self.cushion + CUSHION_STEP).min(CUSHION_MAX);
            }
            if queued == 0 {
                SDL_PutAudioStreamData(self.stream, self.silence.as_ptr() as *const c_void, self.cushion);
                (self.low, self.seen, self.skip) = (i32::MAX, 0, 0);
            } else {
                self.low = self.low.min(queued);
                self.seen += pcm.len() as u32;
                self.calm += pcm.len() as u32;
                if self.seen >= 2000 * AUDIO_MS as u32 {
                    // In two seconds the queue never went below `low`: what is above the cushion is only delay.
                    let excess = self.low - self.cushion;
                    if excess > CUSHION_STEP { self.skip = excess; self.stats.3 += 1; }
                    (self.low, self.seen) = (i32::MAX, 0);
                }
                if self.calm >= self.patience {
                    // Long enough without a late datagram: try a smaller cushion again.
                    self.calm = 0;
                    self.cushion = (self.cushion - CUSHION_STEP).max(self.floor);
                }
            }
            self.stats.0 += 1;
            self.stats.1 += queued as u64;
            // Shortening: the front of what arrives is left out, down to a part of a datagram.
            let cut = (self.skip.max(0) as usize).min(pcm.len()) & !3;
            self.skip -= cut as i32;
            let pcm = &pcm[cut..];
            if pcm.is_empty() { return; }
            SDL_PutAudioStreamData(self.stream, pcm.as_ptr() as *const c_void, pcm.len() as c_int);
            if let Some(file) = self.dump.as_mut() { use std::io::Write; let _ = file.write_all(pcm); }
        }
    }

    /// (datagrams, average queue in ms when one arrived, datagrams that came too late, times the queue
    /// was shortened, the cushion in ms) since the last call.
    pub fn take_stats(&mut self) -> (u64, f64, u64, u64, i32) {
        let (n, queued, late, shortened) = std::mem::take(&mut self.stats);
        (n, if n > 0 { queued as f64 / n as f64 / AUDIO_MS as f64 } else { 0.0 }, late, shortened, self.cushion / AUDIO_MS)
    }

    pub fn close(self) { unsafe { SDL_DestroyAudioStream(self.stream) } }
}

// ---- Opus ----

#[cfg(sk_opus)]
extern "C" {
    fn opus_decoder_create(rate: i32, channels: c_int, error: *mut c_int) -> *mut c_void;
    fn opus_decoder_ctl(decoder: *mut c_void, request: c_int, ...) -> c_int;
    fn opus_decode(decoder: *mut c_void, data: *const u8, len: i32, pcm: *mut i16, frames: c_int, fec: c_int) -> c_int;
    fn opus_decoder_destroy(decoder: *mut c_void);
}

/// An Opus decoder for 48 kHz stereo. What it returns is ready for `Audio::push`.
pub struct SoundDecoder { decoder: *mut c_void, pcm: Vec<i16> }

impl SoundDecoder {
    /// None when this build has no Opus.
    pub fn open() -> Option<SoundDecoder> {
        #[cfg(sk_opus)]
        unsafe {
            let mut error = 0;
            let decoder = opus_decoder_create(48000, 2, &mut error);
            if decoder.is_null() || error != 0 { return None; }
            // Room for the longest packet there is (120 ms).
            Some(SoundDecoder { decoder, pcm: vec![0i16; 5760 * 2] })
        }
        #[cfg(not(sk_opus))]
        None
    }

    fn bytes(&self, frames: c_int) -> Option<&[u8]> {
        if frames <= 0 { return None; }
        Some(unsafe { std::slice::from_raw_parts(self.pcm.as_ptr() as *const u8, frames as usize * 4) })
    }

    /// The samples of one packet; None when the packet is damaged.
    pub fn decode(&mut self, packet: &[u8]) -> Option<&[u8]> {
        #[cfg(sk_opus)]
        let frames = unsafe { opus_decode(self.decoder, packet.as_ptr(), packet.len() as i32, self.pcm.as_mut_ptr(), 5760, 0) };
        #[cfg(not(sk_opus))]
        let frames = { let _ = packet; 0 };
        self.bytes(frames)
    }

    /// What a packet of `frames` frames that never arrived probably held, made up from the sound before it.
    pub fn conceal(&mut self, frames: usize) -> Option<&[u8]> {
        #[cfg(sk_opus)]
        let frames = unsafe { opus_decode(self.decoder, null(), 0, self.pcm.as_mut_ptr(), frames.min(5760) as c_int, 0) };
        #[cfg(not(sk_opus))]
        let frames = { let _ = frames; 0 };
        self.bytes(frames)
    }

    /// Forgets the sound so far: what comes next does not continue it.
    pub fn reset(&mut self) {
        #[cfg(sk_opus)]
        unsafe { opus_decoder_ctl(self.decoder, 4028 /* reset state */); }
    }

    pub fn close(self) {
        #[cfg(sk_opus)]
        unsafe { opus_decoder_destroy(self.decoder) }
    }
}

// ---- when a frame actually reaches the screen (Wayland wp_presentation) ----
// Asked for only with --stats. The compositor reports, for each swap, the moment the picture went
// out to the display, whether that waited for the display's refresh, and whether the window's own
// buffer was scanned out directly.

#[repr(C)]
struct WlMessage { name: *const c_char, signature: *const c_char, types: *const *const WlInterface }
#[repr(C)]
struct WlInterface { name: *const c_char, version: c_int, method_count: c_int, methods: *const WlMessage, event_count: c_int, events: *const WlMessage }

extern "C" {
    static wl_registry_interface: WlInterface;
    static wl_surface_interface: WlInterface;
    static wl_output_interface: WlInterface;
    fn wl_proxy_marshal_flags(proxy: *mut c_void, opcode: u32, interface: *const WlInterface, version: u32, flags: u32, ...) -> *mut c_void;
    fn wl_proxy_add_listener(proxy: *mut c_void, implementation: *const c_void, data: *mut c_void) -> c_int;
    fn wl_proxy_get_version(proxy: *mut c_void) -> u32;
    fn wl_proxy_destroy(proxy: *mut c_void);
    fn wl_display_roundtrip(display: *mut c_void) -> c_int;
}

/// What the compositor reported since the last `take_feedback`.
#[derive(Default)]
pub struct FeedbackStats {
    pub presented: u64,
    /// Swaps that never reached the screen (a newer one replaced them).
    pub discarded: u64,
    /// Time from each swap to the screen, in microseconds.
    pub delays: Vec<u32>,
    /// When each picture reached the screen (monotonic clock, microseconds).
    pub stamps: Vec<u64>,
    /// Presentations that did not wait for the display's refresh (tearing).
    pub unsynced: u64,
    /// Presentations where the window's own buffer was scanned out, without compositing.
    pub zero_copy: u64,
}

struct Feedback { presentation: *mut c_void, surface: *mut c_void, interface: *const WlInterface, listener: *const c_void, stats: *mut FeedbackStats }
struct Pending { swap_us: u64, stats: *mut FeedbackStats }

unsafe extern "C" fn on_global(data: *mut c_void, _registry: *mut c_void, name: u32, interface: *const c_char, _version: u32) {
    if std::ffi::CStr::from_ptr(interface).to_bytes() == b"wp_presentation" { *(data as *mut u32) = name; }
}
unsafe extern "C" fn on_global_remove(_data: *mut c_void, _registry: *mut c_void, _name: u32) {}
unsafe extern "C" fn on_sync_output(_data: *mut c_void, _fb: *mut c_void, _output: *mut c_void) {}
unsafe extern "C" fn on_presented(data: *mut c_void, fb: *mut c_void, sec_hi: u32, sec_lo: u32, nsec: u32, _refresh: u32, _seq_hi: u32, _seq_lo: u32, flags: u32) {
    let p = Box::from_raw(data as *mut Pending);
    let at = (((sec_hi as u64) << 32) | sec_lo as u64) * 1_000_000 + nsec as u64 / 1000;
    let s = &mut *p.stats;
    let delay = at.saturating_sub(p.swap_us);
    s.presented += 1; s.delays.push(delay.min(u32::MAX as u64) as u32); s.stamps.push(at);
    if flags & 1 == 0 { s.unsynced += 1; }
    if flags & 8 != 0 { s.zero_copy += 1; }
    wl_proxy_destroy(fb);
}
unsafe extern "C" fn on_discarded(data: *mut c_void, fb: *mut c_void) {
    let p = Box::from_raw(data as *mut Pending);
    (*p.stats).discarded += 1;
    wl_proxy_destroy(fb);
}

impl Feedback {
    /// None when the compositor has no wp_presentation, or the window is not on Wayland.
    unsafe fn connect(display: *mut c_void, surface: *mut c_void) -> Option<Feedback> {
        if display.is_null() || surface.is_null() { return None; }
        fn leak<T>(v: T) -> *const T { Box::leak(Box::new(v)) }
        let none = leak([null::<WlInterface>(); 7]) as *const *const WlInterface;
        // The two interfaces of the protocol, as wayland-scanner would describe them.
        let feedback = Box::leak(Box::new(WlInterface { name: c"wp_presentation_feedback".as_ptr(), version: 1, method_count: 0, methods: null(), event_count: 3, events: null() }));
        feedback.events = leak([
            WlMessage { name: c"sync_output".as_ptr(), signature: c"o".as_ptr(), types: leak([&raw const wl_output_interface]) as *const *const WlInterface },
            WlMessage { name: c"presented".as_ptr(), signature: c"uuuuuuu".as_ptr(), types: none },
            WlMessage { name: c"discarded".as_ptr(), signature: c"".as_ptr(), types: none },
        ]) as *const WlMessage;
        let feedback = feedback as *const WlInterface;
        let presentation = leak(WlInterface {
            name: c"wp_presentation".as_ptr(), version: 1,
            method_count: 2,
            methods: leak([
                WlMessage { name: c"destroy".as_ptr(), signature: c"".as_ptr(), types: none },
                WlMessage { name: c"feedback".as_ptr(), signature: c"on".as_ptr(), types: leak([&raw const wl_surface_interface, feedback]) as *const *const WlInterface },
            ]) as *const WlMessage,
            event_count: 1,
            events: leak([WlMessage { name: c"clock_id".as_ptr(), signature: c"u".as_ptr(), types: none }]) as *const WlMessage,
        });
        let registry = wl_proxy_marshal_flags(display, 1, &raw const wl_registry_interface, wl_proxy_get_version(display), 0, null_mut::<c_void>());
        if registry.is_null() { return None; }
        let mut name = 0u32;
        wl_proxy_add_listener(registry, leak([on_global as *const c_void, on_global_remove as *const c_void]) as *const c_void, &mut name as *mut u32 as *mut c_void);
        wl_display_roundtrip(display);
        if name == 0 { wl_proxy_destroy(registry); return None; }
        let bound = wl_proxy_marshal_flags(registry, 0, presentation, 1, 0, name, c"wp_presentation".as_ptr(), 1u32, null_mut::<c_void>());
        wl_proxy_destroy(registry);
        if bound.is_null() { return None; }
        Some(Feedback {
            presentation: bound, surface, interface: feedback,
            listener: leak([on_sync_output as *const c_void, on_presented as *const c_void, on_discarded as *const c_void]) as *const c_void,
            stats: Box::leak(Box::new(FeedbackStats::default())),
        })
    }

    /// Call right before the swap whose way to the screen should be reported.
    unsafe fn request(&self) {
        let fb = wl_proxy_marshal_flags(self.presentation, 1, self.interface, 1, 0, self.surface, null_mut::<c_void>());
        if fb.is_null() { return; }
        let pending = Box::into_raw(Box::new(Pending { swap_us: sk_mono_us(), stats: self.stats }));
        wl_proxy_add_listener(fb, self.listener, pending as *mut c_void);
    }
}
