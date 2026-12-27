//! sk-send: waits for a viewer, then captures the Mac screen for it and applies its keyboard and mouse input.
//! Idle (no viewer) it captures nothing.
#[cfg(not(target_os = "macos"))]
fn main() { eprintln!("sk-send runs on macOS"); }

#[cfg(target_os = "macos")]
fn main() { mac::run() }

#[cfg(target_os = "macos")]
mod mac {
    use sakusaku::*;
    use std::net::{SocketAddr, UdpSocket};
    use std::os::fd::AsRawFd;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Shared {
        peer: Option<SocketAddr>,
        session: u32,
        counter: u64,
        last_hello: u64,
        last_input_seq: u32,
        want: Option<Params>,
    }

    fn drop_viewer(s: &mut Shared, why: &str) {
        if s.peer.take().is_some() {
            eprintln!("viewer {why}");
            unsafe { sk_input_release_all() };
        }
        s.want = None;
    }

    /// Control thread: hello / keyframe request / bye / ping / input. Input is applied here, at once.
    fn control(sock: UdpSocket, key: [u8; 32], shared: Arc<Mutex<Shared>>, default: Params) {
        let mut pong = Sealer::new(key, DIR_TO_VIEWER);
        let mut inbuf = [0u8; 512];
        let mut ctl = [0u8; 512];
        let mut out = [0u8; 256];
        loop {
            wait_readable(sock.as_raw_fd(), 250);
            while let Ok((n, from)) = sock.recv_from(&mut inbuf) {
                let Some(o) = open(&key, DIR_TO_SENDER, &inbuf[..n], &mut ctl) else { continue };
                let mut s = shared.lock().unwrap();
                match o.kind {
                    T_PING => {
                        if o.len != 24 || &ctl[..8] != PING_MAGIC { continue; }
                        let busy = s.peer.is_some() as u8;
                        drop(s);
                        let (mut w, mut h) = (0i32, 0i32);
                        unsafe { sk_display_size(&mut w, &mut h) };
                        let mut p = [0u8; 86];
                        p[..8].copy_from_slice(PONG_MAGIC);
                        p[8..16].copy_from_slice(&ctl[16..24]);
                        p[16..18].copy_from_slice(&(w as u16).to_le_bytes());
                        p[18..20].copy_from_slice(&(h as u16).to_le_bytes());
                        p[20] = busy;
                        let len = unsafe { sk_hostname(p[22..].as_mut_ptr(), 64) } as usize;
                        p[21] = len as u8;
                        let n = pong.seal(T_PONG, &p[..22 + len], &mut out);
                        let _ = sock.send_to(&out[..n], from);
                    }
                    T_HELLO => {
                        if o.len < 16 || &ctl[..8] != HELLO_MAGIC { continue; }
                        let fresh = o.session != s.session || s.peer.is_none();
                        if !fresh && o.counter <= s.counter { continue; }
                        let theirs = u64::from_le_bytes(ctl[8..16].try_into().unwrap());
                        if now_us().abs_diff(theirs) > 5_000_000 { continue; }
                        let want = if o.len >= 26 {
                            Params {
                                width: u16::from_le_bytes(ctl[16..18].try_into().unwrap()),
                                height: u16::from_le_bytes(ctl[18..20].try_into().unwrap()),
                                fps: u16::from_le_bytes(ctl[20..22].try_into().unwrap()),
                                kbps: u32::from_le_bytes(ctl[22..26].try_into().unwrap()),
                            }
                        } else { default };
                        if fresh || s.peer != Some(from) {
                            eprintln!("viewer {from} connected: {}x{} {} fps {} kbps", want.width, want.height, want.fps, want.kbps);
                            s.last_input_seq = 0;
                            unsafe { sk_cap_request_idr() };
                        }
                        s.peer = Some(from); s.session = o.session; s.counter = o.counter; s.last_hello = mono_us();
                        s.want = Some(want);
                    }
                    T_IDR if o.session == s.session && o.counter > s.counter => { s.counter = o.counter; unsafe { sk_cap_request_idr() }; }
                    T_BYE if o.session == s.session && o.counter > s.counter => { s.counter = o.counter; drop_viewer(&mut s, "left"); }
                    T_INPUT if o.session == s.session && s.peer.is_some() => {
                        // Datagrams repeat recent events; apply only the ones not seen yet.
                        if o.len < 8 { continue; }
                        let base = u32::from_le_bytes(ctl[0..4].try_into().unwrap());
                        let count = ctl[4] as usize;
                        if o.len < 8 + count * EVENT { continue; }
                        for i in 0..count {
                            let seq = base.wrapping_add(i as u32);
                            if seq <= s.last_input_seq { continue; }
                            s.last_input_seq = seq;
                            unsafe { sk_input_apply(ctl[8 + i * EVENT..].as_ptr(), 1) };
                        }
                    }
                    _ => {}
                }
            }
            let mut s = shared.lock().unwrap();
            if s.peer.is_some() && mono_us() - s.last_hello > 3_000_000 { drop_viewer(&mut s, "timed out"); }
        }
    }

    pub fn run() {
        let key = load_key(&arg("--key", &default_key_path())).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
        let (w, h) = parse_size(&arg("--size", "1280x832"));
        let default = Params { width: w as u16, height: h as u16, fps: arg("--fps", "60").parse().expect("fps"), kbps: arg("--kbps", "10000").parse().expect("kbps") };
        let sock = UdpSocket::bind(arg("--bind", "0.0.0.0:47810")).expect("bind");
        sock.set_nonblocking(true).unwrap();
        let marked = mark_interactive(sock.as_raw_fd());
        if unsafe { sk_input_allowed() } == 0 {
            eprintln!("warning: no Accessibility permission, keyboard and mouse input will be ignored by macOS");
        }
        let shared = Arc::new(Mutex::new(Shared::default()));
        {
            let (sock, shared) = (sock.try_clone().unwrap(), shared.clone());
            std::thread::spawn(move || control(sock, key, shared, default));
        }

        let mut sealer = Sealer::new(key, DIR_TO_VIEWER);
        let mut running: Option<Params> = None;
        let mut frame = vec![0u8; 4 << 20];
        let mut plain = [0u8; VIDEO_HDR + CHUNK];
        let mut dgram = [0u8; MAX_DGRAM];
        let mut frame_id = 0u32;
        let (mut st_frames, mut st_bytes, mut st_enc, mut st_at) = (0u64, 0u64, 0u64, mono_us());
        eprintln!("sk-send ready{}", if marked { " (traffic marked as interactive video)" } else { "" });
        loop {
            let (peer, want) = { let s = shared.lock().unwrap(); (s.peer, s.want) };
            if running != want {
                if running.is_some() { unsafe { sk_cap_stop() }; running = None; eprintln!("capture stopped"); }
                if let Some(p) = want {
                    if unsafe { sk_cap_start(p.width as i32, p.height as i32, p.fps as i32, p.kbps as i32) } == 0 { running = Some(p); }
                    else { eprintln!("capture failed to start"); shared.lock().unwrap().want = None; }
                }
            }
            if running.is_none() { std::thread::sleep(std::time::Duration::from_millis(20)); continue; }

            let (mut capture_us, mut encoded_us, mut keyframe) = (0u64, 0u64, 0i32);
            let n = unsafe { sk_cap_next(frame.as_mut_ptr(), frame.len(), 10, &mut capture_us, &mut encoded_us, &mut keyframe) };
            if n == -2 { unsafe { sk_cap_stop() }; running = None; shared.lock().unwrap().want = None; continue; }
            if n <= 0 { continue; }
            let Some(to) = peer else { continue };
            let n = n as usize;
            frame_id = frame_id.wrapping_add(1);
            let cnt = n.div_ceil(CHUNK);
            let send_us = now_us();
            for i in 0..cnt {
                let part = &frame[i * CHUNK..n.min((i + 1) * CHUNK)];
                plain[0..4].copy_from_slice(&frame_id.to_le_bytes());
                plain[4..6].copy_from_slice(&(i as u16).to_le_bytes());
                plain[6..8].copy_from_slice(&(cnt as u16).to_le_bytes());
                plain[8] = keyframe as u8; plain[9] = 0; plain[10] = 0; plain[11] = 0;
                plain[12..20].copy_from_slice(&capture_us.to_le_bytes());
                plain[20..28].copy_from_slice(&send_us.to_le_bytes());
                plain[VIDEO_HDR..VIDEO_HDR + part.len()].copy_from_slice(part);
                let len = sealer.seal(T_VIDEO, &plain[..VIDEO_HDR + part.len()], &mut dgram);
                let _ = sock.send_to(&dgram[..len], to);
            }
            st_frames += 1; st_bytes += n as u64; st_enc += encoded_us - capture_us;
            if mono_us() - st_at > 5_000_000 {
                eprintln!("send: {:.1} fps, {:.0} kbps, display->encoded {:.2} ms",
                    st_frames as f64 / 5.0, st_bytes as f64 * 8.0 / 5000.0, st_enc as f64 / 1000.0 / st_frames as f64);
                (st_frames, st_bytes, st_enc, st_at) = (0, 0, 0, mono_us());
            }
        }
    }
}
