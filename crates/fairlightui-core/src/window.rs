//! The pixels of a window, kept apart from a scene's own.
//!
//! Three kinds of pixel meet in a host, and each has its own types:
//!
//! - **Scene pixels**, [`Point`](crate::geom::Point), [`Size`] and
//!   [`Rect`](crate::geom::Rect) in [`crate::geom`]:
//!   what a document's `px` means, what layout solves in, and what a display
//!   list, its semantics and the router's hit tests are in. Everything in
//!   core that is not this module.
//! - **Device pixels**, [`DevicePoint`], [`DeviceSize`] and [`DeviceRect`]:
//!   the window's physical pixels, which a swapchain is sized in and every
//!   platform's pointer events arrive in. A [`Fit`](crate::fit::Fit) maps
//!   scene pixels to these.
//! - **Logical pixels**, [`LogicalPoint`], [`LogicalSize`] and
//!   [`LogicalRect`]: the window system's scaled pixels, CSS pixels on the
//!   web, dp on Android. What a host lays its own furniture out in, so it is
//!   the same size on any display.
//!
//! A [`ScaleFactor`] is the only way between device and logical pixels, and
//! a `Fit` the only way between scene and device pixels. A scene laid out to
//! fill a window is laid out one scene pixel to one logical pixel, which
//! [`LogicalSize::as_scene`] says where it is done. A bare `f32` length is
//! still a length in whatever its name says; these types are for the
//! positions, sizes and rectangles that travel between functions.

use crate::geom::Size;

/// Device pixels per logical pixel: the window system's scale factor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScaleFactor(pub f32);

impl ScaleFactor {
    pub const ONE: ScaleFactor = ScaleFactor(1.0);

    pub fn get(self) -> f32 {
        self.0
    }
}

macro_rules! space {
    ($what:literal, $point:ident, $size:ident, $rect:ident) => {
        #[doc = concat!("A point in ", $what, " pixels.")]
        #[derive(Clone, Copy, PartialEq, Debug, Default)]
        pub struct $point {
            pub x: f32,
            pub y: f32,
        }

        impl $point {
            pub const ZERO: $point = $point { x: 0.0, y: 0.0 };

            pub const fn new(x: f32, y: f32) -> Self {
                $point { x, y }
            }

            /// The point `dx` right of and `dy` below this one.
            pub fn offset(self, dx: f32, dy: f32) -> Self {
                $point { x: self.x + dx, y: self.y + dy }
            }

            /// How far this is right of and below `from`.
            pub fn since(self, from: $point) -> (f32, f32) {
                (self.x - from.x, self.y - from.y)
            }
        }

        #[doc = concat!("A width and height in ", $what, " pixels.")]
        #[derive(Clone, Copy, PartialEq, Debug, Default)]
        pub struct $size {
            pub w: f32,
            pub h: f32,
        }

        impl $size {
            pub const fn new(w: f32, h: f32) -> Self {
                $size { w, h }
            }

            /// Whole pixels, at least one each way, for sizing a texture or
            /// a window.
            pub fn whole(self) -> (u32, u32) {
                (self.w.round().max(1.0) as u32, self.h.round().max(1.0) as u32)
            }

            pub fn from_whole((w, h): (u32, u32)) -> Self {
                $size { w: w as f32, h: h as f32 }
            }
        }

        #[doc = concat!("An axis-aligned rectangle in ", $what, " pixels.")]
        #[derive(Clone, Copy, PartialEq, Debug, Default)]
        pub struct $rect {
            pub x: f32,
            pub y: f32,
            pub w: f32,
            pub h: f32,
        }

        impl $rect {
            pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
                $rect { x, y, w, h }
            }

            pub fn from_size(size: $size) -> Self {
                $rect { x: 0.0, y: 0.0, w: size.w, h: size.h }
            }

            pub fn origin(&self) -> $point {
                $point { x: self.x, y: self.y }
            }

            pub fn size(&self) -> $size {
                $size { w: self.w, h: self.h }
            }

            pub fn max_x(&self) -> f32 {
                self.x + self.w
            }

            pub fn max_y(&self) -> f32 {
                self.y + self.h
            }

            /// Whether `p` is inside, its far edges excluded.
            pub fn contains(&self, p: $point) -> bool {
                p.x >= self.x && p.x < self.max_x() && p.y >= self.y && p.y < self.max_y()
            }
        }
    };
}

space!("device", DevicePoint, DeviceSize, DeviceRect);
space!("logical", LogicalPoint, LogicalSize, LogicalRect);

impl LogicalPoint {
    pub fn to_device(self, s: ScaleFactor) -> DevicePoint {
        DevicePoint::new(self.x * s.0, self.y * s.0)
    }
}

impl LogicalSize {
    pub fn to_device(self, s: ScaleFactor) -> DeviceSize {
        DeviceSize::new(self.w * s.0, self.h * s.0)
    }

    /// The scene's size for a scene laid out in this much window: one scene
    /// pixel to one logical pixel, so a scene that fills the window is the
    /// same size on any display.
    pub fn as_scene(self) -> Size {
        Size::new(self.w, self.h)
    }
}

impl LogicalRect {
    pub fn to_device(self, s: ScaleFactor) -> DeviceRect {
        DeviceRect::new(self.x * s.0, self.y * s.0, self.w * s.0, self.h * s.0)
    }
}

impl DevicePoint {
    pub fn to_logical(self, s: ScaleFactor) -> LogicalPoint {
        LogicalPoint::new(self.x / s.0, self.y / s.0)
    }
}

impl DeviceSize {
    pub fn to_logical(self, s: ScaleFactor) -> LogicalSize {
        LogicalSize::new(self.w / s.0, self.h / s.0)
    }
}

impl DeviceRect {
    pub fn to_logical(self, s: ScaleFactor) -> LogicalRect {
        LogicalRect::new(self.x / s.0, self.y / s.0, self.w / s.0, self.h / s.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_and_device_pixels_convert_by_the_scale_factor_and_back() {
        let s = ScaleFactor(1.5);
        let p = LogicalPoint::new(10.0, 20.0);
        assert_eq!(p.to_device(s), DevicePoint::new(15.0, 30.0));
        assert_eq!(p.to_device(s).to_logical(s), p);
        let r = LogicalRect::new(2.0, 4.0, 6.0, 8.0);
        assert_eq!(r.to_device(s), DeviceRect::new(3.0, 6.0, 9.0, 12.0));
        assert_eq!(LogicalSize::new(3.0, 4.0).to_device(ScaleFactor(2.0)).whole(), (6, 8));
    }
}
