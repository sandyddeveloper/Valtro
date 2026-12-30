//! Cross-thread `AppEvent` message bus delivered to the UI thread via `PostMessageW`.

use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_EVENT: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;
pub const WM_APP_TRAY: u32 = WM_APP + 3;
pub const WM_APP_ANIM_DONE: u32 = WM_APP + 4;
pub const WM_APP_FOREGROUND: u32 = WM_APP + 5;
pub const WM_APP_TASKS: u32 = WM_APP + 7;
pub const WM_APP_NUMBER: u32 = WM_APP + 8;
pub const WM_APP_PREVIEW: u32 = WM_APP + 9;
pub const WM_APP_PICKER: u32 = WM_APP + 10;
pub const WM_APP_QUIT: u32 = WM_APP + 11;
pub const WM_APP_APPBAR: u32 = WM_APP + 12;
pub const WM_APP_PINS: u32 = WM_APP + 13;
pub const WM_APP_NET: u32 = WM_APP + 14;
pub const WM_APP_FRAME: u32 = WM_APP + 15;

/// Strongly typed background-to-UI event variants.
#[derive(Debug)]
pub enum AppEvent {
    ConfigChanged,
    WorkArea,
    ConfigError(crate::config::ConfigError),
    Volume { level: f32, muted: bool, popup: bool },
    MicMuted(bool),
    Privacy(crate::controls::privacy::PrivacySnapshot),
    CapsLock(bool),
    Brightness(u8),
    #[allow(dead_code)]
    BluetoothConnected { name: String, battery: Option<u8> },
    #[allow(dead_code)]
    BluetoothDisconnected { name: String },
    WifiChanged { name: String, connected: bool },
    AudioDeviceChanged,
    Media(Option<crate::music::MediaSnapshot>),
    Lyrics { key: (String, String), lines: Vec<crate::music::lyrics::LyricLine> },
    Weather {
        place: String,
        answer: Result<crate::widgets::weather::Report, crate::widgets::weather::Trouble>,
    },
    TimerEnded(u64),
    FocusLogged { day: i64, ms: u64 },
    ReminderDue,
    SnoozeReminder { what: String, minutes: u32 },
    CalendarsChanged,
    EventSoon { what: String, at: i64 },
    Wallpaper(crate::wallpaper::News),
    WallpaperColours,
    DailyWallpaper,
    TaskSample(crate::task_manager::sampler::SystemSample),
    VitalsSample(crate::vitals::VitalsSample),
    DownloadHud(Option<crate::tools::transfers::TransferHud>),
    NetPing(crate::network::ping::PingResult),
    PublicIp(Option<crate::network::sys::PublicIpInfo>),
    NetNotice(String),
    Markets(crate::network::markets::MarketsSnapshot),
    BtGrid(Vec<crate::controls::bt_grid::BtPeripheral>),
    BtGridNotice(String),
    DevPorts(Vec<crate::dev::ports::ListeningPort>),
    GitHubCi(crate::dev::github_ci::CiSnapshot),
    PickedColor(u8, u8, u8),
    EyeView(crate::widgets::eyecare::EyeCareView),
    EyeAction(crate::widgets::eyecare::EyeAction),
    ClipboardChanged,
    Notifications(Vec<crate::notifications::store::NotifItem>),
    NotificationAccess(bool),
    AppIcon { aumid: String, size: (u32, u32), pixels: Vec<u8> },
    Controls(crate::controls::service::ControlsState),
    Phone(crate::phone::PhoneNews),
    Run(crate::window::tray::TrayCommand),
    OpenControls,
    Search(crate::search::News),
    Preview(crate::preview::News),
    Tool(crate::tools::News),
    Shelf(crate::shelf::News),
    DockDrop { files: Vec<String>, phone: bool },
    Screenshot { whole: bool },
    SidebarMerged,
    TodoChanged,
    TodoReminderDue,
    NotesChanged,
    CloseIsland,
    OpenTab(crate::panels::PanelId),
    ShowWhatsNew,
    ReleaseNotes(crate::update::changelog::ReleaseEntry),
    Update(crate::update::Status),
    Identity(crate::setup::identity::Outcome),
    TrayChanged,
}

/// Cloneable, thread-safe dispatcher delivering `AppEvent`s onto the UI window queue.
#[derive(Clone)]
pub struct EventSender {
    tx: Sender<AppEvent>,
    hwnd: isize,
}

impl EventSender {
    pub fn new(hwnd: HWND) -> (EventSender, Receiver<AppEvent>) {
        let (tx, rx) = channel();
        (EventSender { tx, hwnd: hwnd.0 as isize }, rx)
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    pub fn send(&self, event: AppEvent) {
        if self.tx.send(event).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd()), WM_APP_EVENT, WPARAM(0), LPARAM(0));
            }
        }
    }
}
