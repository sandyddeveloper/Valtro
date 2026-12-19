//! Quick Spacebar file preview for Explorer and the desktop.

pub mod content;
#[cfg(test)]
mod content_tests;
mod draw;
pub mod handler;
#[cfg(test)]
mod handler_tests;
pub mod keys;
pub mod selection;
pub mod window;
#[cfg(test)]
mod window_tests;

use std::sync::mpsc::{Sender, channel};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, KillTimer, SetTimer};

use crate::config::Theme;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::render::device::RenderDevice;
use crate::ui::painter::TextCache;
use content::Loaded;
use keys::Keys;
use window::{Hit, PreviewWindow};

const FOLLOW_MS: u32 = 150;

#[derive(Debug)]
pub struct News {
    session: u64,
    file: Option<Box<Loaded>>,
    went: bool,
}

struct Ask {
    session: u64,
    explorer: isize,
    shown: Option<String>,
    go: Option<String>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Toggle = 1,
    Close = 2,
    Open = 3,
    Wheel = 4,
    Click = 5,
    Twice = 6,
}

impl Signal {
    pub fn from_id(id: usize) -> Option<Signal> {
        [Signal::Toggle, Signal::Close, Signal::Open, Signal::Wheel, Signal::Click, Signal::Twice].into_iter().find(|s| *s as usize == id)
    }
}

pub struct Preview {
    tx: EventSender,
    timer: usize,
    ask: Sender<Ask>,
    _keys: Option<Keys>,
    explorer: Option<isize>,
    session: u64,
    waiting: bool,
    window: Option<PreviewWindow>,
    text: TextCache,
    trail: Vec<String>,
    clicked: Option<String>,
}

impl Preview {
    pub fn start(tx: EventSender, timer: usize) -> Preview {
        let (ask, asked) = channel::<Ask>();
        let answer = tx.clone();
        let spawned = std::thread::Builder::new().name("preview".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            while let Ok(mut a) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    a = newer;
                }
                let went = a.go.is_some();
                let file = match a.go {
                    Some(p) => Some(Box::new(content::load(&p))),
                    None => {
                        let path = selection::selected(HWND(a.explorer as *mut _));
                        path.filter(|p| a.shown.as_ref() != Some(p)).map(|p| Box::new(content::load(&p)))
                    }
                };
                answer.send(AppEvent::Preview(News { session: a.session, file, went }));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("preview thread failed: {e}"));
        }
        let keys = Keys::start(tx.hwnd()).inspect_err(|e| log::debug(e)).ok();
        Preview {
            tx,
            timer,
            ask,
            _keys: keys,
            explorer: None,
            session: 0,
            waiting: false,
            window: None,
            text: TextCache::default(),
            trail: Vec::new(),
            clicked: None,
        }
    }

    pub fn on_signal(&mut self, s: Signal, lp: LPARAM, dev: &RenderDevice, theme: &Theme) {
        match s {
            Signal::Toggle if self.explorer.is_some() => self.close(),
            Signal::Toggle => self.open(),
            Signal::Close => self.close(),
            Signal::Open => {
                let path = self.window.as_ref().map(|w| w.file().path.clone());
                self.close();
                if let Some(p) = path {
                    crate::taskbar::pins::launch(&p);
                }
            }
            Signal::Wheel => {
                if let Some(w) = &mut self.window {
                    w.scroll(lp.0 as i32, dev, &self.text, theme);
                }
            }
            Signal::Click => self.click(lp.0),
            Signal::Twice => {
                if let Some(p) = self.clicked.take() {
                    self.close();
                    crate::taskbar::pins::launch(&p);
                }
            }
        }
    }

    fn click(&mut self, lp: isize) {
        let Some(w) = &self.window else { return };
        self.clicked = None;
        let go = match w.hit(lp) {
            Some(Hit::Item(i)) => {
                let Some(p) = w.item_path(i) else { return };
                self.trail.push(w.file().path.clone());
                self.clicked = Some(p.clone());
                p
            }
            Some(Hit::Back) => match self.trail.pop() {
                Some(p) => p,
                None => return,
            },
            None => return,
        };
        self.go(go);
    }

    fn go(&mut self, path: String) {
        let Some(explorer) = self.explorer else { return };
        self.session += 1;
        self.waiting = true;
        if self.ask.send(Ask { session: self.session, explorer, shown: None, go: Some(path) }).is_err() {
            self.close();
        }
    }

    fn open(&mut self) {
        let explorer = unsafe { GetForegroundWindow() };
        if !keys::shows_files(explorer) {
            return;
        }
        self.explorer = Some(explorer.0 as isize);
        self.session += 1;
        self.look();
        unsafe {
            SetTimer(Some(self.tx.hwnd()), self.timer, FOLLOW_MS, None);
        }
    }

    fn look(&mut self) {
        let Some(explorer) = self.explorer else { return };
        self.waiting = true;
        let shown = self.trail.first().cloned().or_else(|| self.window.as_ref().map(|w| w.file().path.clone()));
        if self.ask.send(Ask { session: self.session, explorer, shown, go: None }).is_err() {
            self.close();
        }
    }

    fn close(&mut self) {
        keys::set_open(false);
        self.window = None;
        self.trail.clear();
        self.clicked = None;
        self.explorer = None;
        self.waiting = false;
        self.session += 1;
        unsafe {
            let _ = KillTimer(Some(self.tx.hwnd()), self.timer);
        }
    }

    pub fn on_timer(&mut self) {
        if self.explorer != Some(unsafe { GetForegroundWindow() }.0 as isize) {
            self.close();
        } else if !self.waiting {
            self.look();
        }
    }

    pub fn on_news(&mut self, n: News, dev: &RenderDevice, theme: &Theme) {
        if n.session != self.session || self.explorer.is_none() {
            return;
        }
        self.waiting = false;
        if !n.went && n.file.is_some() {
            self.trail.clear();
            self.clicked = None;
        }
        let Some(file) = n.file else {
            if self.window.is_none() {
                self.close();
            }
            return;
        };
        let explorer = HWND(self.explorer.unwrap_or_default() as *mut _);
        let back = !self.trail.is_empty();
        let shown = match &mut self.window {
            Some(w) => w.show(*file, back, explorer, dev, &self.text, theme),
            None => PreviewWindow::open(*file, explorer, self.tx.hwnd(), dev, &self.text, theme).map(|w| self.window = Some(w)),
        };
        match shown {
            Ok(()) => keys::set_open(true),
            Err(e) => {
                log::debug(&format!("preview failed: {e}"));
                self.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_come_back_from_their_numbers() {
        for s in [Signal::Toggle, Signal::Close, Signal::Open, Signal::Wheel, Signal::Click, Signal::Twice] {
            assert_eq!(Signal::from_id(s as usize), Some(s));
        }
        assert_eq!(Signal::from_id(0), None);
    }
}
