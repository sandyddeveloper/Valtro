//! Keyboard navigation logic for the centered Half-Circle Radial Wheel:
//! Arrow keys cycle sectors, `1`–`9` jump directly, `Enter`/`Space` toggle modal,
//! and `Esc` closes the modal first, then the wheel.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelKeyAction {
    None,
    Focus(usize),
    Toggle(usize),
    Escape,
}

/// Pure mapper from a Win32 virtual key code to a wheel navigation action.
pub fn handle_key(vk: u16, count: usize, current: Option<usize>) -> WheelKeyAction {
    if vk == VK_ESCAPE.0 {
        return WheelKeyAction::Escape;
    }
    if count == 0 {
        return WheelKeyAction::None;
    }
    // Number keys '1'..'9' select widget directly by 1-based slot index.
    if (b'1' as u16..=b'9' as u16).contains(&vk) {
        let idx = (vk - b'1' as u16) as usize;
        if idx < count {
            return WheelKeyAction::Focus(idx);
        }
        return WheelKeyAction::None;
    }
    if vk == VK_RIGHT.0 || vk == VK_DOWN.0 {
        let next = match current {
            Some(i) => (i + 1) % count,
            None => 0,
        };
        return WheelKeyAction::Focus(next);
    }
    if vk == VK_LEFT.0 || vk == VK_UP.0 {
        let prev = match current {
            Some(i) => (i + count - 1) % count,
            None => count - 1,
        };
        return WheelKeyAction::Focus(prev);
    }
    if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
        return WheelKeyAction::Toggle(current.unwrap_or(0).min(count - 1));
    }
    WheelKeyAction::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_keys_wrap_arrows_jump_numbers_and_escape() {
        assert_eq!(handle_key(VK_RIGHT.0, 5, None), WheelKeyAction::Focus(0));
        assert_eq!(handle_key(VK_RIGHT.0, 5, Some(4)), WheelKeyAction::Focus(0));
        assert_eq!(handle_key(VK_LEFT.0, 5, Some(0)), WheelKeyAction::Focus(4));
        assert_eq!(handle_key(VK_DOWN.0, 5, Some(1)), WheelKeyAction::Focus(2));
        assert_eq!(handle_key(VK_UP.0, 5, None), WheelKeyAction::Focus(4));
        assert_eq!(handle_key(b'3' as u16, 5, None), WheelKeyAction::Focus(2));
        assert_eq!(handle_key(b'9' as u16, 5, None), WheelKeyAction::None);
        assert_eq!(handle_key(VK_RETURN.0, 5, Some(2)), WheelKeyAction::Toggle(2));
        assert_eq!(handle_key(VK_SPACE.0, 5, None), WheelKeyAction::Toggle(0));
        assert_eq!(handle_key(VK_ESCAPE.0, 5, Some(2)), WheelKeyAction::Escape);
        assert_eq!(handle_key(VK_RIGHT.0, 0, None), WheelKeyAction::None);
    }
}
