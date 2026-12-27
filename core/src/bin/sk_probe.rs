//! sk-probe: small checks against a running sk-send, without opening a window.
//!   sk-probe ping HOST:PORT                      is it up, what is it called, how big is its screen
//!   sk-probe input HOST:PORT EVENT...            connect briefly and send input events:
//!       move X Y (0..65535) | key USAGE (press and release) | hold USAGE MS | click
use sakusaku::*;
use std::net::UdpSocket;
use std::os::fd::AsRawFd;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 { eprintln!("usage: sk-probe ping HOST:PORT | sk-probe input HOST:PORT EVENT..."); std::process::exit(2); }
    let key = load_key(&default_key_path()).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
    let sock = UdpSocket::bind("0.0.0.0:0").expect("bind");
    sock.connect(&args[2]).unwrap_or_else(|e| { eprintln!("{}: {e}", args[2]); std::process::exit(2) });
    sock.set_nonblocking(true).unwrap();
    let mut sealer = Sealer::new(key, DIR_TO_SENDER);
    let mut out = [0u8; 512];
    let mut inbuf = [0u8; 512];
    let mut plain = [0u8; 512];
    match args[1].as_str() {
        "ping" => {
            let nonce = ((random_u32() as u64) << 32) | random_u32() as u64;
            let mut p = [0u8; 24];
            p[..8].copy_from_slice(PING_MAGIC);
            p[8..16].copy_from_slice(&now_us().to_le_bytes());
            p[16..24].copy_from_slice(&nonce.to_le_bytes());
            let n = sealer.seal(T_PING, &p, &mut out);
            let t0 = mono_us();
            let _ = sock.send(&out[..n]);
            while mono_us() - t0 < 600_000 {
                wait_readable(sock.as_raw_fd(), 50);
                let Ok(n) = sock.recv(&mut inbuf) else { continue };
                let Some(o) = open(&key, DIR_TO_VIEWER, &inbuf[..n], &mut plain) else { continue };
                if o.kind != T_PONG || o.len < 22 || &plain[..8] != PONG_MAGIC || plain[8..16] != nonce.to_le_bytes() { continue; }
                let (w, h) = (u16::from_le_bytes([plain[16], plain[17]]), u16::from_le_bytes([plain[18], plain[19]]));
                let len = (plain[21] as usize).min(o.len - 22);
                println!("online name={} display={}x{} busy={} rtt_ms={:.1}", String::from_utf8_lossy(&plain[22..22 + len]), w, h, plain[20], (mono_us() - t0) as f64 / 1000.0);
                return;
            }
            println!("offline");
            std::process::exit(1);
        }
        "input" => {
            let hello = |sealer: &mut Sealer, out: &mut [u8]| {
                let mut h = [0u8; 16];
                h[..8].copy_from_slice(HELLO_MAGIC);
                h[8..].copy_from_slice(&now_us().to_le_bytes());
                let n = sealer.seal(T_HELLO, &h, out);
                let _ = sock.send(&out[..n]);
            };
            hello(&mut sealer, &mut out);
            std::thread::sleep(std::time::Duration::from_millis(150));
            let mut seq = 0u32;
            let mut send = |sealer: &mut Sealer, kind: u8, a: u8, code: u16, x: i32, y: i32| {
                seq += 1;
                let mut p = [0u8; 8 + EVENT];
                p[0..4].copy_from_slice(&seq.to_le_bytes());
                p[4] = 1;
                p[8] = kind; p[9] = a; p[10..12].copy_from_slice(&code.to_le_bytes());
                p[12..16].copy_from_slice(&x.to_le_bytes()); p[16..20].copy_from_slice(&y.to_le_bytes());
                let mut o = [0u8; 64];
                let n = sealer.seal(T_INPUT, &p, &mut o);
                let _ = sock.send(&o[..n]);
            };
            let (mut x, mut y) = (32768i32, 32768i32);
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "move" => { x = args[i + 1].parse().unwrap(); y = args[i + 2].parse().unwrap(); send(&mut sealer, 2, 0, 0, x, y); i += 3; }
                    "key" => { let u: u16 = args[i + 1].parse().unwrap(); send(&mut sealer, 1, 1, u, 0, 0); std::thread::sleep(std::time::Duration::from_millis(30)); send(&mut sealer, 1, 0, u, 0, 0); i += 2; }
                    "hold" => { let u: u16 = args[i + 1].parse().unwrap(); let ms: u64 = args[i + 2].parse().unwrap(); send(&mut sealer, 1, 1, u, 0, 0); std::thread::sleep(std::time::Duration::from_millis(ms)); send(&mut sealer, 1, 0, u, 0, 0); i += 3; }
                    "click" => { send(&mut sealer, 3, 1, 1, x, y); std::thread::sleep(std::time::Duration::from_millis(30)); send(&mut sealer, 3, 1, 0, x, y); i += 1; }
                    other => { eprintln!("unknown event {other}"); std::process::exit(2); }
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            let n = sealer.seal(T_BYE, &[], &mut out);
            let _ = sock.send(&out[..n]);
        }
        _ => { eprintln!("unknown command"); std::process::exit(2); }
    }
}
