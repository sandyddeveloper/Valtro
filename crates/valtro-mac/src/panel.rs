//! Floating non-activating `NSPanel` island geometry, bitmap presenter, and macOS screen placement.

use valtro_core::geometry::{RectF, SizeClass};

/// Computes the macOS top-center island frame in Cocoa screen coordinates (origin bottom-left).
pub fn top_pill_frame(screen: RectF, size: SizeClass, top_offset: f32) -> RectF {
    let (w, h) = match size {
        SizeClass::Slim => (124.0, 4.0),
        SizeClass::Idle => (156.0, 30.0),
        SizeClass::Collapsed => (220.0, 32.0),
        SizeClass::Music => (280.0, 32.0),
        SizeClass::Level => (240.0, 40.0),
        SizeClass::Popup => (340.0, 56.0),
        SizeClass::Expanded => (620.0, 260.0),
    };
    let x = screen.x + (screen.w - w) / 2.0;
    let y = screen.y + screen.h - top_offset - h;
    RectF { x, y, w, h }
}

#[cfg(target_os = "macos")]
pub mod appkit {
    use std::cell::RefCell;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSBackingStoreType, NSBitmapImageRep, NSColor, NSEvent, NSImage, NSImageScaling,
        NSImageView, NSPanel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSTimer};
    use valtro_core::geometry::{RectF, SizeClass};
    use valtro_gfx::Canvas;

    use crate::ui::{MacAction, MacIslandState, MacTab};

    pub struct MacIslandWindow {
        mtm: MainThreadMarker,
        panel: Retained<NSPanel>,
        blur: Retained<NSVisualEffectView>,
        image_view: Retained<NSImageView>,
        state: RefCell<MacIslandState>,
        overlays: RefCell<crate::overlays::appkit::MacOverlays>,
        was_down: RefCell<bool>,
        tick_count: RefCell<u32>,
    }

    impl MacIslandWindow {
        pub fn new(mtm: MainThreadMarker) -> std::rc::Rc<Self> {
            let screen = Self::screen_rect(mtm);
            let f = super::top_pill_frame(screen, SizeClass::Idle, 8.0);
            let rect = NSRect::new(NSPoint::new(f.x as f64, f.y as f64), NSSize::new(f.w as f64, f.h as f64));
            let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
            let panel = unsafe {
                NSPanel::initWithContentRect_styleMask_backing_defer(mtm.alloc(), rect, style, NSBackingStoreType::Buffered, false)
            };
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(true);
            panel.setLevel(101);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );

            let local_rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(f.w as f64, f.h as f64));
            let blur = NSVisualEffectView::initWithFrame(mtm.alloc(), local_rect);
            blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
            blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            blur.setState(NSVisualEffectState::Active);
            blur.setWantsLayer(true);
            if let Some(layer) = blur.layer() {
                layer.setCornerRadius((f.h / 2.0) as f64);
                layer.setMasksToBounds(true);
            }

            let image_view = NSImageView::initWithFrame(mtm.alloc(), local_rect);
            image_view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            blur.addSubview(&image_view);
            panel.setContentView(Some(&blur));
            panel.orderFrontRegardless();

            let host = std::rc::Rc::new(Self {
                mtm,
                panel,
                blur,
                image_view,
                state: RefCell::new(MacIslandState::default()),
                overlays: RefCell::new(crate::overlays::appkit::MacOverlays::default()),
                was_down: RefCell::new(false),
                tick_count: RefCell::new(0),
            });
            host.redraw();

            let key_weak = std::rc::Rc::downgrade(&host);
            let key_block = RcBlock::new(move |ev: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
                if let Some(h) = key_weak.upgrade() {
                    let event = unsafe { ev.as_ref() };
                    if h.handle_key_event(event) {
                        return std::ptr::null_mut();
                    }
                }
                ev.as_ptr()
            });
            unsafe {
                let _ = NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                    objc2_app_kit::NSEventMask::KeyDown,
                    &key_block,
                );
            }

            let weak = std::rc::Rc::downgrade(&host);
            let block = RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
                if let Some(h) = weak.upgrade() {
                    h.on_tick();
                }
            });
            unsafe {
                let _ = NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.05, true, &block);
            }
            host
        }

        fn screen_rect(mtm: MainThreadMarker) -> RectF {
            NSScreen::mainScreen(mtm)
                .map(|s| {
                    let r = s.frame();
                    RectF { x: r.origin.x as f32, y: r.origin.y as f32, w: r.size.width as f32, h: r.size.height as f32 }
                })
                .unwrap_or(RectF { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 })
        }

        fn on_tick(&self) {
            let mut ticks = self.tick_count.borrow_mut();
            *ticks = ticks.wrapping_add(1);
            let t = *ticks;
            drop(ticks);

            if t % 20 == 1 {
                let mut st = self.state.borrow_mut();
                st.widgets.tick_1s();
                st.ambient.tick_1s();
                st.track = crate::media::poll_now_playing();
                if let Some((vol, muted)) = crate::audio::get_output_volume() {
                    st.volume = vol;
                    st.muted = muted;
                }
                if let Some(clip) = crate::clipboard::read_system_clipboard() {
                    st.clipboard.push(clip);
                }
                if t == 1 || t % 1200 == 1 {
                    if st.weather.is_none() { st.weather = crate::weather::fetch_weather(); }
                    if st.quotes.is_empty() { st.quotes = crate::markets::fetch_quotes(); }
                }
                if st.size == SizeClass::Expanded || st.settings.wheel_enabled {
                    st.vitals = crate::vitals::poll_vitals();
                    st.widgets.disk_summary = crate::widgets::poll_disk_root();
                    if st.tab == MacTab::Radios || st.settings.wheel_enabled {
                        st.radios = crate::radios::poll_radios();
                    }
                    if st.tab == MacTab::Tasks {
                        st.procs = crate::tasks::poll_top_processes(6);
                    }
                }
            }

            let mouse = NSEvent::mouseLocation();
            let frame = self.panel.frame();
            let inside = mouse.x >= frame.origin.x
                && mouse.x <= frame.origin.x + frame.size.width
                && mouse.y >= frame.origin.y
                && mouse.y <= frame.origin.y + frame.size.height;
            let down = NSEvent::pressedMouseButtons() & 1 != 0;
            let mut prev_down = self.was_down.borrow_mut();
            let clicked = *prev_down && !down;
            *prev_down = down;
            drop(prev_down);

            let mut dirty = t % 20 == 1;
            if inside && self.state.borrow().size != SizeClass::Expanded && self.state.borrow().settings.hover_to_open {
                self.state.borrow_mut().size = SizeClass::Expanded;
                dirty = true;
            }
            if clicked {
                if inside {
                    let lx = (mouse.x - frame.origin.x) as f32;
                    let ly = (frame.origin.y + frame.size.height - mouse.y) as f32;
                    let act = self.state.borrow().hit_test(lx, ly);
                    if let Some(a) = act {
                        self.handle_action(a);
                        dirty = true;
                    }
                } else if self.state.borrow().size == SizeClass::Expanded {
                    self.state.borrow_mut().size = SizeClass::Idle;
                    dirty = true;
                }
            }
            if dirty {
                self.redraw();
            }
        }

        fn handle_key_event(&self, ev: &NSEvent) -> bool {
            let mut st = self.state.borrow_mut();
            if !st.wants_keyboard() {
                return false;
            }
            let kc = ev.keyCode();
            let handled = match kc {
                51 => st.on_backspace(),
                53 => { st.search_open = false; st.size = SizeClass::Idle; true }
                36 => {
                    if st.tab == MacTab::Search {
                        if let Some(item) = crate::palette::filter_commands(&st.palette_query).first().copied() {
                            crate::actions::dispatch(&mut st, MacAction::RunPalette(item.cmd));
                        }
                    } else if st.search_open {
                        crate::actions::dispatch(&mut st, MacAction::ToggleSearch);
                    }
                    true
                }
                _ => ev.characters().map(|s| s.to_string()).and_then(|s| s.chars().next()).is_some_and(|ch| st.on_char(ch)),
            };
            drop(st);
            if handled { self.redraw(); }
            handled
        }

        fn handle_action(&self, action: MacAction) {
            let mut st = self.state.borrow_mut();
            crate::actions::dispatch(&mut st, action);
            if st.wants_keyboard() {
                self.panel.makeKeyAndOrderFront(None);
            }
        }

        fn redraw(&self) {
            let mut st = self.state.borrow_mut();
            let size = st.target_size();
            let f = super::top_pill_frame(Self::screen_rect(self.mtm), size, 8.0);
            let rect = NSRect::new(NSPoint::new(f.x as f64, f.y as f64), NSSize::new(f.w as f64, f.h as f64));
            let local = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(f.w as f64, f.h as f64));
            self.panel.setFrame_display(rect, true);
            self.blur.setFrame(local);
            self.image_view.setFrame(local);
            if let Some(layer) = self.blur.layer() {
                let rad = if size == SizeClass::Expanded { 24.0 } else { f.h / 2.0 };
                layer.setCornerRadius(rad as f64);
            }

            let Some(mut canvas) = Canvas::new(f.w, f.h, 2.0) else { return };
            st.render(&mut canvas, f.w, f.h);
            let (pw, ph) = canvas.size_px();
            let mut planes = [std::ptr::null_mut()];
            let rep = unsafe {
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    self.mtm.alloc(),
                    planes.as_mut_ptr(),
                    pw as isize,
                    ph as isize,
                    8,
                    4,
                    true,
                    false,
                    objc2_app_kit::NSCalibratedRGBColorSpace,
                    (pw * 4) as isize,
                    32,
                )
            };
            if let Some(rep) = rep {
                unsafe {
                    std::ptr::copy_nonoverlapping(canvas.pixels().as_ptr(), rep.bitmapData(), canvas.pixels().len());
                }
                let img = NSImage::initWithSize(self.mtm.alloc(), local.size);
                img.addRepresentation(&rep);
                self.image_view.setImage(Some(&img));
            }
            let fmt = if st.settings.use_24h { "%H:%M" } else { "%I:%M" };
            let clock = chrono::Local::now().format(fmt).to_string();
            self.overlays.borrow_mut().sync(self.mtm, Self::screen_rect(self.mtm), &st, &clock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_pill_frame_centers_horizontally_near_top_of_cocoa_screen() {
        let screen = RectF { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
        let r = top_pill_frame(screen, SizeClass::Idle, 8.0);
        assert_eq!(r, RectF { x: 642.0, y: 862.0, w: 156.0, h: 30.0 });
    }
}
