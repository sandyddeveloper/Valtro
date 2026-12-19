//! `TaskList`: groups running windows and pins into ordered dock buttons.

use std::time::Instant;

use super::{Group, KEEP_PLACE, PinKeys, TaskWindow, pin_key, pin_of, window_key};

/// The running windows and pins, grouped into buttons.
#[derive(Default)]
pub struct TaskList {
    pins: Vec<PinKeys>,
    /// Task windows in the order they arrived.
    windows: Vec<TaskWindow>,
    flashing: Vec<isize>,
    active: Option<isize>,
    /// The order the person gave unpinned apps (group keys); the rest
    /// follow as they arrive.
    order: Vec<String>,
    /// Unpinned apps in the order they first showed: an app keeps its
    /// place while it has a window, whichever of them closes.
    arrived: Vec<String>,
    /// Apps whose last window went, and when; they keep their place a moment.
    gone: Vec<(String, Instant)>,
    groups: Vec<Group>,
}

impl TaskList {
    pub fn new() -> TaskList {
        TaskList::default()
    }

    pub fn set_pins(&mut self, pins: Vec<PinKeys>) {
        self.pins = pins;
        self.rebuild();
    }

    /// Adds or updates a window; whether anything changed.
    pub fn upsert(&mut self, w: TaskWindow) -> bool {
        match self.windows.iter().position(|x| x.hwnd == w.hwnd) {
            Some(i) if self.windows[i] == w => return false,
            Some(i) => {
                let (old, new) = (window_key(&self.windows[i]), window_key(&w));
                self.windows[i] = w;
                self.rename(&old, &new);
            }
            None => self.windows.push(w),
        }
        self.rebuild();
        true
    }

    /// An app's id came (or changed) after its window did: its place goes
    /// with it, unless another window still goes by the old one.
    fn rename(&mut self, old: &str, new: &str) {
        if old == new || self.windows.iter().any(|w| window_key(w) == old) {
            return;
        }
        for list in [&mut self.order, &mut self.arrived] {
            if !list.iter().any(|k| k == new)
                && let Some(k) = list.iter_mut().find(|k| *k == old)
            {
                *k = new.to_string();
            }
        }
    }

    /// Forgets the places of apps gone longer than `KEEP_PLACE` by `now`.
    pub fn forget_gone(&mut self, now: Instant) {
        let (gone, kept): (Vec<_>, Vec<_>) = self.gone.drain(..).partition(|(_, at)| now.duration_since(*at) > KEEP_PLACE);
        self.gone = kept;
        self.arrived.retain(|k| !gone.iter().any(|(g, _)| g == k));
    }

    pub fn remove(&mut self, hwnd: isize) -> bool {
        let before = self.windows.len();
        self.windows.retain(|w| w.hwnd != hwnd);
        if self.windows.len() == before {
            return false;
        }
        self.flashing.retain(|h| *h != hwnd);
        if self.active == Some(hwnd) {
            self.active = None;
        }
        self.rebuild();
        true
    }

    /// The foreground window changed; activating a window ends its flashing.
    pub fn set_active(&mut self, hwnd: Option<isize>) -> bool {
        let mut changed = self.active != hwnd;
        self.active = hwnd;
        if let Some(h) = hwnd
            && self.flashing.contains(&h)
        {
            self.flashing.retain(|x| *x != h);
            self.mark_flashing();
            changed = true;
        }
        changed
    }

    pub fn flash(&mut self, hwnd: isize) -> bool {
        if self.flashing.contains(&hwnd) || !self.windows.iter().any(|w| w.hwnd == hwnd) {
            return false;
        }
        self.flashing.push(hwnd);
        self.mark_flashing();
        true
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Every task window.
    pub fn handles(&self) -> impl Iterator<Item = isize> + '_ {
        self.windows.iter().map(|w| w.hwnd)
    }

    /// Compared with the windows that have a button by now: those to add, and
    /// those to take away.
    pub fn differences(&self, now: &[isize]) -> (Vec<isize>, Vec<isize>) {
        let come = now.iter().copied().filter(|h| self.window(*h).is_none()).collect();
        let gone = self.handles().filter(|h| !now.contains(h)).collect();
        (come, gone)
    }

    pub fn window(&self, hwnd: isize) -> Option<&TaskWindow> {
        self.windows.iter().find(|w| w.hwnd == hwnd)
    }

    pub fn active(&self) -> Option<isize> {
        self.active
    }

    /// Puts the unpinned app `key` where `target` is, which makes way.
    pub fn move_group(&mut self, key: &str, target: &str) {
        let keys: Vec<String> = self.groups.iter().filter(|g| g.pin.is_none()).map(|g| g.key.clone()).collect();
        let at = |k: &str| keys.iter().position(|x| x == k);
        if let (Some(from), Some(to)) = (at(key), at(target)) {
            self.order = crate::taskbar::drag::moved(&keys, from, to);
            self.rebuild();
        }
    }

    /// The index of the group holding `hwnd`.
    pub fn group_of(&self, hwnd: isize) -> Option<usize> {
        self.groups.iter().position(|g| g.windows.contains(&hwnd))
    }

    fn rebuild(&mut self) {
        let mut groups: Vec<Group> = self
            .pins
            .iter()
            .enumerate()
            .map(|(i, p)| Group { key: pin_key(i, p), pin: Some(i), windows: Vec::new(), flashing: false })
            .collect();
        for w in &self.windows {
            if let Some(i) = pin_of(w, &self.pins) {
                groups[i].windows.push(w.hwnd);
                continue;
            }
            let key = window_key(w);
            match groups.iter_mut().find(|g| g.pin.is_none() && g.key == key) {
                Some(g) => g.windows.push(w.hwnd),
                None => groups.push(Group { key, pin: None, windows: vec![w.hwnd], flashing: false }),
            }
        }
        self.note_arrivals(&groups);
        let place = |list: &[String], g: &Group| list.iter().position(|k| *k == g.key).unwrap_or(usize::MAX);
        groups.sort_by_key(|g| g.pin.map_or((1, place(&self.order, g), place(&self.arrived, g)), |p| (0, p, 0)));
        self.groups = groups;
        self.mark_flashing();
    }

    /// Keeps `arrived` up to date with the unpinned apps in `groups`.
    fn note_arrivals(&mut self, groups: &[Group]) {
        let now = Instant::now();
        self.forget_gone(now);
        let here = |k: &String| groups.iter().any(|g| g.pin.is_none() && g.key == *k);
        self.gone.retain(|(k, _)| !here(k));
        for k in &self.arrived {
            if !here(k) && !self.gone.iter().any(|(g, _)| g == k) {
                self.gone.push((k.clone(), now));
            }
        }
        for g in groups.iter().filter(|g| g.pin.is_none()) {
            if !self.arrived.contains(&g.key) {
                self.arrived.push(g.key.clone());
            }
        }
    }

    fn mark_flashing(&mut self) {
        for g in &mut self.groups {
            g.flashing = g.windows.iter().any(|h| self.flashing.contains(h));
        }
    }
}
