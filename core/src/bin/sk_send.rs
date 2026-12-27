//! sk-send: waits for a viewer, then captures the Mac screen for it and applies its keyboard and mouse input.
//! Round 1 of the sender rewrite. One thread sleeps on the socket (for ever while no viewer is connected)
//! and handles hello / keyframe requests / bye / ping / input. Video never passes through it: each frame
//! is split, encrypted and sent on the encoder's own thread, straight from the encoder's callback.
//! Round 3, back from the Blood sender (send-blood/): the viewer's address is one atomic word instead
//! of a lock, the parts of a datagram that do not change within a frame are written once per frame,
//! statistics are differences of counters that only grow, and a subtraction that Blood's checked
//! arithmetic caught going negative (a start time taken after "now") is gone.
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
    struct Sent { frames: AtomicU64, bytes: AtomicU64, send_us: AtomicU64 }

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

    pub fn run() {
        let key = load_key(&arg("--key", &default_key_path())).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
        let (w, h) = parse_size(&arg("--size", "1280x832"));
        let default = Params { width: w as u16, height: h as u16, fps: arg("--fps", "60").parse().expect("fps"), kbps: arg("--kbps", "10000").parse().expect("kbps") };
        let sock = UdpSocket::bind(arg("--bind", "0.0.0.0:47810")).expect("bind");
        sock.set_nonblocking(true).unwrap();
        let marked = mark_interactive(sock.as_raw_fd());
        if !glue::input_allowed() {
            eprintln!("warning: no Accessibility permission, keyboard and mouse input will be ignored by macOS");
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
        eprintln!("sk-send ready{}", if marked { " (traffic marked as interactive video)" } else { "" });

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
                            }
                        } else { default };
                        if fresh || current != Some(from) {
                            eprintln!("viewer {from} connected: {}x{} {} fps {} kbps", asked.width, asked.height, asked.fps, asked.kbps);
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
                        eprintln!("viewer left");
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
                eprintln!("{}", if lost { "viewer timed out" } else { "capture ended" });
                current = None;
                peer.store(0, Ordering::Relaxed);
                want = None;
                input.release_all();
            }

            // Capture runs exactly while a viewer wants it.
            if capture.as_ref().map(|(_, p)| *p) != want {
                if let Some((c, _)) = capture.take() { c.stop(); eprintln!("capture stopped"); }
                if let Some(p) = want {
                    let sink = sender(sock.try_clone().expect("socket"), key, peer.clone(), sent.clone());
                    match Capture::start(p.width as i32, p.height as i32, p.fps as i32, p.kbps as i32, sink) {
                        Ok(c) => { capture = Some((c, p)); st_at = now; seen = [0, 0, 0, sent.frames.load(Ordering::Relaxed), sent.bytes.load(Ordering::Relaxed), sent.send_us.load(Ordering::Relaxed)]; }
                        Err(e) => { eprintln!("{e}"); want = None; current = None; peer.store(0, Ordering::Relaxed); }
                    }
                }
            }
            if let Some((c, _)) = &capture {
                if now - st_at > 5_000_000 {
                    let (n, deliver, encode) = c.totals();
                    let total = [n, deliver, encode, sent.frames.load(Ordering::Relaxed), sent.bytes.load(Ordering::Relaxed), sent.send_us.load(Ordering::Relaxed)];
                    let d: Vec<f64> = total.iter().zip(seen).map(|(t, s)| (t - s) as f64).collect();
                    let secs = (now - st_at) as f64 / 1e6;
                    if d[0] > 0.0 && d[3] > 0.0 {
                        eprintln!("send: {:.1} fps, {:.0} kbps, display->captured {:.2} ms, captured->encoded {:.2} ms, encoded->sent {:.2} ms",
                            d[3] / secs, d[4] * 8.0 / 1000.0 / secs, d[1] / 1000.0 / d[0], d[2] / 1000.0 / d[0], d[5] / 1000.0 / d[3]);
                    }
                    seen = total;
                    st_at = now;
                }
            }
        }
    }
}
