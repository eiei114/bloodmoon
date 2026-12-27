//! sk-send: captures the Mac screen and streams it to the viewer that says hello.
use sakusaku::*;
use std::net::{SocketAddr, UdpSocket};

fn main() {
    let key = load_key(&arg("--key", &format!("{}/.config/sakusaku/key", std::env::var("HOME").unwrap()))).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
    let (w, h) = parse_size(&arg("--size", "1280x832"));
    let fps: i32 = arg("--fps", "60").parse().expect("fps");
    let kbps: i32 = arg("--kbps", "10000").parse().expect("kbps");
    let sock = UdpSocket::bind(arg("--bind", "0.0.0.0:47810")).expect("bind");
    sock.set_nonblocking(true).unwrap();
    if unsafe { sk_cap_start(w, h, fps, kbps) } != 0 { std::process::exit(1); }

    let mut sealer = Sealer::new(key, DIR_TO_VIEWER);
    let mut peer: Option<SocketAddr> = None;
    let (mut peer_session, mut peer_counter, mut last_hello) = (0u32, 0u64, 0u64);
    let mut frame = vec![0u8; 4 << 20];
    let mut plain = [0u8; VIDEO_HDR + CHUNK];
    let mut dgram = [0u8; MAX_DGRAM];
    let mut inbuf = [0u8; 256];
    let mut ctl = [0u8; 256];
    let mut frame_id = 0u32;
    let (mut st_frames, mut st_bytes, mut st_enc, mut st_own, mut st_at) = (0u64, 0u64, 0u64, 0u64, mono_us());

    loop {
        // Control datagrams from the viewer.
        while let Ok((n, from)) = sock.recv_from(&mut inbuf) {
            let Some(o) = open(&key, DIR_TO_SENDER, &inbuf[..n], &mut ctl) else { continue };
            let fresh = o.session != peer_session;
            if !fresh && o.counter <= peer_counter { continue; }
            match o.kind {
                T_HELLO => {
                    if o.len != 16 || &ctl[..8] != HELLO_MAGIC { continue; }
                    let theirs = u64::from_le_bytes(ctl[8..16].try_into().unwrap());
                    if now_us().abs_diff(theirs) > 5_000_000 { continue; }
                    if fresh || peer != Some(from) {
                        eprintln!("viewer {from} connected");
                        unsafe { sk_cap_request_idr() };
                    }
                    peer = Some(from); peer_session = o.session; peer_counter = o.counter; last_hello = mono_us();
                }
                T_IDR if !fresh => { peer_counter = o.counter; unsafe { sk_cap_request_idr() }; }
                T_BYE if !fresh => { peer_counter = o.counter; peer = None; eprintln!("viewer left"); }
                _ => {}
            }
        }
        if peer.is_some() && mono_us() - last_hello > 3_000_000 { peer = None; eprintln!("viewer timed out"); }

        let (mut capture_us, mut encoded_us, mut keyframe) = (0u64, 0u64, 0i32);
        let n = unsafe { sk_cap_next(frame.as_mut_ptr(), frame.len(), 10, &mut capture_us, &mut encoded_us, &mut keyframe) };
        if n == -2 { break; }
        if n <= 0 { continue; }
        let Some(to) = peer else { continue };
        let n = n as usize;
        let t_own = mono_us();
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
        st_frames += 1; st_bytes += n as u64; st_enc += encoded_us - capture_us; st_own += mono_us() - t_own;
        if mono_us() - st_at > 2_000_000 {
            eprintln!("send: {:.1} fps, {:.0} kbps, display->encoded {:.2} ms, own code {:.0} us/frame",
                st_frames as f64 / 2.0, st_bytes as f64 * 8.0 / 2000.0, st_enc as f64 / 1000.0 / st_frames as f64, st_own as f64 / st_frames as f64);
            (st_frames, st_bytes, st_enc, st_own, st_at) = (0, 0, 0, 0, mono_us());
        }
    }
    unsafe { sk_cap_stop() };
}
