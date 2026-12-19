//! Trusted phone credentials store (`data/phones.json`) and QR pairing session builder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::crypto::{confirmation_pin, hex_decode, hex_encode, random_bytes};
use super::protocol::{MobileOs, PhoneCaps};
use super::qr::QrMatrix;
use crate::kept;

/// Persistent trusted mobile device entry stored in `data/phones.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub os: MobileOs,
    pub secret_hex: String,
    pub last_ip: String,
    pub paired_at_ms: i64,
    #[serde(default)]
    pub caps: PhoneCaps,
}

impl PairedDevice {
    pub fn secret(&self) -> Option<[u8; 32]> {
        let raw = hex_decode(&self.secret_hex)?;
        raw.try_into().ok()
    }
}

/// On-disk store holding paired phones and this PC's stable identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneStore {
    pub pc_id: String,
    pub devices: Vec<PairedDevice>,
}

impl PhoneStore {
    pub fn load(path: &PathBuf) -> Self {
        let mut s: Self = kept::load(path);
        if s.pc_id.is_empty() {
            let mut rnd = [0u8; 16];
            let _ = random_bytes(&mut rnd);
            s.pc_id = format!("pc-{}", hex_encode(&rnd[..8]));
            let _ = kept::save(path, &s);
        }
        s
    }

    pub fn save(&self, path: &PathBuf) {
        let _ = kept::save(path, self);
    }

    pub fn get(&self, id: &str) -> Option<&PairedDevice> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn upsert(&mut self, dev: PairedDevice) {
        if let Some(slot) = self.devices.iter_mut().find(|d| d.id == dev.id) {
            *slot = dev;
        } else {
            self.devices.insert(0, dev);
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != id);
        self.devices.len() != before
    }
}

/// Ephemeral one-time pairing session shown in QR / PIN UI.
#[derive(Clone, Debug)]
pub struct PairSession {
    pub pc_id: String,
    pub pc_name: String,
    pub ip: String,
    pub port: u16,
    pub file_port: u16,
    pub secret: [u8; 32],
    pub pin: Option<String>,
    pub qr: Option<QrMatrix>,
}

impl PairSession {
    pub fn create(pc_id: String, pc_name: String, ip: String, port: u16, file_port: u16) -> Self {
        let mut secret = [0u8; 32];
        let _ = random_bytes(&mut secret);
        let uri = pair_uri(&pc_id, &pc_name, &ip, port, file_port, &secret);
        let qr = QrMatrix::encode(uri.as_bytes());
        Self { pc_id, pc_name, ip, port, file_port, secret, pin: None, qr }
    }

    pub fn uri(&self) -> String {
        pair_uri(&self.pc_id, &self.pc_name, &self.ip, self.port, self.file_port, &self.secret)
    }

    pub fn pin_for(&self, phone_id: &str) -> String {
        confirmation_pin(&self.secret, &self.pc_id, phone_id)
    }
}

pub fn pair_uri(pc_id: &str, pc_name: &str, ip: &str, port: u16, file_port: u16, secret: &[u8; 32]) -> String {
    let clean_name: String = pc_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(20)
        .collect();
    let sec = hex_encode(secret);
    format!("perch://pair?v=1&ip={ip}&p={port}&fp={file_port}&id={pc_id}&n={clean_name}&s={sec}")
}
