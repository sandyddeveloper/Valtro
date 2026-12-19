//! Encrypted TCP control transport (`0x00` handshake -> `0x01` AES-256-GCM frames).

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::PhoneNews;
use super::crypto::{AesGcm, NONCE_LEN, ct_eq, hex_decode, hex_encode, hmac_sha256, random_bytes};
use super::protocol::{PhoneCaps, WireMsg};
use super::store::{PairSession, PairedDevice, PhoneStore};
use crate::events::{AppEvent, EventSender};
use crate::log;

const FRAME_HANDSHAKE: u8 = 0x00;
const FRAME_ENCRYPTED: u8 = 0x01;
const MAX_FRAME_LEN: usize = 2 * 1024 * 1024;
const AAD: &[u8] = b"PERCH1";

#[derive(Clone)]
pub struct ActiveSession {
    pub device: PairedDevice,
    pub caps: PhoneCaps,
    pub ip: String,
    pub file_port: u16,
    pub writer: Arc<Mutex<TcpStream>>,
    pub secret: [u8; 32],
}

pub fn bind_control(port: u16) -> Result<(TcpListener, u16), String> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))
        .or_else(|_| TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|e| format!("control bind: {e}"))?;
    let _ = listener.set_nonblocking(true);
    let actual = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    Ok((listener, actual))
}

pub fn read_frame(stream: &mut TcpStream) -> Result<(u8, Vec<u8>), String> {
    let mut head = [0u8; 5];
    stream.read_exact(&mut head).map_err(|e| format!("read header: {e}"))?;
    let kind = head[0];
    let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MAX_FRAME_LEN {
        return Err("oversized phone control frame".into());
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).map_err(|e| format!("read body: {e}"))?;
    Ok((kind, buf))
}

pub fn write_handshake(stream: &mut TcpStream, msg: &WireMsg) -> Result<(), String> {
    let body = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(5 + body.len());
    out.push(FRAME_HANDSHAKE);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    stream.write_all(&out).map_err(|e| format!("write handshake: {e}"))?;
    stream.flush().map_err(|e| e.to_string())
}

pub fn write_encrypted(stream: &mut TcpStream, secret: &[u8; 32], msg: &WireMsg) -> Result<(), String> {
    let cipher = AesGcm::new(secret)?;
    let plain = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    let mut nonce = [0u8; NONCE_LEN];
    random_bytes(&mut nonce)?;
    let sealed = cipher.seal(&nonce, &plain, AAD)?;
    let total = NONCE_LEN + sealed.len();
    let mut out = Vec::with_capacity(5 + total);
    out.push(FRAME_ENCRYPTED);
    out.extend_from_slice(&(total as u32).to_be_bytes());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    stream.write_all(&out).map_err(|e| format!("write encrypted: {e}"))?;
    stream.flush().map_err(|e| e.to_string())
}

pub fn run_accept_loop(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    file_port: u16,
    store: Arc<Mutex<PhoneStore>>,
    store_path: std::path::PathBuf,
    pairing: Arc<Mutex<Option<PairSession>>>,
    active: Arc<Mutex<Option<ActiveSession>>>,
    tx: EventSender,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, addr)) => {
                let ip = match addr {
                    SocketAddr::V4(v4) => v4.ip().to_string(),
                    SocketAddr::V6(v6) => v6.ip().to_string(),
                };
                let (st, sp, pr, act, ev, sc) = (
                    store.clone(),
                    store_path.clone(),
                    pairing.clone(),
                    active.clone(),
                    tx.clone(),
                    stop.clone(),
                );
                crate::net::spawn("phone-peer", move || {
                    handle_peer(stream, ip, file_port, sc, st, sp, pr, act, ev);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                log::debug(&format!("phone control accept: {e}"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_peer(
    mut stream: TcpStream,
    ip: String,
    pc_file_port: u16,
    stop: Arc<AtomicBool>,
    store: Arc<Mutex<PhoneStore>>,
    store_path: std::path::PathBuf,
    pairing: Arc<Mutex<Option<PairSession>>>,
    active: Arc<Mutex<Option<ActiveSession>>>,
    tx: EventSender,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok((FRAME_HANDSHAKE, body)) = read_frame(&mut stream) else { return };
    let Ok(first) = serde_json::from_slice::<WireMsg>(&body) else { return };

    let Some((device, phone_file_port, secret)) = authenticate(first, &ip, pc_file_port, &mut stream, &store, &store_path, &pairing) else {
        return;
    };
    let Ok(cipher) = AesGcm::new(&secret) else { return };

    let Ok(writer_stream) = stream.try_clone() else { return };
    let session = ActiveSession {
        device: device.clone(),
        caps: device.caps,
        ip,
        file_port: phone_file_port,
        writer: Arc::new(Mutex::new(writer_stream)),
        secret,
    };
    *active.lock().unwrap() = Some(session);
    tx.send(AppEvent::Phone(PhoneNews::Connected(device.clone())));

    let _ = stream.set_read_timeout(Some(Duration::from_secs(45)));
    while !stop.load(Ordering::Relaxed) {
        match read_frame(&mut stream) {
            Ok((FRAME_ENCRYPTED, payload)) if payload.len() >= NONCE_LEN => {
                let mut nonce = [0u8; NONCE_LEN];
                nonce.copy_from_slice(&payload[..NONCE_LEN]);
                let Ok(plain) = cipher.open(&nonce, &payload[NONCE_LEN..], AAD) else { break };
                let Ok(msg) = serde_json::from_slice::<WireMsg>(&plain) else { continue };
                if let WireMsg::Ping { ts } = &msg {
                    if let Ok(mut w) = active.lock().unwrap().as_ref().map(|a| a.writer.lock()).transpose()
                        && let Some(ref mut ws) = w
                    {
                        let _ = write_encrypted(ws, &secret, &WireMsg::Pong { ts: *ts });
                    }
                    continue;
                }
                tx.send(AppEvent::Phone(PhoneNews::Wire(msg)));
            }
            Ok(_) => break,
            Err(e) if matches!(e.as_str(), s if s.contains("TimedOut") || s.contains("WouldBlock")) => continue,
            Err(_) => break,
        }
    }

    let mut cur = active.lock().unwrap();
    if cur.as_ref().is_some_and(|a| a.device.id == device.id) {
        *cur = None;
        tx.send(AppEvent::Phone(PhoneNews::Disconnected(device.id)));
    }
}

fn authenticate(
    msg: WireMsg,
    ip: &str,
    pc_file_port: u16,
    stream: &mut TcpStream,
    store: &Mutex<PhoneStore>,
    store_path: &std::path::PathBuf,
    pairing: &Mutex<Option<PairSession>>,
) -> Option<(PairedDevice, u16, [u8; 32])> {
    match msg {
        WireMsg::PairRequest { device_id, device_name, os, caps, file_port, proof_hex } => {
            let mut lock = pairing.lock().ok()?;
            let ps = lock.as_mut()?;
            let expected = hmac_sha256(&ps.secret, format!("PAIR:{device_id}").as_bytes());
            let supplied = hex_decode(&proof_hex)?;
            if !ct_eq(&supplied, &expected) {
                return None;
            }
            let pin = ps.pin_for(&device_id);
            ps.pin = Some(pin.clone());
            let ack_proof = hex_encode(&hmac_sha256(&ps.secret, format!("ACK:{}:{}", ps.pc_id, pin).as_bytes()));
            let accept = WireMsg::PairAccept {
                pc_id: ps.pc_id.clone(),
                pc_name: ps.pc_name.clone(),
                pin,
                proof_hex: ack_proof,
            };
            write_handshake(stream, &accept).ok()?;
            let dev = PairedDevice {
                id: device_id,
                name: device_name,
                os,
                secret_hex: hex_encode(&ps.secret),
                last_ip: ip.into(),
                paired_at_ms: now_epoch_ms(),
                caps,
            };
            let secret = ps.secret;
            *lock = None;
            drop(lock);
            let mut st = store.lock().ok()?;
            st.upsert(dev.clone());
            st.save(store_path);
            Some((dev, file_port, secret))
        }
        WireMsg::Hello { device_id, device_name, os, caps, file_port, nonce_hex, proof_hex } => {
            let mut st = store.lock().ok()?;
            let existing = st.get(&device_id)?.clone();
            let secret = existing.secret()?;
            let expected = hmac_sha256(&secret, format!("HELLO:{device_id}:{nonce_hex}").as_bytes());
            let supplied = hex_decode(&proof_hex)?;
            if !ct_eq(&supplied, &expected) {
                return None;
            }
            let pc_id = st.pc_id.clone();
            let updated = PairedDevice { name: device_name, os, last_ip: ip.into(), caps, ..existing };
            st.upsert(updated.clone());
            st.save(store_path);
            drop(st);
            let ack = WireMsg::HelloAck { pc_id, pc_name: super::discovery::pc_name(), file_port: pc_file_port };
            write_handshake(stream, &ack).ok()?;
            Some((updated, file_port, secret))
        }
        _ => None,
    }
}

fn now_epoch_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
