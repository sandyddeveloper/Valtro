//! Persistent alarm lifecycle for Timer & Reminder alerts until explicitly turned off or snoozed.

use crate::events::AppEvent;
use crate::layout::SizeClass;
use crate::panels::{Ctx, PanelId};
use crate::popups::{PopupClick, PopupKind};
use crate::sound::{self, AlertSource};
use crate::ui::hit::Action;
use crate::widgets::panel::WidgetAction;

use super::App;

impl App {
    pub(super) fn handle_popup_click(&mut self, click: PopupClick) -> (bool, bool) {
        let mut close_now = true;
        let mut alarm_handled = false;
        match click {
            PopupClick::OpenApp(id) => { crate::taskbar::pins::launch_app(&id); }
            PopupClick::OpenPhone => {
                self.select_tab(PanelId::Phone);
                self.expand();
                close_now = false;
            }
            PopupClick::OpenWidgets => {
                self.select_tab(PanelId::Widgets);
                self.expand();
                close_now = false;
            }
            PopupClick::OpenCalendar => {
                self.select_tab(PanelId::Calendar);
                self.expand();
                close_now = false;
            }
            PopupClick::OpenFile(path) => crate::phone::bt_bridge::open_local_file(&path),
            PopupClick::AnswerCall => {
                crate::phone::call_cmd(crate::phone::protocol::CallActionCmd::Answer, None);
            }
            PopupClick::DeclineCall => {
                crate::phone::call_cmd(crate::phone::protocol::CallActionCmd::Decline, None);
            }
            PopupClick::StopTimer => {
                self.stop_timer_alarm();
                alarm_handled = true;
            }
            PopupClick::DismissReminder(what) => {
                self.dismiss_reminder_alarm(&what);
                alarm_handled = true;
            }
            PopupClick::SnoozeReminder(what) => {
                self.snooze_reminder_alarm(&what, 5);
                alarm_handled = true;
            }
            PopupClick::Dismiss => {}
        }
        (close_now, alarm_handled)
    }

    pub(super) fn check_charge_alert(&mut self) {
        let bat = crate::controls::system::battery();
        if let Some(pct) = self.sources.charge_alert.check(self.cfg.current.popups.charge_alert, bat) {
            let s = &self.cfg.current.sounds;
            sound::play_once(&s.reminder_tone, &s.reminder_custom, s.volume);
            self.push_popup(PopupKind::ChargeLimit { pct });
        }
    }

    pub(super) fn has_active_alarm(&self) -> bool {
        self.alarm_timer.is_some() || !self.alarm_reminders.is_empty() || sound::any_ringing()
    }

    pub(super) fn track_alarm_popup(&mut self, k: &PopupKind) {
        match k {
            PopupKind::Timer { minutes } if sound::is_ringing(AlertSource::Timer) => {
                self.alarm_timer = Some(*minutes);
            }
            PopupKind::Reminder { what, when } if sound::is_ringing(AlertSource::Reminder) => {
                if !self.alarm_reminders.iter().any(|(w, t)| w == what && t == when) {
                    self.alarm_reminders.push((what.clone(), when.clone()));
                }
            }
            _ => {}
        }
    }

    pub(super) fn next_ringing_popup(&self) -> Option<PopupKind> {
        if let Some((what, when)) = self.alarm_reminders.first() {
            return Some(PopupKind::Reminder { what: what.clone(), when: when.clone() });
        }
        self.alarm_timer.map(|minutes| PopupKind::Timer { minutes })
    }

    pub(super) fn stop_timer_alarm(&mut self) {
        self.alarm_timer = None;
        sound::stop_alarm(AlertSource::Timer);
        let hwnd = self.tx.hwnd();
        if let Some(p) = self.panels.iter_mut().find(|p| p.id() == PanelId::Widgets) {
            let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
            p.on_action(&Action::Widget(WidgetAction::Stop), &mut ctx);
        }
        self.purge_popups(|k| matches!(k, PopupKind::Timer { .. }));
    }

    pub(super) fn dismiss_reminder_alarm(&mut self, what: &str) {
        self.alarm_reminders.retain(|(w, _)| w != what);
        self.purge_popups(|k| matches!(k, PopupKind::Reminder { what: w, .. } if w == what));
        if self.alarm_reminders.is_empty() {
            sound::stop_alarm(AlertSource::Reminder);
            if let Some(p) = self.panels.iter_mut().find(|p| p.id() == PanelId::Calendar) {
                let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd: self.tx.hwnd(), dev: &self.dev };
                p.on_open(&mut ctx);
            }
        }
    }

    pub(super) fn snooze_reminder_alarm(&mut self, what: &str, minutes: u32) {
        let ev = AppEvent::SnoozeReminder { what: what.to_string(), minutes };
        self.route_to_panels(&ev);
        let file = crate::config::data_dir().join("todos.json");
        if crate::todo::remind::snooze_matching(&file, what, i64::from(minutes), crate::calendar::remind::now()) {
            self.on_event(AppEvent::TodoChanged);
        }
        self.dismiss_reminder_alarm(what);
    }

    pub(super) fn stop_all_alarms(&mut self) {
        self.alarm_timer = None;
        self.alarm_reminders.clear();
        sound::stop_all();
        let hwnd = self.tx.hwnd();
        if let Some(p) = self.panels.iter_mut().find(|p| p.id() == PanelId::Widgets) {
            let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
            p.on_action(&Action::Widget(WidgetAction::Stop), &mut ctx);
        }
        self.purge_popups(|k| matches!(k, PopupKind::Timer { .. } | PopupKind::Reminder { .. }));
        self.sync_after_alarm_change();
    }

    pub(super) fn on_widget_stop(&mut self) {
        self.alarm_timer = None;
        sound::stop_alarm(AlertSource::Timer);
        self.purge_popups(|k| matches!(k, PopupKind::Timer { .. }));
        self.sync_after_alarm_change();
    }

    pub(super) fn sync_after_alarm_change(&mut self) {
        if self.has_active_alarm() {
            if self.size.is_popup() {
                if self.popups.current(Self::now_ms()).is_none()
                    && let Some(next) = self.next_ringing_popup()
                {
                    let dur = self.cfg.current.popups.duration_ms as u64;
                    self.popups.push(next, Self::now_ms(), dur);
                }
                self.show_current_popup();
            } else {
                self.refresh_rest();
                self.redraw();
            }
            return;
        }
        if self.size.is_popup() {
            if self.popups.current(Self::now_ms()).is_some() {
                self.show_current_popup();
            } else {
                self.close_popup();
            }
        }
        self.on_foreground();
        self.refresh_rest();
        if self.size == SizeClass::Expanded {
            self.redraw();
        }
    }

    fn purge_popups(&mut self, mut pred: impl FnMut(&PopupKind) -> bool) {
        self.popups.remove_where(Self::now_ms(), &mut pred);
        self.waiting.retain(|k| !pred(k));
    }
}

#[cfg(test)]
mod tests {
    use super::super::popups_flow::{is_alarm_popup, popup_clickable, popup_holds_buttons};
    use crate::popups::PopupKind;

    #[test]
    fn alarm_popups_are_clickable_and_pause_hover_expand() {
        let timer = PopupKind::Timer { minutes: 5 };
        let rem = PopupKind::Reminder { what: "Call".into(), when: "Now".into() };
        assert!(is_alarm_popup(&timer) && is_alarm_popup(&rem));
        assert!(popup_clickable(Some(&timer)) && popup_clickable(Some(&rem)) && !popup_clickable(Some(&PopupKind::Caps(true))));
        assert!(popup_holds_buttons(Some(&timer)) && popup_holds_buttons(Some(&rem)));
    }
}
