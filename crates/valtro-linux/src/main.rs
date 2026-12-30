//! Valtro Linux entrypoint (`winit` + `softbuffer` on Wayland / X11).

#[cfg(target_os = "linux")]
fn main() {
    use std::num::NonZeroU32;
    use std::rc::Rc;
    use valtro_core::geometry::SizeClass;
    use valtro_gfx::Canvas;
    use valtro_linux::ui::{LinuxAction, LinuxIslandState};
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::{ElementState, MouseButton, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowAttributes, WindowLevel};

    struct App {
        win: Option<Rc<Window>>,
        surf: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
        st: LinuxIslandState,
        cursor: (f32, f32),
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.win.is_some() { return; }
            let attrs = WindowAttributes::default()
                .with_title("Valtro")
                .with_decorations(false)
                .with_transparent(true)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_inner_size(LogicalSize::new(160.0, 32.0));
            if let Ok(w) = event_loop.create_window(attrs) {
                let rc = Rc::new(w);
                if let Ok(ctx) = softbuffer::Context::new(rc.clone()) {
                    self.surf = softbuffer::Surface::new(&ctx, rc.clone()).ok();
                }
                self.win = Some(rc);
            }
        }

        fn window_event(&mut self, _el: &ActiveEventLoop, _id: winit::window::WindowId, event: WindowEvent) {
            let Some(win) = self.win.as_ref() else { return };
            match event {
                WindowEvent::CursorMoved { position, .. } => {
                    let s = win.scale_factor() as f32;
                    self.cursor = (position.x as f32 / s, position.y as f32 / s);
                }
                WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                    if let Some(act) = self.st.hit_test(self.cursor.0, self.cursor.1) {
                        match act {
                            LinuxAction::Expand => {
                                self.st.size = SizeClass::Expanded;
                                let _ = win.request_inner_size(LogicalSize::new(580.0, 250.0));
                            }
                            LinuxAction::Collapse => {
                                self.st.size = SizeClass::Idle;
                                let _ = win.request_inner_size(LogicalSize::new(160.0, 32.0));
                            }
                            LinuxAction::SelectTab(t) => self.st.tab = t,
                            LinuxAction::PlayPause => valtro_linux::media::player_cmd(&["play-pause"]),
                            LinuxAction::Prev => valtro_linux::media::player_cmd(&["previous"]),
                            LinuxAction::Next => valtro_linux::media::player_cmd(&["next"]),
                            LinuxAction::Shuffle => valtro_linux::media::player_cmd(&["shuffle", "toggle"]),
                            LinuxAction::Loop => valtro_linux::media::player_cmd(&["loop", "Playlist"]),
                            LinuxAction::OpenSpotify => valtro_linux::media::open_spotify_search(""),
                            LinuxAction::RunCmd(c) => valtro_linux::palette::run_system_cmd(c),
                            LinuxAction::VolDown => { self.st.volume = (self.st.volume - 0.1).max(0.0); valtro_linux::audio::set_volume(self.st.volume); }
                            LinuxAction::VolUp => { self.st.volume = (self.st.volume + 0.1).min(1.0); valtro_linux::audio::set_volume(self.st.volume); }
                            LinuxAction::ToggleMute => valtro_linux::audio::toggle_mute(),
                            LinuxAction::Toggle24h => self.st.settings.use_24h = !self.st.settings.use_24h,
                            LinuxAction::ToggleHover => self.st.settings.hover_to_open = !self.st.settings.hover_to_open,
                            LinuxAction::ToggleAutostart => {
                                self.st.settings.autostart = !self.st.settings.autostart;
                                if self.st.settings.autostart { let _ = valtro_linux::launch::install_autostart(); }
                            }
                        }
                        win.request_redraw();
                    }
                }
                WindowEvent::RedrawRequested => {
                    let phys = win.inner_size();
                    let s = win.scale_factor() as f32;
                    if let (Some(surf), Some(w), Some(h)) = (self.surf.as_mut(), NonZeroU32::new(phys.width), NonZeroU32::new(phys.height)) {
                        let _ = surf.resize(w, h);
                        if let Some(mut canvas) = Canvas::new(phys.width as f32 / s, phys.height as f32 / s, s) {
                            self.st.render(&mut canvas, phys.width as f32 / s, phys.height as f32 / s);
                            if let Ok(mut buf) = surf.buffer_mut() {
                                for (dst, px) in buf.iter_mut().zip(canvas.pixels().chunks_exact(4)) {
                                    *dst = ((px[3] as u32) << 24) | ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
                                }
                                let _ = buf.present();
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let el = EventLoop::new().expect("Linux event loop");
    let mut app = App { win: None, surf: None, st: LinuxIslandState::default(), cursor: (0.0, 0.0) };
    let _ = el.run_app(&mut app);
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("valtro-linux is a Linux binary; build and run on Linux (`cargo run -p valtro-linux`).");
}
