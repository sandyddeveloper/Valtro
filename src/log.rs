//! Debug logging to the Windows debugger output (`DebugView`). Never writes to disk.

use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::HSTRING;

/// Encapsulates structured debug output emission for the application.
pub struct DebugLogger;

impl DebugLogger {
    /// Emits a formatted diagnostic message prefixed with `[pixelperch]`.
    pub fn write(message: &str) {
        unsafe {
            OutputDebugStringW(&HSTRING::from(format!("[pixelperch] {message}\n")));
        }
    }
}

/// Logs a diagnostic message to the attached Windows debugger.
pub fn debug(msg: &str) {
    DebugLogger::write(msg);
}
