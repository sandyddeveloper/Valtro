//! Versioned JSON wire protocol & telemetry models shared between Windows, Android, and iOS.

use serde::{Deserialize, Serialize};

/// Mobile platform advertised at handshake time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobileOs {
    #[default]
    Android,
    Ios,
}

impl MobileOs {
    pub fn label(self) -> &'static str {
        match self {
            MobileOs::Android => "Android",
            MobileOs::Ios => "iOS",
        }
    }
}

/// Feature capabilities advertised by the mobile companion at handshake time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneCaps {
    pub notifications: bool,
    pub inline_reply: bool,
    pub file_share: bool,
    pub file_browse: bool,
    pub call_ctrl: bool,
    pub media_ctrl: bool,
    pub screen_mirror: bool,
}

/// Current mobile cellular / Wi-Fi call status mirrored onto the Dynamic Island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallPhase {
    #[default]
    Idle,
    Ringing,
    Dialing,
    Active,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileCall {
    pub id: String,
    pub caller: String,
    pub number: String,
    pub phase: CallPhase,
    pub started_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MobileNotif {
    pub id: String,
    pub app: String,
    pub package: String,
    pub title: String,
    pub body: String,
    pub time_ms: i64,
    pub can_reply: bool,
}

impl Default for MobileNotif {
    fn default() -> Self {
        Self { id: String::new(), app: String::new(), package: String::new(), title: String::new(), body: String::new(), time_ms: 0, can_reply: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowseScope {
    #[default]
    Recent,
    Downloads,
    Photos,
    Documents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteEntry {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    pub mime: String,
    pub modified_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallActionCmd {
    Answer,
    Decline,
    HangUp,
    ToggleMute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCmd {
    PlayPause,
    Next,
    Prev,
    VolUp,
    VolDown,
    ToggleDnd,
    FindPhone,
    Lock,
}

/// Encrypted envelope payload sent over TCP (`:41821`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WireMsg {
    PairRequest {
        device_id: String,
        device_name: String,
        os: MobileOs,
        caps: PhoneCaps,
        file_port: u16,
        proof_hex: String,
    },
    PairAccept {
        pc_id: String,
        pc_name: String,
        pin: String,
        proof_hex: String,
    },
    Hello {
        device_id: String,
        device_name: String,
        os: MobileOs,
        caps: PhoneCaps,
        file_port: u16,
        nonce_hex: String,
        proof_hex: String,
    },
    HelloAck {
        pc_id: String,
        pc_name: String,
        file_port: u16,
    },
    Telemetry {
        battery: u8,
        charging: bool,
        wifi_name: String,
        rssi_dbm: i16,
        dnd: bool,
        media_title: String,
        media_playing: bool,
    },
    Notif(MobileNotif),
    NotifRemoved {
        id: String,
    },
    NotifReply {
        id: String,
        text: String,
    },
    NotifDismiss {
        id: String,
    },
    CallState(MobileCall),
    CallCmd {
        action: CallActionCmd,
        number: Option<String>,
    },
    Dial {
        number: String,
    },
    RemoteCmd {
        cmd: DeviceCmd,
    },
    OpenUrl {
        url: String,
    },
    ClipboardPush {
        text: String,
    },
    BrowseReq {
        scope: BrowseScope,
        #[serde(default)]
        folder_id: Option<String>,
    },
    BrowseResp {
        scope: BrowseScope,
        #[serde(default)]
        folder_id: Option<String>,
        #[serde(default)]
        path_label: String,
        entries: Vec<RemoteEntry>,
    },
    PullFile {
        remote_id: String,
        name: String,
        size: u64,
        token: String,
        open_after: bool,
    },
    FileOffer {
        name: String,
        size: u64,
        sha256_hex: String,
        token: String,
        auto_open: bool,
    },
    Ping {
        ts: u64,
    },
    Pong {
        ts: u64,
    },
}
