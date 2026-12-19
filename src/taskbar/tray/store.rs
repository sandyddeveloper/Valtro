//! The icons apps have added, kept by Windows' own rules.

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

pub use super::parse::TrayId;
use super::parse::{NIF_ICON, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, NIS_HIDDEN, TrayMsg};

/// One icon in the notification area. `I` is its picture.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayIcon<I> {
    pub id: TrayId,
    pub hwnd: u32,
    pub uid: u32,
    /// The message the app wants its clicks as.
    pub callback: u32,
    pub icon: Option<I>,
    pub tip: String,
    pub hidden: bool,
    pub version: u32,
    /// The app's program (its window's process).
    pub exe: String,
}

/// Every icon, in the order they were added.
#[derive(Debug)]
pub struct TrayStore<I> {
    icons: Vec<TrayIcon<I>>,
    /// Those taken from Windows' taskbar that their apps haven't added yet.
    adopted: Vec<TrayId>,
}

impl<I> Default for TrayStore<I> {
    fn default() -> Self {
        TrayStore { icons: Vec::new(), adopted: Vec::new() }
    }
}

impl<I: Clone> TrayStore<I> {
    /// Applies one message: (whether Windows would accept it, whether what
    /// the bar shows changed).
    pub fn apply(&mut self, m: &TrayMsg, icon: Option<I>, exe: &str) -> (bool, bool) {
        let id = m.id();
        let at = self.icons.iter().position(|t| t.id == id);
        match (m.op, at) {
            (NIM_ADD, None) => {
                let blank = TrayIcon {
                    id,
                    hwnd: m.hwnd,
                    uid: m.uid,
                    callback: 0,
                    icon: None,
                    tip: String::new(),
                    hidden: false,
                    version: 0,
                    exe: exe.to_string(),
                };
                self.icons.push(updated(blank, m, icon));
                (true, true)
            }
            (NIM_ADD, Some(i)) if self.adopted.contains(&id) => {
                self.adopted.retain(|a| *a != id);
                // Its version was a guess; the app says it next, if it has one.
                self.icons[i] = TrayIcon { version: 0, ..updated(self.icons[i].clone(), m, icon) };
                (true, true)
            }
            (NIM_MODIFY, Some(i)) => {
                self.icons[i] = updated(self.icons[i].clone(), m, icon);
                (true, true)
            }
            (NIM_DELETE, Some(i)) => {
                self.icons.remove(i);
                self.adopted.retain(|a| *a != id);
                (true, true)
            }
            (NIM_SETFOCUS, _) => (true, false),
            (NIM_SETVERSION, Some(i)) => {
                self.icons[i] = TrayIcon { version: m.version, ..self.icons[i].clone() };
                (true, false)
            }
            _ => (false, false),
        }
    }

    pub fn icons(&self) -> &[TrayIcon<I>] {
        &self.icons
    }

    /// Adds an icon Windows' taskbar already held, unless its app has sent
    /// it meanwhile; whether it was added.
    pub fn adopt(&mut self, icon: TrayIcon<I>) -> bool {
        if self.icons.iter().any(|t| t.id == icon.id) {
            return false;
        }
        self.adopted.push(icon.id);
        self.icons.push(icon);
        true
    }

    /// Adopted icons whose app hasn't said where their clicks go.
    pub fn silent(&self) -> Vec<TrayId> {
        self.icons.iter().filter(|t| t.callback == 0 && self.adopted.contains(&t.id)).map(|t| t.id).collect()
    }

    /// The icons taken from Windows' taskbar that their apps haven't added
    /// since: (id, window, uid).
    pub fn adopted(&self) -> Vec<(TrayId, u32, u32)> {
        self.icons.iter().filter(|t| self.adopted.contains(&t.id)).map(|t| (t.id, t.hwnd, t.uid)).collect()
    }

    /// Drops those of `ids` that are still only taken from Windows' taskbar,
    /// once it let go of them (Explorer removes its own icons, Bluetooth's
    /// say, without telling us); whether there were any.
    pub fn drop_adopted(&mut self, ids: &[TrayId]) -> bool {
        let gone = |t: &TrayIcon<I>| ids.contains(&t.id) && self.adopted.contains(&t.id);
        let before = self.icons.len();
        let kept: Vec<TrayIcon<I>> = self.icons.iter().filter(|t| !gone(t)).cloned().collect();
        self.icons = kept;
        self.adopted.retain(|a| !ids.contains(a));
        self.icons.len() != before
    }

    /// Drops the icons whose window isn't `alive`; whether there were any.
    pub fn remove_dead(&mut self, alive: impl Fn(u32) -> bool) -> bool {
        let dead: Vec<u32> = self.icons.iter().map(|t| t.hwnd).filter(|h| !alive(*h)).collect();
        dead.into_iter().fold(false, |any, h| self.remove_window(h) || any)
    }

    /// Drops the icons of a window that is gone; whether there were any.
    pub fn remove_window(&mut self, hwnd: u32) -> bool {
        let before = self.icons.len();
        self.icons.retain(|t| t.hwnd != hwnd);
        self.adopted.retain(|a| self.icons.iter().any(|t| t.id == *a));
        self.icons.len() != before
    }
}

/// `t` with the fields `m` carries (each only under its flag).
fn updated<I>(t: TrayIcon<I>, m: &TrayMsg, icon: Option<I>) -> TrayIcon<I> {
    let has = |f: u32| m.flags & f != 0;
    TrayIcon {
        // A GUID icon may move to another window.
        hwnd: if m.guid.is_some() && m.hwnd != 0 { m.hwnd } else { t.hwnd },
        callback: if has(NIF_MESSAGE) { m.callback } else { t.callback },
        icon: if has(NIF_ICON) { icon } else { t.icon },
        tip: if has(NIF_TIP) { m.tip.clone() } else { t.tip },
        hidden: if has(NIF_STATE) && m.state_mask & NIS_HIDDEN != 0 { m.state & NIS_HIDDEN != 0 } else { t.hidden },
        ..t
    }
}
