//! Secondary floating macOS `NSPanel` overlays: Radial Widget Wheel, Glass Dock, and Sticky Note.

#[cfg(target_os = "macos")]
pub mod appkit {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSBackingStoreType, NSBitmapImageRep, NSColor, NSImage, NSImageScaling, NSImageView,
        NSPanel, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use valtro_core::geometry::RectF;
    use valtro_gfx::Canvas;

    struct FloatingSurface {
        mtm: MainThreadMarker,
        panel: Retained<NSPanel>,
        blur: Retained<NSVisualEffectView>,
        image_view: Retained<NSImageView>,
    }

    impl FloatingSurface {
        fn new(mtm: MainThreadMarker, rect_f: RectF, radius: f32) -> Self {
            let rect = NSRect::new(NSPoint::new(rect_f.x as f64, rect_f.y as f64), NSSize::new(rect_f.w as f64, rect_f.h as f64));
            let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
            let panel = unsafe {
                NSPanel::initWithContentRect_styleMask_backing_defer(mtm.alloc(), rect, style, NSBackingStoreType::Buffered, false)
            };
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(true);
            panel.setLevel(100);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary,
            );
            let local = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(rect_f.w as f64, rect_f.h as f64));
            let blur = NSVisualEffectView::initWithFrame(mtm.alloc(), local);
            blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
            blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            blur.setState(NSVisualEffectState::Active);
            blur.setWantsLayer(true);
            if let Some(layer) = blur.layer() {
                layer.setCornerRadius(radius as f64);
                layer.setMasksToBounds(true);
            }
            let image_view = NSImageView::initWithFrame(mtm.alloc(), local);
            image_view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            blur.addSubview(&image_view);
            panel.setContentView(Some(&blur));
            panel.orderFrontRegardless();
            Self { mtm, panel, blur, image_view }
        }

        fn present(&self, rect_f: RectF, radius: f32, canvas: &Canvas) {
            let rect = NSRect::new(NSPoint::new(rect_f.x as f64, rect_f.y as f64), NSSize::new(rect_f.w as f64, rect_f.h as f64));
            let local = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(rect_f.w as f64, rect_f.h as f64));
            self.panel.setFrame_display(rect, true);
            self.blur.setFrame(local);
            self.image_view.setFrame(local);
            if let Some(layer) = self.blur.layer() {
                layer.setCornerRadius(radius as f64);
            }
            let (pw, ph) = canvas.size_px();
            let mut planes = [std::ptr::null_mut()];
            let rep = unsafe {
                NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                    self.mtm.alloc(), planes.as_mut_ptr(), pw as isize, ph as isize, 8, 4, true, false,
                    objc2_app_kit::NSCalibratedRGBColorSpace, (pw * 4) as isize, 32,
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
        }
    }

    #[derive(Default)]
    pub struct MacOverlays {
        wheel: Option<FloatingSurface>,
        dock: Option<FloatingSurface>,
        sticky: Option<FloatingSurface>,
    }

    impl MacOverlays {
        pub fn sync(&mut self, mtm: MainThreadMarker, screen: RectF, st: &crate::ui::MacIslandState, clock: &str) {
            if st.settings.wheel_enabled {
                let r = RectF { x: screen.x + (screen.w - crate::wheel::WHEEL_W) / 2.0, y: screen.y + screen.h - crate::wheel::WHEEL_H - 48.0, w: crate::wheel::WHEEL_W, h: crate::wheel::WHEEL_H };
                let surf = self.wheel.get_or_insert_with(|| FloatingSurface::new(mtm, r, 26.0));
                if let Some(mut c) = Canvas::new(r.w, r.h, 2.0) {
                    let batt = st.vitals.battery_pct.map_or("--".into(), |p| format!("{p}%"));
                    let wx = st.weather.as_ref().map_or("--".into(), |w| format!("{:.0}°C", w.temp_c));
                    let gold = st.quotes.first().map_or("--".into(), |q| q.price.clone());
                    let sectors = [
                        ("Battery", batt),
                        ("Gold", gold),
                        ("Weather", wx),
                        ("Wi-Fi", st.radios.wifi_ssid.clone()),
                        ("Eye", st.ambient.eyecare_label()),
                        ("RAM", format!("{:.1}G", st.vitals.mem_used_gb)),
                    ];
                    crate::wheel::draw_wheel(&mut c, &sectors, clock);
                    surf.present(r, 26.0, &c);
                }
            } else if let Some(s) = self.wheel.take() {
                s.panel.close();
            }

            if st.settings.dock_enabled {
                let apps = crate::dock::running_app_names(8);
                let r = crate::dock::dock_frame(screen, apps.len());
                let surf = self.dock.get_or_insert_with(|| FloatingSurface::new(mtm, r, r.h / 2.0));
                if let Some(mut c) = Canvas::new(r.w, r.h, 2.0) {
                    crate::dock::draw_dock(&mut c, r.w, &apps, clock);
                    surf.present(r, r.h / 2.0, &c);
                }
            } else if let Some(s) = self.dock.take() {
                s.panel.close();
            }

            if st.settings.sticky_enabled && let Some(note) = st.notes.iter().find(|n| n.pinned) {
                let r = RectF { x: screen.x + screen.w - crate::sticky::STICKY_W - 20.0, y: screen.y + screen.h - crate::sticky::STICKY_H - 60.0, w: crate::sticky::STICKY_W, h: crate::sticky::STICKY_H };
                let surf = self.sticky.get_or_insert_with(|| FloatingSurface::new(mtm, r, 18.0));
                if let Some(mut c) = Canvas::new(r.w, r.h, 2.0) {
                    crate::sticky::draw_sticky(&mut c, note);
                    surf.present(r, 18.0, &c);
                }
            } else if let Some(s) = self.sticky.take() {
                s.panel.close();
            }
        }
    }
}
