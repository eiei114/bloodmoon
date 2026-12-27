//! Shared pieces of the sender and the viewer: shim bindings, datagram framing, key loading.
//! The wire format is in PROTOCOL.md.
#[allow(unused_imports)]
use std::os::raw::{c_char, c_int};

pub const T_VIDEO: u8 = 1;
pub const T_HELLO: u8 = 2;
pub const T_IDR: u8 = 3;
pub const T_BYE: u8 = 4;
pub const T_PING: u8 = 5;
pub const T_PONG: u8 = 6;
pub const T_INPUT: u8 = 7;
pub const T_AUDIO: u8 = 8;
pub const DIR_TO_VIEWER: u8 = 0;
pub const DIR_TO_SENDER: u8 = 1;
pub const HDR: usize = 16;
pub const TAG: usize = 16;
pub const VIDEO_HDR: usize = 28;
pub const CHUNK: usize = 1100;
pub const MAX_DGRAM: usize = HDR + VIDEO_HDR + CHUNK + TAG;
pub const HELLO_MAGIC: &[u8; 8] = b"SAKUSAKU";
pub const PING_MAGIC: &[u8; 8] = b"SKPING__";
pub const PONG_MAGIC: &[u8; 8] = b"SKPONG__";
pub const EVENT: usize = 12;
/// Sound travels as 48 kHz stereo, 16-bit, in datagrams of at most this many frames (5.3 ms).
pub const AUDIO_FRAMES: usize = 256;
pub const AUDIO_HDR: usize = 16;
/// How the samples of a sound datagram are packed: as they are, or as one Opus packet of OPUS_FRAMES frames (10 ms).
pub const AUDIO_PCM: u8 = 0;
pub const AUDIO_OPUS: u8 = 1;
pub const OPUS_FRAMES: usize = 480;
/// How many recent input events ride along in every input datagram, so one lost datagram loses nothing.
pub const INPUT_WINDOW: usize = 16;

extern "C" {
    fn sk_seal(key: *const u8, hdr: *const u8, plain: *const u8, n: usize, out: *mut u8);
    fn sk_open(key: *const u8, hdr: *const u8, input: *const u8, n: usize, out: *mut u8) -> c_int;
    pub fn sk_now_us() -> u64;
    pub fn sk_mono_us() -> u64;
    fn sk_random(buf: *mut u8, n: usize) -> c_int;
}

/// The macOS sender glue (capture, encode, input injection), in Rust.
#[cfg(all(target_os = "macos", feature = "platform"))]
pub mod glue_mac;

/// The Linux viewer glue (window, input, decode, drawing), in Rust.
#[cfg(all(target_os = "linux", feature = "platform"))]
pub mod glue_linux;

pub fn now_us() -> u64 { unsafe { sk_now_us() } }
pub fn mono_us() -> u64 { unsafe { sk_mono_us() } }

pub fn random_u32() -> u32 {
    let mut b = [0u8; 4];
    assert!(unsafe { sk_random(b.as_mut_ptr(), 4) } == 0, "no random source");
    u32::from_le_bytes(b)
}

/// One direction of a session: builds headers with a counter that never repeats.
pub struct Sealer { key: [u8; 32], dir: u8, session: u32, counter: u64 }

impl Sealer {
    pub fn new(key: [u8; 32], dir: u8) -> Self { Sealer { key, dir, session: random_u32(), counter: 0 } }

    /// Writes header | ciphertext | tag into out and returns the datagram length.
    pub fn seal(&mut self, kind: u8, plain: &[u8], out: &mut [u8]) -> usize {
        self.counter += 1;
        let n = plain.len();
        assert!(out.len() >= HDR + n + TAG);
        out[0] = kind; out[1] = self.dir; out[2] = 0; out[3] = 0;
        out[4..8].copy_from_slice(&self.session.to_le_bytes());
        out[8..16].copy_from_slice(&self.counter.to_le_bytes());
        // The header is the nonce and the associated data, and it is read where it already is: the
        // first 16 bytes of the datagram (back from the Blood sender, which has no rule against it).
        let p = out.as_mut_ptr();
        unsafe { sk_seal(self.key.as_ptr(), p, plain.as_ptr(), n, p.add(HDR)) };
        HDR + n + TAG
    }
}

pub struct Opened { pub kind: u8, pub session: u32, pub counter: u64, pub len: usize }

/// Checks and decrypts a datagram coming from the other direction. None = not ours or forged.
pub fn open(key: &[u8; 32], expect_dir: u8, dgram: &[u8], out: &mut [u8]) -> Option<Opened> {
    if dgram.len() < HDR + TAG || dgram[1] != expect_dir { return None; }
    let n = dgram.len() - HDR;
    if out.len() < n - TAG { return None; }
    let ok = unsafe { sk_open(key.as_ptr(), dgram.as_ptr(), dgram.as_ptr().add(HDR), n, out.as_mut_ptr()) };
    if ok != 0 { return None; }
    Some(Opened {
        kind: dgram[0],
        session: u32::from_le_bytes(dgram[4..8].try_into().unwrap()),
        counter: u64::from_le_bytes(dgram[8..16].try_into().unwrap()),
        len: n - TAG,
    })
}

/// Reads a key file holding 64 hex characters.
pub fn load_key(path: &str) -> Result<[u8; 32], String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let hex = text.trim();
    if hex.len() != 64 { return Err(format!("{path}: expected 64 hex characters")); }
    let mut key = [0u8; 32];
    for i in 0..32 {
        key[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| format!("{path}: not hex"))?;
    }
    Ok(key)
}

pub fn default_key_path() -> String { format!("{}/.config/sakusaku/key", std::env::var("HOME").unwrap_or_default()) }

/// Minimal `--name value` argument lookup.
pub fn arg(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| default.to_string())
}

pub fn flag(name: &str) -> bool { std::env::args().any(|a| a == name) }

pub fn parse_size(s: &str) -> (i32, i32) {
    let (w, h) = s.split_once('x').expect("size must look like 1280x832");
    (w.parse().expect("width"), h.parse().expect("height"))
}

/// What the viewer asks the sender to stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Params { pub width: u16, pub height: u16, pub fps: u16, pub kbps: u32, pub audio: bool, pub opus: bool, pub mute: bool }

#[repr(C)]
struct PollFd { fd: c_int, events: i16, revents: i16 }
extern "C" { fn poll(fds: *mut PollFd, nfds: std::os::raw::c_ulong, timeout_ms: c_int) -> c_int; }

extern "C" { fn setsockopt(fd: c_int, level: c_int, name: c_int, value: *const c_void, len: u32) -> c_int; }
use std::os::raw::c_void;

/// Marks the socket's traffic as interactive video, so Wi-Fi sends it ahead of bulk traffic (WMM).
/// Off unless SK_QOS=1: on a quiet LAN it changed nothing (63.1 ms with, 63.1 ms without, three runs
/// each), so it stays opt-in for crowded networks. Returns whether the mark was set.
pub fn mark_interactive(fd: c_int) -> bool {
    if !std::env::var("SK_QOS").is_ok_and(|v| v == "1") { return false; }
    // macOS: SO_NET_SERVICE_TYPE = interactive video. Linux: IP_TOS = CS4, which Wi-Fi maps to the video class.
    #[cfg(target_os = "macos")]
    let (level, name, value): (c_int, c_int, c_int) = (0xffff, 0x1116, 3);
    #[cfg(not(target_os = "macos"))]
    let (level, name, value): (c_int, c_int, c_int) = (0, 1, 0x80);
    unsafe { setsockopt(fd, level, name, &value as *const c_int as *const c_void, 4) == 0 }
}

/// Sleeps until the socket has a datagram or the timeout passes.
pub fn wait_readable(fd: c_int, timeout_ms: i32) {
    let mut p = PollFd { fd, events: 1, revents: 0 }; // POLLIN
    unsafe { poll(&mut p, 1, timeout_ms) };
}

/// Sleeps until either descriptor is readable or the timeout passes. A negative descriptor is ignored.
pub fn wait_readable2(a: c_int, b: c_int, timeout_ms: i32) {
    let mut p = [PollFd { fd: a, events: 1, revents: 0 }, PollFd { fd: b, events: 1, revents: 0 }];
    unsafe { poll(p.as_mut_ptr(), 2, timeout_ms) };
}
