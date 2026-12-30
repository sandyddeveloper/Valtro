//! OS-neutral handles and key codes used to decouple `valtro-core` from Win32/AppKit/Wayland.

/// Opaque native window handle (`HWND` on Windows, `NSWindow*` on macOS, surface ID on Linux).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct WindowHandle(pub usize);

/// Opaque decoded image handle (`ID2D1Bitmap1` on Windows, `wgpu::Texture` on macOS/Linux).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageHandle(pub u64);

/// Opaque vector/SVG handle (`ID2D1SvgDocument` on Windows, `resvg` tree/texture on macOS/Linux).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SvgHandle(pub u64);

/// Platform-neutral keyboard key codes for panels, shortcuts, and text fields.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyCode {
    Backspace,
    Enter,
    Escape,
    Tab,
    Space,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Char(char),
    Other(u32),
}

/// Platform-neutral HTTP client abstraction for weather, markets, feeds, and updates.
pub trait HttpClient: Send + Sync {
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String>;
}
