//! OS event sources feeding transient island popups (audio, input/brightness, Bluetooth, Wi-Fi).

pub mod audio;
pub mod input;
pub mod power_alert;
pub mod radio;

pub use audio::AudioWatch;
pub use input::{
    brightness_from_broadcast, caps_lock_from_raw_input, register_brightness, register_caps_lock,
    unregister_brightness, unregister_caps_lock,
};
pub use power_alert::ChargeAlertWatch;
pub use radio::{BluetoothWatch, WifiWatch};
