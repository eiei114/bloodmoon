//! sk-send: waits for a viewer, then captures the Mac screen for it and applies its keyboard and mouse input.
//! Round 1 of the sender rewrite. One thread sleeps on the socket (for ever while no viewer is connected)
//! and handles hello / keyframe requests / bye / ping / input. Video never passes through it: each frame
//! is split, encrypted and sent on the encoder's own thread, straight from the encoder's callback.
//! Round 3, back from the Blood sender (send-blood/): the viewer's address is one atomic word instead
//! of a lock, the parts of a datagram that do not change within a frame are written once per frame,
//! statistics are differences of counters that only grow, and a subtraction that Blood's checked
//! arithmetic caught going negative (a start time taken after "now") is gone.
//! Sound takes the same road as video: compressed, encrypted and sent on the thread that delivers it.
//! `--service` is the mode for the login service (tools/install-mac-service.sh), `--ask` shows the
//! permission dialogs, `--tap-test` reports what the sound tap delivers.
#[cfg(not(target_os = "macos"))]
fn main() { eprintln!("sk-send runs on macOS"); }

#[cfg(target_os = "macos")]
fn main() { mac::run() }

#[cfg(target_os = "macos")]
mod mac {
    use sakusaku::glue_mac::{self as glue, Capture, Encoded, Input};
    use sakusaku::*;
    use std::net::{SocketAddr, UdpSocket};
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    #[derive(Default)]
    struct Sent { frames: AtomicU64, bytes: AtomicU64, send_us: AtomicU64, sound: AtomicU64, sound_bytes: AtomicU64, sound_us: AtomicU64, sound_blocks: AtomicU64 }

    /// The viewer's address as one word (0 = none), so the encoder thread reads it without a lock.
    fn pack(addr: Option<SocketAddr>) -> u64 {
        match addr {
            Some(SocketAddr::V4(a)) => (1 << 48) | ((u32::from(*a.ip()) as u64) << 16) | a.port() as u64,
            _ => 0,
        }
    }
    fn unpack(word: u64) -> Option<SocketAddr> {
        if word == 0 { return None; }
        Some(SocketAddr::from((std::net::Ipv4Addr::from((word >> 16) as u32), word as u16)))
    }

    /// What runs on the encoder's thread for every frame: split, encrypt, send.
    fn sender(sock: UdpSocket, key: [u8; 32], peer: Arc<AtomicU64>, sent: Arc<Sent>) -> Box<dyn FnMut(&Encoded) + Send> {
        let mut sealer = Sealer::new(key, DIR_TO_VIEWER);
        let mut plain = [0u8; VIDEO_HDR + CHUNK];
        let mut dgram = [0u8; MAX_DGRAM];
        let mut frame_id = 0u32;
        Box::new(move |f: &Encoded| {
            let Some(to) = unpack(peer.load(Ordering::Relaxed)) else { return };
            let t0 = mono_us();
            frame_id = frame_id.wrapping_add(1);
            let cnt = f.data.len().div_ceil(CHUNK);
            // What stays the same for every datagram of this frame.
            plain[0..4].copy_from_slice(&frame_id.to_le_bytes());
            plain[6..8].copy_from_slice(&(cnt as u16).to_le_bytes());
            plain[8..12].copy_from_slice(&[f.keyframe as u8, 0, 0, 0]);
            plain[12..20].copy_from_slice(&f.capture_us.to_le_bytes());
            plain[20..28].copy_from_slice(&now_us().to_le_bytes());
            for (i, part) in f.data.chunks(CHUNK).enumerate() {
                plain[4..6].copy_from_slice(&(i as u16).to_le_bytes());
                plain[VIDEO_HDR..VIDEO_HDR + part.len()].copy_from_slice(part);
                let len = sealer.seal(T_VIDEO, &plain[..VIDEO_HDR + part.len()], &mut dgram);
                let _ = sock.send_to(&dgram[..len], to);
            }
            sent.frames.fetch_add(1, Ordering::Relaxed);
            sent.bytes.fetch_add(f.data.len() as u64, Ordering::Relaxed);
            sent.send_us.fetch_add(mono_us() - t0, Ordering::Relaxed);
        })
    }

    /// What runs for every block of sound, on the thread that delivers it: compress or split, encrypt, send.
    fn audio_sender(sock: UdpSocket, key: [u8; 32], peer: Arc<AtomicU64>, sent: Arc<Sent>, opus: bool) -> glue::AudioSink {
        fn seal(sealer: &mut Sealer, seq: &mut u32, plain: &mut [u8], frames: usize, codec: u8, capture_us: u64, len: usize, dgram: &mut [u8]) -> usize {
            *seq = seq.wrapping_add(1);
            plain[0..4].copy_from_slice(&seq.to_le_bytes());
            plain[4..6].copy_from_slice(&(frames as u16).to_le_bytes());
            plain[6] = 2;
            plain[7] = codec;
            plain[8..16].copy_from_slice(&capture_us.to_le_bytes());
            sealer.seal(T_AUDIO, &plain[..AUDIO_HDR + len], dgram)
        }
        let mut sealer = Sealer::new(key, DIR_TO_VIEWER);
        let mut plain = [0u8; AUDIO_HDR + AUDIO_FRAMES * 4];
        let mut dgram = [0u8; MAX_DGRAM];
        let mut seq = 0u32;
        let mut encoder = if opus { glue::SoundEncoder::new(128) } else { None };
        // For Opus: the samples that wait for a whole frame, when the first of them was played, and
        // when the block after the newest one is due.
        let mut waiting: Vec<i16> = Vec::with_capacity(8192);
        let (mut waiting_us, mut next_us) = (0u64, 0u64);
        Box::new(move |pcm: &[i16], capture_us: u64| {
            let Some(to) = unpack(peer.load(Ordering::Relaxed)) else { return };
            let t0 = mono_us();
            let (mut count, mut bytes) = (0u64, 0u64);
            if let Some(encoder) = encoder.as_mut() {
                // Not what was due next (a pause, a stall): what waits belongs to another moment. Start afresh.
                if capture_us.abs_diff(next_us) > 5_000 { waiting.clear(); encoder.reset(); }
                if waiting.is_empty() { waiting_us = capture_us; }
                waiting.extend_from_slice(pcm);
                next_us = capture_us + (pcm.len() / 2) as u64 * 1_000_000 / 48_000;
                while waiting.len() >= OPUS_FRAMES * 2 {
                    let n = encoder.encode(&waiting[..OPUS_FRAMES * 2], &mut plain[AUDIO_HDR..]);
                    if n > 0 {
                        let len = seal(&mut sealer, &mut seq, &mut plain, OPUS_FRAMES, AUDIO_OPUS, waiting_us, n, &mut dgram);
                        let _ = sock.send_to(&dgram[..len], to);
                        count += 1; bytes += len as u64;
                    }
                    waiting.drain(..OPUS_FRAMES * 2);
                    waiting_us += OPUS_FRAMES as u64 * 1_000_000 / 48_000;
                }
            } else {
                for (i, part) in pcm.chunks(AUDIO_FRAMES * 2).enumerate() {
                    for (j, sample) in part.iter().enumerate() { plain[AUDIO_HDR + j * 2..AUDIO_HDR + j * 2 + 2].copy_from_slice(&sample.to_le_bytes()); }
                    let len = seal(&mut sealer, &mut seq, &mut plain, part.len() / 2, AUDIO_PCM, capture_us + (i * AUDIO_FRAMES) as u64 * 1_000_000 / 48_000, part.len() * 2, &mut dgram);
                    let _ = sock.send_to(&dgram[..len], to);
                    count += 1; bytes += len as u64;
                }
            }
            sent.sound.fetch_add(count, Ordering::Relaxed);
            sent.sound_bytes.fetch_add(bytes, Ordering::Relaxed);
            sent.sound_us.fetch_add(mono_us() - t0, Ordering::Relaxed);
            sent.sound_blocks.fetch_add(1, Ordering::Relaxed);
        })
    }

    /// "12-28 03:45:01", local time, for the log.
    fn stamp() -> String {
        extern "C" { fn time(t: *mut i64) -> i64; fn localtime_r(t: *const i64, out: *mut [i32; 14]) -> *mut [i32; 14]; }
        let mut tm = [0i32; 14]; // struct tm: sec, min, hour, mday, mon, ...
        unsafe { let now = time(std::ptr::null_mut()); localtime_r(&now, &mut tm); }
        format!("{:02}-{:02} {:02}:{:02}:{:02}", tm[4] + 1, tm[3], tm[2], tm[1], tm[0])
    }
    macro_rules! log { ($($arg:tt)*) => { eprintln!("{} {}", stamp(), format!($($arg)*)) } }

    pub fn run() {
        let yes = |ok: bool| if ok { "allowed" } else { "not allowed" };
        if flag("--tap-test") {
            // Measurement aid: what the Core Audio tap delivers, 480 frames at a time unless told otherwise.
            eprintln!("{}", glue::tap_test(4, arg("--tap-test", "480").parse().unwrap_or(480), flag("--mute")));
            return;
        }
        if flag("--ask") {
            // Makes macOS show its permission dialogs and list this program in System Settings.
            glue::request_access();
            // The dialogs belong to this process: stay a moment so they are not withdrawn with it.
            std::thread::sleep(std::time::Duration::from_secs(3));
            log!("permissions: screen recording {}, accessibility {}", yes(glue::screen_allowed()), yes(glue::input_allowed()));
            return;
        }
        // As a login service (--service) this program only starts working once macOS allows both screen
        // recording and input. Until then it leaves again; launchd starts it anew every few seconds,
        // because a running program does not see a screen recording permission granted after it started.
        let service = flag("--service");
        let waiting = format!("{}/Library/Application Support/sakusaku/waiting", std::env::var("HOME").unwrap_or_default());
        if service && !(glue::screen_allowed() && glue::input_allowed()) {
            // Said once an hour, not at every start.
            let said = std::fs::metadata(&waiting).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 3600);
            if !said {
                log!("waiting for permission in System Settings > Privacy & Security: screen recording {}, accessibility {}", yes(glue::screen_allowed()), yes(glue::input_allowed()));
                if let Some(dir) = std::path::Path::new(&waiting).parent() { let _ = std::fs::create_dir_all(dir); }
                let _ = std::fs::write(&waiting, "");
            }
            std::thread::sleep(std::time::Duration::from_secs(10));
            std::process::exit(75);
        }
        if service { let _ = std::fs::remove_file(&waiting); }
        let key = load_key(&arg("--key", &default_key_path())).unwrap_or_else(|e| { log!("{e}"); std::process::exit(2) });
        let (w, h) = parse_size(&arg("--size", "1280x832"));
        let default = Params { width: w as u16, height: h as u16, fps: arg("--fps", "60").parse().expect("fps"), kbps: arg("--kbps", "10000").parse().expect("kbps"), audio: false, opus: false, mute: false };
        let show_stats = flag("--stats");
        let bind = arg("--bind", "0.0.0.0:47810");
        let sock = match UdpSocket::bind(&bind) {
            Ok(sock) => sock,
            Err(e) if service && e.kind() == std::io::ErrorKind::AddrInUse => {
                // A sender started by hand holds the port: the service takes over from it.
                log!("{bind} is in use: stopping a sender that was started by hand");
                let _ = std::process::Command::new("/usr/bin/pkill").args(["-x", "sk-send"]).status();
                let mut tries = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    match UdpSocket::bind(&bind) {
                        Ok(sock) => break sock,
                        Err(_) if tries < 20 => tries += 1,
                        Err(e) => { log!("{bind}: {e}"); std::process::exit(1) }
                    }
                }
            }
            Err(e) => { log!("{bind}: {e}"); std::process::exit(1) }
        };
        sock.set_nonblocking(true).unwrap();
        let marked = mark_interactive(sock.as_raw_fd());
        if !glue::input_allowed() {
            log!("warning: no Accessibility permission, keyboard and mouse input will be ignored by macOS");
        }
        let peer = Arc::new(AtomicU64::new(0));
        let mut current: Option<SocketAddr> = None;
        let mut seen = [0u64; 6]; // the counters at the last statistics line
        let sent = Arc::new(Sent::default());
        let mut pong = Sealer::new(key, DIR_TO_VIEWER);
        let mut input = Input::default();
        let mut capture: Option<(Capture, Params)> = None;
        let mut want: Option<Params> = None;
        let (mut session, mut counter, mut last_hello, mut last_input_seq, mut st_at) = (0u32, 0u64, 0u64, 0u32, mono_us());
        let mut inbuf = [0u8; 512];
        let mut ctl = [0u8; 512];
        let mut out = [0u8; 256];
        log!("sk-send ready{}", if marked { " (traffic marked as interactive video)" } else { "" });

        loop {
            // With no viewer there is nothing to time out: sleep until a datagram arrives.
            wait_readable(sock.as_raw_fd(), if current.is_some() { 500 } else { -1 });
            while let Ok((n, from)) = sock.recv_from(&mut inbuf) {
                let Some(o) = open(&key, DIR_TO_SENDER, &inbuf[..n], &mut ctl) else { continue };
                match o.kind {
                    T_PING => {
                        if o.len != 24 || &ctl[..8] != PING_MAGIC { continue; }
                        let (dw, dh) = glue::display_size();
                        let name = glue::hostname();
                        let len = name.len().min(64);
                        let mut p = [0u8; 86];
                        p[..8].copy_from_slice(PONG_MAGIC);
                        p[8..16].copy_from_slice(&ctl[16..24]);
                        p[16..18].copy_from_slice(&dw.to_le_bytes());
                        p[18..20].copy_from_slice(&dh.to_le_bytes());
                        p[20] = current.is_some() as u8;
                        p[21] = len as u8;
                        p[22..22 + len].copy_from_slice(&name.as_bytes()[..len]);
                        let n = pong.seal(T_PONG, &p[..22 + len], &mut out);
                        let _ = sock.send_to(&out[..n], from);
                    }
                    T_HELLO => {
                        if o.len < 16 || &ctl[..8] != HELLO_MAGIC { continue; }
                        let fresh = o.session != session || current.is_none();
                        if !fresh && o.counter <= counter { continue; }
                        let theirs = u64::from_le_bytes(ctl[8..16].try_into().unwrap());
                        if now_us().abs_diff(theirs) > 5_000_000 { continue; }
                        let asked = if o.len >= 26 {
                            Params {
                                width: u16::from_le_bytes(ctl[16..18].try_into().unwrap()),
                                height: u16::from_le_bytes(ctl[18..20].try_into().unwrap()),
                                fps: u16::from_le_bytes(ctl[20..22].try_into().unwrap()),
                                kbps: u32::from_le_bytes(ctl[22..26].try_into().unwrap()),
                                // One more byte of flags: 1 = send the sound too, 2 = Opus is understood,
                                // 4 = keep this Mac itself silent meanwhile.
                                audio: o.len >= 27 && ctl[26] & 1 != 0,
                                opus: o.len >= 27 && ctl[26] & 2 != 0,
                                mute: o.len >= 27 && ctl[26] & 5 == 5,
                            }
                        } else { default };
                        if fresh || current != Some(from) {
                            log!("viewer {from} connected: {}x{} {} fps {} kbps{}", asked.width, asked.height, asked.fps, asked.kbps, if asked.audio { ", with sound" } else { "" });
                            last_input_seq = 0;
                            if let Some((c, _)) = &capture { c.request_keyframe(); }
                        }
                        current = Some(from);
                        peer.store(pack(current), Ordering::Relaxed);
                        session = o.session; counter = o.counter; last_hello = mono_us();
                        want = Some(asked);
                    }
                    T_IDR if o.session == session && o.counter > counter => {
                        counter = o.counter;
                        if let Some((c, _)) = &capture { c.request_keyframe(); }
                    }
                    T_BYE if o.session == session && o.counter > counter && current.is_some() => {
                        counter = o.counter;
                        log!("viewer left");
                        current = None;
                        peer.store(0, Ordering::Relaxed);
                        want = None;
                        input.release_all();
                    }
                    T_INPUT if o.session == session && current.is_some() => {
                        // Datagrams repeat recent events; apply only the ones not seen yet.
                        if o.len < 8 { continue; }
                        let base = u32::from_le_bytes(ctl[0..4].try_into().unwrap());
                        let count = ctl[4] as usize;
                        if o.len < 8 + count * EVENT { continue; }
                        for i in 0..count {
                            let seq = base.wrapping_add(i as u32);
                            if seq <= last_input_seq { continue; }
                            last_input_seq = seq;
                            input.apply(&ctl[8 + i * EVENT..8 + (i + 1) * EVENT]);
                        }
                    }
                    _ => {}
                }
            }
            let now = mono_us();
            let lost = current.is_some() && now - last_hello > 3_000_000;
            let ended = capture.as_ref().is_some_and(|(c, _)| c.ended());
            if lost || ended {
                log!("{}", if lost { "viewer timed out" } else { "capture ended" });
                current = None;
                peer.store(0, Ordering::Relaxed);
                want = None;
                input.release_all();
            }

            // Capture runs exactly while a viewer wants it.
            if capture.as_ref().map(|(_, p)| *p) != want {
                if let Some((c, _)) = capture.take() { c.stop(); log!("capture stopped"); }
                if let Some(p) = want {
                    let sink = sender(sock.try_clone().expect("socket"), key, peer.clone(), sent.clone());
                    let audio = p.audio.then(|| audio_sender(sock.try_clone().expect("socket"), key, peer.clone(), sent.clone(), p.opus));
                    match Capture::start(p.width as i32, p.height as i32, p.fps as i32, p.kbps as i32, sink, audio, p.mute) {
                        Ok(c) => {
                            if p.audio {
                                log!("sound from the {}, {}{}", c.sound_source(), if p.opus && glue::OPUS { "as Opus" } else { "uncompressed" },
                                    if c.speakers_muted() { ", this Mac itself muted meanwhile" } else if p.mute { ", this Mac itself could not be muted (that needs the tap)" } else { "" });
                            }
                            capture = Some((c, p)); st_at = now; seen = [0, 0, 0, sent.frames.load(Ordering::Relaxed), sent.bytes.load(Ordering::Relaxed), sent.send_us.load(Ordering::Relaxed)];
                        }
                        Err(e) => { log!("{e}"); want = None; current = None; peer.store(0, Ordering::Relaxed); }
                    }
                }
            }
            if let Some((c, _)) = &capture {
                if show_stats && now - st_at > 5_000_000 {
                    let (n, deliver, encode) = c.totals();
                    let total = [n, deliver, encode, sent.frames.load(Ordering::Relaxed), sent.bytes.load(Ordering::Relaxed), sent.send_us.load(Ordering::Relaxed)];
                    let d: Vec<f64> = total.iter().zip(seen).map(|(t, s)| (t - s) as f64).collect();
                    let secs = (now - st_at) as f64 / 1e6;
                    if d[0] > 0.0 && d[3] > 0.0 {
                        eprintln!("send: {:.1} fps, {:.0} kbps, display->captured {:.2} ms, captured->encoded {:.2} ms, encoded->sent {:.2} ms",
                            d[3] / secs, d[4] * 8.0 / 1000.0 / secs, d[1] / 1000.0 / d[0], d[2] / 1000.0 / d[0], d[5] / 1000.0 / d[3]);
                    }
                    let (blocks, frames, peak, skipped) = c.take_audio_stats();
                    if blocks + skipped > 0 {
                        let (count, bytes, us, calls) = (sent.sound.swap(0, Ordering::Relaxed), sent.sound_bytes.swap(0, Ordering::Relaxed), sent.sound_us.swap(0, Ordering::Relaxed), sent.sound_blocks.swap(0, Ordering::Relaxed));
                        eprintln!("sound: {:.1} blocks/s of {} frames from the {}, loudest sample {peak} of 32767, {skipped} blocks in an unknown format; sent {:.0} datagrams/s, {:.0} kbps, {:.0} us of work per block",
                            blocks as f64 / secs, if blocks > 0 { frames / blocks } else { 0 }, c.sound_source(), count as f64 / secs, bytes as f64 * 8.0 / 1000.0 / secs, us as f64 / calls.max(1) as f64);
                    }
                    seen = total;
                    st_at = now;
                }
            }
        }
    }
}
