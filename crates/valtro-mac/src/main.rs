//! Valtro macOS entrypoint.

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let mtm = MainThreadMarker::new().expect("Valtro macOS must start on main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let _island = valtro_mac::panel::appkit::MacIslandWindow::new(mtm);
    app.run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("valtro-mac is a macOS binary; build and run on macOS (`cargo run -p valtro-mac`).");
}
