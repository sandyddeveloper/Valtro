//! Pure monitor- and content-space rectangles (`RectI` in px, `RectF` in DIPs).

/// Integer screen-space rectangle in physical pixels (right/bottom exclusive).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn union(&self, other: &RectI) -> RectI {
        RectI {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Float rectangle in DIPs relative to the island content origin.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inset(&self, d: f32) -> RectF {
        RectF {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }

    /// Centers a `px_w x px_h` bitmap at 1:1 device pixels snapped to whole pixels.
    pub fn centred_pixels(&self, px_w: u32, px_h: u32, scale: f32) -> RectF {
        let (w, h) = (px_w as f32 / scale, px_h as f32 / scale);
        let snap = |v: f32| (v * scale).round() / scale;
        RectF {
            x: snap(self.x + (self.w - w) / 2.0),
            y: snap(self.y + (self.h - h) / 2.0),
            w,
            h,
        }
    }
}

/// Active size state of the Dynamic Island.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SizeClass {
    Slim,
    Idle,
    Collapsed,
    Music,
    Level,
    Popup,
    Expanded,
}

impl SizeClass {
    pub const ALL: [SizeClass; 7] = [
        SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed, SizeClass::Music,
        SizeClass::Level, SizeClass::Popup, SizeClass::Expanded,
    ];

    pub fn is_popup(self) -> bool {
        matches!(self, SizeClass::Level | SizeClass::Popup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_i_and_f_basics_work() {
        let r = RectI { left: 10, top: 20, right: 110, bottom: 70 };
        assert_eq!(r.width(), 100);
        assert_eq!(r.height(), 50);
        assert!(r.contains(10, 20));
        assert!(!r.contains(110, 70));

        let f = RectF { x: 0.0, y: 0.0, w: 20.0, h: 10.0 }.inset(2.0);
        assert_eq!(f, RectF { x: 2.0, y: 2.0, w: 16.0, h: 6.0 });
        assert!(f.contains(5.0, 5.0));
    }
}
