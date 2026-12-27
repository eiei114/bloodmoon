//! sk-view: receives the stream, reassembles frames, and hands them to the decoder and window.
use sakusaku::*;
use std::ffi::CString;
use std::net::UdpSocket;
use std::os::fd::AsRawFd;

fn main() {
    let key = load_key(&arg("--key", &format!("{}/.config/sakusaku/key", std::env::var("HOME").unwrap()))).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
    let host = arg("--host", "192.168.0.16:47810");
    let (ww, wh) = parse_size(&arg("--window", "1024x666"));
    let use_vaapi = (arg("--decoder", "vaapi") == "vaapi") as i32;
    let sock = UdpSocket::bind("0.0.0.0:0").expect("bind");
    sock.connect(&host).expect("connect");
    sock.set_nonblocking(true).unwrap();
    let title = CString::new("sakusaku").unwrap();
    if unsafe { sk_win_open(ww, wh, title.as_ptr()) } != 0 || unsafe { sk_dec_open(use_vaapi) } != 0 { std::process::exit(1); }

    let mut sealer = Sealer::new(key, DIR_TO_SENDER);
    let mut dgram = [0u8; MAX_DGRAM + 64];
    let mut plain = [0u8; MAX_DGRAM + 64];
    let mut out = [0u8; 64];
    let mut frame: Vec<u8> = vec![0u8; 1 << 20];
    // Reassembly state for the frame being received.
    let (mut cur_id, mut cur_cnt, mut cur_got, mut cur_len, mut cur_key, mut cur_capture) = (0u32, 0usize, 0usize, 0usize, false, 0u64);
    let mut seen = vec![false; 4096];
    let (mut last_done, mut need_key, mut last_idr, mut last_hello) = (0u32, true, 0u64, 0u64);
    let (mut sender_session, mut sender_counter) = (0u32, 0u64);
    let (mut st_frames, mut st_lost, mut st_age, mut st_dec, mut st_pres, mut st_own, mut st_at) = (0u64, 0u64, 0i64, 0u64, 0u64, 0u64, mono_us());
    let mut own = 0u64; // time spent in this file for the frame being received

    loop {
        if unsafe { sk_win_poll() } & 1 != 0 {
            let n = sealer.seal(T_BYE, &[], &mut out);
            let _ = sock.send(&out[..n]);
            break;
        }
        let now = mono_us();
        if now - last_hello > 500_000 {
            let mut hello = [0u8; 16];
            hello[..8].copy_from_slice(HELLO_MAGIC);
            hello[8..].copy_from_slice(&now_us().to_le_bytes());
            let n = sealer.seal(T_HELLO, &hello, &mut out);
            let _ = sock.send(&out[..n]);
            last_hello = now;
        }
        // Drain first, wait only when the socket is empty (the shape the Blood port ended up with).
        let Ok(n) = sock.recv(&mut dgram) else { wait_readable(sock.as_raw_fd(), 4); continue };
        let t_pkt = mono_us();
        let Some(o) = open(&key, DIR_TO_VIEWER, &dgram[..n], &mut plain) else { continue };
        if o.kind != T_VIDEO || o.len < VIDEO_HDR { continue; }
        if o.session != sender_session { sender_session = o.session; sender_counter = 0; last_done = 0; need_key = true; cur_cnt = 0; }
        // Reordering inside a frame is fine; only reject exact replays of old traffic.
        if o.counter + 4096 < sender_counter { continue; }
        sender_counter = sender_counter.max(o.counter);

        let id = u32::from_le_bytes(plain[0..4].try_into().unwrap());
        let idx = u16::from_le_bytes(plain[4..6].try_into().unwrap()) as usize;
        let cnt = u16::from_le_bytes(plain[6..8].try_into().unwrap()) as usize;
        let is_key = plain[8] & 1 != 0;
        let payload = &plain[VIDEO_HDR..o.len];
        if cnt == 0 || idx >= cnt || cnt > seen.len() || payload.len() > CHUNK { continue; }
        if id != cur_id || cur_cnt == 0 {
            if id <= last_done && last_done != 0 { continue; } // late packet of a finished frame
            if cur_cnt != 0 && cur_got < cur_cnt { st_lost += 1; need_key = true; }
            cur_id = id; cur_cnt = cnt; cur_got = 0; cur_len = 0; cur_key = is_key; own = 0;
            cur_capture = u64::from_le_bytes(plain[12..20].try_into().unwrap());
            seen[..cnt].fill(false);
            if frame.len() < cnt * CHUNK { frame.resize(cnt * CHUNK, 0); }
        }
        if seen[idx] { continue; }
        seen[idx] = true;
        frame[idx * CHUNK..idx * CHUNK + payload.len()].copy_from_slice(payload);
        if idx == cnt - 1 { cur_len = idx * CHUNK + payload.len(); }
        cur_got += 1;
        own += mono_us() - t_pkt;
        if cur_got < cur_cnt { continue; }

        // Frame complete.
        let gap = last_done != 0 && id != last_done.wrapping_add(1);
        last_done = id; cur_cnt = 0;
        if gap && !cur_key { st_lost += 1; need_key = true; }
        if need_key && !cur_key {
            if now - last_idr > 100_000 {
                let n = sealer.seal(T_IDR, &[], &mut out);
                let _ = sock.send(&out[..n]);
                last_idr = now;
            }
            continue;
        }
        need_key = false;
        let (mut dec, mut pres) = (0u32, 0u32);
        let r = unsafe { sk_decode_present(frame.as_ptr(), cur_len, &mut dec, &mut pres) };
        if r < 0 { need_key = true; continue; }
        if r == 0 {
            st_frames += 1; st_dec += dec as u64; st_pres += pres as u64; st_own += own;
            st_age += now_us() as i64 - cur_capture as i64;
        }
        if mono_us() - st_at > 2_000_000 && st_frames > 0 {
            eprintln!("view: {:.1} fps, lost {}, display->shown {:.2} ms (clock offset included), decode {:.2} ms, present {:.2} ms, own code {:.0} us/frame",
                st_frames as f64 / 2.0, st_lost, st_age as f64 / 1000.0 / st_frames as f64, st_dec as f64 / 1000.0 / st_frames as f64, st_pres as f64 / 1000.0 / st_frames as f64, st_own as f64 / st_frames as f64);
            (st_frames, st_lost, st_age, st_dec, st_pres, st_own, st_at) = (0, 0, 0, 0, 0, 0, mono_us());
        }
    }
    unsafe { sk_close() };
}
