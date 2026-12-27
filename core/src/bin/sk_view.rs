//! sk-view: the stream window. A network thread receives, reassembles and decodes; the main thread
//! waits for window events, shows pictures and sends keyboard and mouse input.
#[cfg(not(target_os = "linux"))]
fn main() { eprintln!("sk-view runs on Linux"); }

#[cfg(target_os = "linux")]
fn main() { linux::run() }

#[cfg(target_os = "linux")]
mod linux {
    use sakusaku::glue_linux::{Decoder, Window};
    use sakusaku::*;
    use std::collections::VecDeque;
    use std::net::UdpSocket;
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Stats { frames: AtomicU64, lost: AtomicU64, age_us: AtomicU64, decode_us: AtomicU64 }

    /// Network thread: datagrams in, decoded pictures out (parked in the shim for the main thread).
    fn receive(sock: UdpSocket, key: [u8; 32], sealer: Arc<Mutex<Sealer>>, stats: Arc<Stats>, stop: Arc<AtomicBool>, mut decoder: Decoder) {
        let mut dgram = [0u8; MAX_DGRAM + 64];
        let mut plain = [0u8; MAX_DGRAM + 64];
        let mut out = [0u8; 64];
        let mut frame: Vec<u8> = vec![0u8; 1 << 20];
        let (mut cur_id, mut cur_cnt, mut cur_got, mut cur_len, mut cur_key, mut cur_capture) = (0u32, 0usize, 0usize, 0usize, false, 0u64);
        let mut seen = vec![false; 4096];
        let (mut last_done, mut need_key, mut last_idr) = (0u32, true, 0u64);
        let (mut sender_session, mut sender_counter) = (0u32, 0u64);
        while !stop.load(Ordering::Relaxed) {
            let Ok(n) = sock.recv(&mut dgram) else { wait_readable(sock.as_raw_fd(), 50); continue };
            let Some(o) = open(&key, DIR_TO_VIEWER, &dgram[..n], &mut plain) else { continue };
            if o.kind != T_VIDEO || o.len < VIDEO_HDR { continue; }
            if o.session != sender_session { sender_session = o.session; sender_counter = 0; last_done = 0; need_key = true; cur_cnt = 0; }
            if o.counter + 4096 < sender_counter { continue; }
            sender_counter = sender_counter.max(o.counter);

            let id = u32::from_le_bytes(plain[0..4].try_into().unwrap());
            let idx = u16::from_le_bytes(plain[4..6].try_into().unwrap()) as usize;
            let cnt = u16::from_le_bytes(plain[6..8].try_into().unwrap()) as usize;
            let is_key = plain[8] & 1 != 0;
            let payload = &plain[VIDEO_HDR..o.len];
            if cnt == 0 || idx >= cnt || cnt > seen.len() || payload.len() > CHUNK { continue; }
            if id != cur_id || cur_cnt == 0 {
                if id <= last_done && last_done != 0 { continue; }
                if cur_cnt != 0 && cur_got < cur_cnt { stats.lost.fetch_add(1, Ordering::Relaxed); need_key = true; }
                cur_id = id; cur_cnt = cnt; cur_got = 0; cur_len = 0; cur_key = is_key;
                cur_capture = u64::from_le_bytes(plain[12..20].try_into().unwrap());
                seen[..cnt].fill(false);
                if frame.len() < cnt * CHUNK { frame.resize(cnt * CHUNK, 0); }
            }
            if seen[idx] { continue; }
            seen[idx] = true;
            frame[idx * CHUNK..idx * CHUNK + payload.len()].copy_from_slice(payload);
            if idx == cnt - 1 { cur_len = idx * CHUNK + payload.len(); }
            cur_got += 1;
            if cur_got < cur_cnt { continue; }

            let gap = last_done != 0 && id != last_done.wrapping_add(1);
            last_done = id; cur_cnt = 0;
            if gap && !cur_key { stats.lost.fetch_add(1, Ordering::Relaxed); need_key = true; }
            if need_key && !cur_key {
                let now = mono_us();
                if now - last_idr > 100_000 {
                    let n = sealer.lock().unwrap().seal(T_IDR, &[], &mut out);
                    let _ = sock.send(&out[..n]);
                    last_idr = now;
                }
                continue;
            }
            need_key = false;
            let t0 = mono_us();
            match decoder.decode(&frame[..cur_len]) {
                Err(()) => { need_key = true; continue; }
                Ok(false) => {}
                Ok(true) => {
                    stats.frames.fetch_add(1, Ordering::Relaxed);
                    stats.decode_us.fetch_add(mono_us() - t0, Ordering::Relaxed);
                    stats.age_us.fetch_add(now_us().saturating_sub(cur_capture), Ordering::Relaxed);
                }
            }
        }
    }

    /// Ends the viewer. When the launcher started it (--return), the launcher takes the process back,
    /// on the app list of the same PC; otherwise the process exits with `code`.
    fn finish(code: i32) -> ! {
        let back = arg("--return", "");
        if !back.is_empty() {
            use std::os::unix::process::CommandExt;
            let err = std::process::Command::new(&back).arg("--back").arg(arg("--return-arg", "0")).exec();
            eprintln!("{back}: {err}");
        }
        std::process::exit(code)
    }

    pub fn run() {
        let key = load_key(&arg("--key", &default_key_path())).unwrap_or_else(|e| { eprintln!("{e}"); finish(2) });
        let mut host = arg("--host", "192.168.0.16:47810");
        if !host.contains(':') { host.push_str(":47810"); }
        let (ww, wh) = parse_size(&arg("--window", "1024x666"));
        let (sw, sh) = parse_size(&arg("--size", "1280x832"));
        let params = Params { width: sw as u16, height: sh as u16, fps: arg("--fps", "60").parse().expect("fps"), kbps: arg("--kbps", "10000").parse().expect("kbps") };
        let use_vaapi = arg("--decoder", "vaapi") == "vaapi";
        let show_stats = flag("--stats");
        let sock = UdpSocket::bind("0.0.0.0:0").expect("bind");
        sock.connect(&host).unwrap_or_else(|e| { eprintln!("{host}: {e}"); finish(2) });
        sock.set_nonblocking(true).unwrap();
        mark_interactive(sock.as_raw_fd());
        let mut win = Window::open(ww, wh, &arg("--title", "sakusaku"), flag("--fullscreen")).unwrap_or_else(|e| { eprintln!("{e}"); finish(1) });
        let decoder = Decoder::open(use_vaapi).unwrap_or_else(|e| { eprintln!("{e}"); finish(1) });

        let sealer = Arc::new(Mutex::new(Sealer::new(key, DIR_TO_SENDER)));
        let stats = Arc::new(Stats::default());
        let stop = Arc::new(AtomicBool::new(false));
        let net = {
            let (sock, sealer, stats, stop) = (sock.try_clone().unwrap(), sealer.clone(), stats.clone(), stop.clone());
            std::thread::spawn(move || receive(sock, key, sealer, stats, stop, decoder))
        };

        let mut out = [0u8; 8 + INPUT_WINDOW * EVENT + HDR + TAG + 16];
        let mut plain = [0u8; 8 + INPUT_WINDOW * EVENT];
        let mut recent: VecDeque<[u8; EVENT]> = VecDeque::with_capacity(INPUT_WINDOW);
        let (mut seq, mut repeats, mut last_input, mut last_hello) = (0u32, 0u32, 0u64, 0u64);
        let (mut shown, mut present_us, mut st_at) = (0u64, 0u64, mono_us());
        let send_input = |recent: &VecDeque<[u8; EVENT]>, seq: u32, plain: &mut [u8], out: &mut [u8]| {
            let count = recent.len();
            plain[0..4].copy_from_slice(&(seq + 1 - count as u32).to_le_bytes());
            plain[4] = count as u8; plain[5] = 0; plain[6] = 0; plain[7] = 0;
            for (i, e) in recent.iter().enumerate() { plain[8 + i * EVENT..8 + (i + 1) * EVENT].copy_from_slice(e); }
            let n = sealer.lock().unwrap().seal(T_INPUT, &plain[..8 + count * EVENT], out);
            let _ = sock.send(&out[..n]);
        };
        loop {
            // Wake for window events and new pictures; otherwise at most every 8 ms for the resend timer.
            let bits = win.wait(if repeats > 0 { 8 } else { 100 });
            let now = mono_us();
            if bits & 4 != 0 {
                // One datagram per 16 events, so none falls out of the repeat window unsent.
                for batch in win.take_input().chunks(INPUT_WINDOW) {
                    for e in batch {
                        if recent.len() == INPUT_WINDOW { recent.pop_front(); }
                        recent.push_back(*e);
                        seq += 1;
                    }
                    send_input(&recent, seq, &mut plain, &mut out);
                }
                repeats = 2; last_input = now;
            } else if repeats > 0 && now - last_input >= 8_000 {
                send_input(&recent, seq, &mut plain, &mut out);
                repeats -= 1; last_input = now;
            }
            if bits & 2 != 0 {
                if let Some(p) = win.present() { shown += 1; present_us += p as u64; }
            }
            if bits & 1 != 0 {
                send_input(&recent, seq, &mut plain, &mut out); // carries the release-all event
                let n = sealer.lock().unwrap().seal(T_BYE, &[], &mut out);
                let _ = sock.send(&out[..n]);
                break;
            }
            if now - last_hello > 500_000 {
                let mut hello = [0u8; 28];
                hello[..8].copy_from_slice(HELLO_MAGIC);
                hello[8..16].copy_from_slice(&now_us().to_le_bytes());
                hello[16..18].copy_from_slice(&params.width.to_le_bytes());
                hello[18..20].copy_from_slice(&params.height.to_le_bytes());
                hello[20..22].copy_from_slice(&params.fps.to_le_bytes());
                hello[22..26].copy_from_slice(&params.kbps.to_le_bytes());
                let n = sealer.lock().unwrap().seal(T_HELLO, &hello, &mut out);
                let _ = sock.send(&out[..n]);
                last_hello = now;
            }
            if show_stats && now - st_at > 2_000_000 {
                let f = stats.frames.swap(0, Ordering::Relaxed);
                let (age, dec, lost) = (stats.age_us.swap(0, Ordering::Relaxed), stats.decode_us.swap(0, Ordering::Relaxed), stats.lost.swap(0, Ordering::Relaxed));
                if f > 0 && shown > 0 {
                    eprintln!("view: {:.1} fps decoded, {:.1} fps shown, lost {}, display->decoded {:.2} ms (clock offset included), decode {:.2} ms, present {:.2} ms",
                        f as f64 / 2.0, shown as f64 / 2.0, lost, age as f64 / 1000.0 / f as f64, dec as f64 / 1000.0 / f as f64, present_us as f64 / 1000.0 / shown as f64);
                }
                (shown, present_us, st_at) = (0, 0, now);
            }
        }
        stop.store(true, Ordering::Relaxed);
        let _ = net.join();
        win.close();
        finish(0)
    }
}
