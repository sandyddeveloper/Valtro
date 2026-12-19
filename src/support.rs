//! Graceful capability detection for optional Windows hardware and OS features.

/// Represents whether a hardware or Windows feature is supported on the host PC.
#[derive(Clone, Debug, PartialEq)]
pub enum Support<T> {
    Available(T),
    Unsupported(String),
}

impl<T> Support<T> {
    /// Returns the inner value if the capability is available.
    pub fn ok(self) -> Option<T> {
        match self {
            Support::Available(value) => Some(value),
            Support::Unsupported(_) => None,
        }
    }

    /// Returns true if the capability is available.
    pub fn is_available(&self) -> bool {
        matches!(self, Support::Available(_))
    }
}

/// Encapsulates guarded Windows API execution with automatic fallback reporting.
pub struct FeatureGuard;

impl FeatureGuard {
    /// Runs a fallible OS operation, converting errors into `Support::Unsupported`.
    pub fn evaluate<T>(operation: impl FnOnce() -> windows::core::Result<T>) -> Support<T> {
        match operation() {
            Ok(value) => Support::Available(value),
            Err(err) => {
                crate::log::debug(&format!("unsupported: {:#010x} {}", err.code().0, err.message()));
                Support::Unsupported(crate::i18n::tr("Not supported on this Windows build").into())
            }
        }
    }
}

/// Executes an OS capability check and maps failures to `Support::Unsupported`.
pub fn guard<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Support<T> {
    FeatureGuard::evaluate(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::E_NOTIMPL;

    #[test]
    fn guard_maps_error_to_unsupported_with_message() {
        let result: Support<u8> = guard(|| Err(windows::core::Error::from_hresult(E_NOTIMPL)));
        assert_eq!(result, Support::Unsupported("Not supported on this Windows build".into()));
        assert!(!result.is_available());
        let ok = guard(|| Ok(5u8));
        assert!(ok.is_available());
        assert_eq!(ok, Support::Available(5));
    }
}
