//! sk-view: the stream window. One thread: it sleeps until the socket or the window has something,
//! then handles both. Round 3 of the viewer rewrite, ported back from view-blood/view.blood: the
//! Blood version had no network thread, and showing a decoded picture without a hand-over between
//! threads measured 0.15 ms faster (0.29 ms against 0.45 ms from decoded to shown).
#[cfg(not(target_os = "linux"))]
fn main() { eprintln!("sk-view runs on Linux"); }

#[cfg(target_os = "linux")]
fn main() { linux::run() }

#[cfg(target_os = "linux")]
mod linux {
    use sakusaku::glue_linux::{Audio, Decoder, Picture, SoundDecoder, Window};
    use sakusaku::*;
    use std::collections::VecDeque;
    use std::net::UdpSocket;
    use std::os::fd::AsRawFd;

    /// Reassembly of the frame being received.
    struct Rx {
        frame: Vec<u8>,
        seen: Vec<bool>,
        cur_id: u32,
        cur_cnt: usize,
        cur_got: usize,
        cur_len: usize,
        cur_key: bool,
        cur_capture: u64,
        last_done: u32,
        need_key: bool,
        /// Set when a frame arrived that cannot be decoded until the sender sends a keyframe.
        ask_key: bool,
        sender_session: u32,
        sender_counter: u64,
        lost: u64,
    }

    impl Rx {
        fn new() -> Rx {
            Rx { frame: vec![0u8; 1 << 20], seen: vec![false; 4096], cur_id: 0, cur_cnt: 0, cur_got: 0, cur_len: 0, cur_key: false,
                 cur_capture: 0, last_done: 0, need_key: true, ask_key: false, sender_session: 0, sender_counter: 0, lost: 0 }
        }

        /// Files one video datagram. Returns the length of a frame that is complete and can be decoded.
        fn take(&mut self, o: &Opened, plain: &[u8]) -> Option<usize> {
            if o.kind != T_VIDEO || o.len < VIDEO_HDR { return None; }
            if o.session != self.sender_session { self.sender_session = o.session; self.sender_counter = 0; self.last_done = 0; self.need_key = true; self.cur_cnt = 0; }
            // Reordering inside a frame is fine; only reject exact replays of old traffic.
            if o.counter + 4096 < self.sender_counter { return None; }
            self.sender_counter = self.sender_counter.max(o.counter);
            let id = u32::from_le_bytes(plain[0..4].try_into().unwrap());
            let idx = u16::from_le_bytes(plain[4..6].try_into().unwrap()) as usize;
            let cnt = u16::from_le_bytes(plain[6..8].try_into().unwrap()) as usize;
            let is_key = plain[8] & 1 != 0;
            let payload = &plain[VIDEO_HDR..o.len];
            if cnt == 0 || idx >= cnt || cnt > self.seen.len() || payload.len() > CHUNK { return None; }
            if id != self.cur_id || self.cur_cnt == 0 {
                if id <= self.last_done && self.last_done != 0 { return None; } // late packet of a finished frame
                if self.cur_cnt != 0 && self.cur_got < self.cur_cnt { self.lost += 1; self.need_key = true; }
                self.cur_id = id; self.cur_cnt = cnt; self.cur_got = 0; self.cur_len = 0; self.cur_key = is_key;
                self.cur_capture = u64::from_le_bytes(plain[12..20].try_into().unwrap());
                self.seen[..cnt].fill(false);
                if self.frame.len() < cnt * CHUNK { self.frame.resize(cnt * CHUNK, 0); }
            }
            if self.seen[idx] { return None; }
            self.seen[idx] = true;
            self.frame[idx * CHUNK..idx * CHUNK + payload.len()].copy_from_slice(payload);
            if idx == cnt - 1 { self.cur_len = idx * CHUNK + payload.len(); }
            self.cur_got += 1;
            if self.cur_got < self.cur_cnt { return None; }

            let gap = self.last_done != 0 && id != self.last_done.wrapping_add(1);
            self.last_done = id; self.cur_cnt = 0;
            if gap && !self.cur_key { self.lost += 1; self.need_key = true; }
            if self.need_key && !self.cur_key { self.ask_key = true; return None; }
            self.need_key = false;
            Some(self.cur_len)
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
        let params = Params { width: sw as u16, height: sh as u16, fps: arg("--fps", "60").parse().expect("fps"), kbps: arg("--kbps", "10000").parse().expect("kbps"), audio: !flag("--no-audio"), opus: false, mute: flag("--mute-host") };
        let show_stats = flag("--stats");
        let sock = UdpSocket::bind("0.0.0.0:0").expect("bind");
        sock.connect(&host).unwrap_or_else(|e| { eprintln!("{host}: {e}"); finish(2) });
        sock.set_nonblocking(true).unwrap();
        mark_interactive(sock.as_raw_fd());
        let mut win = Window::open(ww, wh, &arg("--title", "sakusaku"), flag("--fullscreen")).unwrap_or_else(|e| { eprintln!("{e}"); finish(1) });
        let feedback = show_stats && win.enable_feedback();
        let test_phase = std::env::var("SK_TEST_PHASE").is_ok();
        let mut lcg = mono_us();
        let refresh_hz: f64 = arg("--refresh", "60.001").parse().unwrap_or(60.0);
        // Sound is optional: without an output device the stream still shows.
        let (mut st_sound, mut st_sound_age, mut st_sound_lost) = (0u64, 0u64, 0u64);
        // The smallest and the largest captured->arrived time since the last report: their difference is the jitter.
        let mut st_sound_span = (u64::MAX, 0u64);
        // The number of the last sound datagram played, and the capture time the one after it must carry.
        let (mut sound_seq, mut sound_next) = (0u32, 0u64);
        let mut audio = if params.audio {
            Audio::open(arg("--audio-cushion", "15").parse().unwrap_or(15)).map_err(|e| eprintln!("{e}")).ok()
        } else { None };
        // Compressed sound is asked for when this build can decode it (--pcm: ask for it as it is).
        let mut sound_decoder = if audio.is_some() && !flag("--pcm") { SoundDecoder::open() } else { None };
        let mut decoder = Decoder::open(arg("--decoder", "vaapi") == "vaapi").unwrap_or_else(|e| { eprintln!("{e}"); finish(1) });

        let mut sealer = Sealer::new(key, DIR_TO_SENDER);
        let mut rx = Rx::new();
        let mut dgram = [0u8; MAX_DGRAM + 64];
        let mut plain = [0u8; MAX_DGRAM + 64];
        let mut out = [0u8; 8 + INPUT_WINDOW * EVENT + HDR + TAG + 16];
        let mut msg = [0u8; 8 + INPUT_WINDOW * EVENT];
        // The last 16 input events, oldest first: every input datagram repeats them.
        let mut recent: VecDeque<[u8; EVENT]> = VecDeque::with_capacity(INPUT_WINDOW);
        let (mut seq, mut repeats, mut last_input, mut last_hello, mut last_idr) = (0u32, 0u32, 0u64, 0u64, 0u64);
        let mut pending: Option<(Picture, u64)> = None;
        let (mut st_frames, mut st_shown, mut st_age, mut st_shown_age, mut st_dec, mut st_pres, mut st_at) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, mono_us());
        let send_input = |sealer: &mut Sealer, recent: &VecDeque<[u8; EVENT]>, seq: u32, msg: &mut [u8], out: &mut [u8]| {
            let count = recent.len();
            msg[0..4].copy_from_slice(&(seq + 1 - count as u32).to_le_bytes());
            msg[4] = count as u8; msg[5] = 0; msg[6] = 0; msg[7] = 0;
            for (i, e) in recent.iter().enumerate() { msg[8 + i * EVENT..8 + (i + 1) * EVENT].copy_from_slice(e); }
            let n = sealer.seal(T_INPUT, &msg[..8 + count * EVENT], out);
            let _ = sock.send(&out[..n]);
        };

        loop {
            let now = mono_us();

            // The network: file every datagram that has arrived, decode the frames they complete.
            while let Ok(n) = sock.recv(&mut dgram) {
                let Some(o) = open(&key, DIR_TO_VIEWER, &dgram[..n], &mut plain) else { continue };
                if o.kind == T_AUDIO {
                    // seq u32 | frames u16 | channels u8 | codec u8 | capture_us u64 | samples or one Opus packet
                    let Some(a) = audio.as_mut() else { continue };
                    if o.len <= AUDIO_HDR || plain[6] != 2 { continue; }
                    let frames = u16::from_le_bytes([plain[4], plain[5]]) as usize;
                    let seq = u32::from_le_bytes(plain[0..4].try_into().unwrap());
                    let captured = u64::from_le_bytes(plain[8..16].try_into().unwrap());
                    let length = frames as u64 * 1_000_000 / 48_000;
                    // One that was overtaken on the way is left out. (A sender that started anew counts from 1 again.)
                    let step = seq.wrapping_sub(sound_seq) as i32;
                    if frames == 0 || (step <= 0 && step > -64) { continue; }
                    let mut follows = step == 1 && captured.abs_diff(sound_next) < 2000;
                    match plain[7] {
                        AUDIO_PCM if o.len == AUDIO_HDR + frames * 4 => a.push(&plain[AUDIO_HDR..o.len], follows),
                        AUDIO_OPUS => {
                            let Some(d) = sound_decoder.as_mut() else { continue };
                            // Up to three packets lost on the way (their numbers and the times agree on it):
                            // the decoder makes up what they held. Any other jump is a pause.
                            let lost = (step - 1) as u64;
                            if (1..=3).contains(&lost) && captured.abs_diff(sound_next + lost * length) < 2000 {
                                for _ in 0..lost { if let Some(pcm) = d.conceal(frames) { a.push(pcm, true); } }
                                st_sound_lost += lost;
                                follows = true;
                            } else if !follows {
                                d.reset();
                            }
                            let Some(pcm) = d.decode(&plain[AUDIO_HDR..o.len]) else { continue };
                            a.push(pcm, follows);
                        }
                        _ => continue,
                    }
                    sound_seq = seq;
                    sound_next = captured + length;
                    let age = now_us().saturating_sub(captured);
                    st_sound += 1; st_sound_age += age;
                    st_sound_span = (st_sound_span.0.min(age), st_sound_span.1.max(age));
                    continue;
                }
                let Some(len) = rx.take(&o, &plain) else { continue };
                let t0 = mono_us();
                match decoder.decode(&rx.frame[..len]) {
                    Err(()) => rx.need_key = true,
                    Ok(None) => {}
                    Ok(Some(pic)) => {
                        // A picture that was still waiting is skipped: only the newest goes on screen.
                        pending = Some((pic, rx.cur_capture));
                        st_frames += 1; st_dec += mono_us() - t0; st_age += now_us().saturating_sub(rx.cur_capture);
                    }
                }
            }
            if rx.ask_key {
                if now - last_idr > 100_000 {
                    let n = sealer.seal(T_IDR, &[], &mut out);
                    let _ = sock.send(&out[..n]);
                    last_idr = now;
                }
                rx.ask_key = false;
            }
            if let Some((pic, captured)) = pending.take() {
                // Measurement aid: show each picture at a random moment of the refresh interval, so the
                // average swap->screen time does not depend on how the stream happens to line up with the display.
                if test_phase {
                    lcg = lcg.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    std::thread::sleep(std::time::Duration::from_micros((lcg >> 33) % 16_667));
                }
                st_pres += win.present(pic) as u64;
                st_shown += 1; st_shown_age += now_us().saturating_sub(captured);
            }

            // The window: keyboard and mouse go out at once, and again twice in case a datagram is lost.
            let quit = win.pump();
            let fresh = win.take_input();
            if !fresh.is_empty() {
                // One datagram per 16 events, so none falls out of the repeat window unsent.
                for batch in fresh.chunks(INPUT_WINDOW) {
                    for e in batch {
                        if recent.len() == INPUT_WINDOW { recent.pop_front(); }
                        recent.push_back(*e);
                        seq += 1;
                    }
                    send_input(&mut sealer, &recent, seq, &mut msg, &mut out);
                }
                repeats = 2; last_input = now;
            } else if repeats > 0 && now - last_input >= 8_000 {
                send_input(&mut sealer, &recent, seq, &mut msg, &mut out);
                repeats -= 1; last_input = now;
            }
            if quit {
                let n = sealer.seal(T_BYE, &[], &mut out);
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
                // 1: send the sound too, 2: Opus is understood, 4: keep the Mac itself silent meanwhile
                hello[26] = audio.is_some() as u8 | (sound_decoder.is_some() as u8) << 1 | ((params.mute && audio.is_some()) as u8) << 2;
                let n = sealer.seal(T_HELLO, &hello, &mut out);
                let _ = sock.send(&out[..n]);
                last_hello = now;
            }
            if show_stats && now - st_at > 2_000_000 {
                if st_frames > 0 && st_shown > 0 {
                    eprintln!("view: {:.1} fps decoded, {:.1} fps shown, lost {}, display->decoded {:.2} ms, display->shown {:.2} ms (clock offset included), decode {:.2} ms, present {:.2} ms",
                        st_frames as f64 / 2.0, st_shown as f64 / 2.0, rx.lost, st_age as f64 / 1000.0 / st_frames as f64, st_shown_age as f64 / 1000.0 / st_shown as f64,
                        st_dec as f64 / 1000.0 / st_frames as f64, st_pres as f64 / 1000.0 / st_shown as f64);
                }
                if let Some(a) = audio.as_mut() {
                    let (n, queued, late, shortened, cushion) = a.take_stats();
                    if n > 0 { eprintln!("sound: {:.0} datagrams/s, captured->arrived {:.2} ms (clock offset included), jitter {:.1} ms, {queued:.1} ms queued on arrival, cushion {cushion} ms, {late} came late, {st_sound_lost} lost, queue shortened {shortened} times", n as f64 / 2.0, st_sound_age as f64 / st_sound.max(1) as f64 / 1000.0, st_sound_span.1.saturating_sub(st_sound_span.0) as f64 / 1000.0); }
                    st_sound = 0; st_sound_age = 0; st_sound_lost = 0; st_sound_span = (u64::MAX, 0);
                }
                if feedback {
                    let mut f = win.take_feedback();
                    if f.presented > 0 {
                        f.delays.sort_unstable();
                        let at = |p: usize| f.delays[(f.delays.len() * p / 100).min(f.delays.len() - 1)] as f64 / 1000.0;
                        // Pictures that went out on the display's refresh are a whole number of refresh
                        // intervals apart; a torn picture goes out in between.
                        let period = 1_000_000.0 / refresh_hz;
                        let steps = f.stamps.windows(2).map(|w| (w[1] - w[0]) as f64).filter(|d| *d > 0.0);
                        let (mut on_grid, mut total) = (0u32, 0u32);
                        for d in steps { let r = d % period; total += 1; if r.min(period - r) < 400.0 { on_grid += 1; } }
                        let mean = f.delays.iter().map(|d| *d as f64).sum::<f64>() / f.delays.len() as f64 / 1000.0;
                        eprintln!("screen: swap->screen mean {mean:.1} ms, median {:.1} ms (fastest {:.1}, 90% within {:.1}, slowest {:.1}), {} shown, {} replaced before showing, {}% on the refresh grid, {}% direct scanout",
                            at(50), at(0), at(90), at(100), f.presented, f.discarded, if total > 0 { on_grid * 100 / total } else { 0 }, f.zero_copy * 100 / f.presented);
                    }
                }
                (st_frames, st_shown, st_age, st_shown_age, st_dec, st_pres, st_at) = (0, 0, 0, 0, 0, 0, now);
                rx.lost = 0;
            }

            // Sleep until the socket or the window has something, or a timer is due.
            let mut wait_us = 500_000u64.saturating_sub(now - last_hello).min(100_000);
            if repeats > 0 { wait_us = wait_us.min(8_000u64.saturating_sub(now - last_input)); }
            wait_readable2(sock.as_raw_fd(), win.fd(), wait_us.div_ceil(1000) as i32);
        }
        if let Some(a) = audio { a.close(); }
        if let Some(d) = sound_decoder { d.close(); }
        win.close();
        finish(0)
    }
}
