//! Where a scene is drawn, and how it reaches the target.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::window::DeviceRect;
use fairlightui_gpu::Magnify;

/// How a scene is drawn and where the result lands.
///
/// **The scene is never drawn into the window directly.** What the renderer
/// makes of a frame depends on the target it is drawn into and where in it:
/// bloom halves the target into a mip chain, so its size and the frame's
/// offset in it change every glow, and the occlusion and relief filters see
/// the target's edge. Drawn into the window, the same scene came out
/// differently at every window size and every pan, and pixel mode -- which
/// draws into a texture of the scene's own size -- disagreed with 1:1.
///
/// So the scene is drawn into a texture of its own extent, at a whole-pixel
/// offset, and copied into place: what it looks like is a property of the
/// scene and the zoom, not of the window. Only when the scene runs past the
/// canvas -- zoomed in, or panned partly away -- is the texture the canvas
/// instead, since the scene's whole extent can then be many times the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where the picture lands in the target, which is what the router
    /// hit-tests against.
    ///
    /// Its offset is whole pixels.
    pub fit: Fit,
    /// The fit the display list is drawn at, into a texture of `size`.
    pub drawn: Fit,
    pub size: (u32, u32),
    /// How that texture is copied into the target.
    pub magnify: Magnify,
}

impl Placement {
    /// Place a scene of size `natural` at `fit` in a canvas `area`, all in
    /// target pixels.
    ///
    /// Pixel mode takes the same `fit` and lands in the same place: the scene
    /// is drawn at one of its pixels to one texel, and the copy does all of
    /// the scaling, the zoom and the display's together. A scale that is not
    /// whole gives blocks of uneven width, which is what nearest-neighbour at
    /// that scale is.
    pub fn new(natural: Size, fit: Fit, area: DeviceRect, pixels: bool) -> Placement {
        let fit = Fit { dx: fit.dx.round(), dy: fit.dy.round(), ..fit };
        if pixels {
            let size = (natural.w.ceil().max(1.0) as u32, natural.h.ceil().max(1.0) as u32);
            let magnify = Magnify { scale: fit.scale, origin: (fit.dx as i32, fit.dy as i32) };
            return Placement { fit, drawn: Fit::IDENTITY, size, magnify };
        }
        let extent = DeviceRect::new(
            fit.dx,
            fit.dy,
            (natural.w * fit.scale).ceil().max(1.0),
            (natural.h * fit.scale).ceil().max(1.0),
        );
        let area = DeviceRect::new(area.x.round(), area.y.round(), area.w.floor(), area.h.floor());
        let inside = extent.x >= area.x
            && extent.y >= area.y
            && extent.max_x() <= area.max_x()
            && extent.max_y() <= area.max_y();
        let region = if inside { extent } else { area };
        Placement {
            fit,
            drawn: Fit { scale: fit.scale, dx: fit.dx - region.x, dy: fit.dy - region.y },
            size: (region.w.max(1.0) as u32, region.h.max(1.0) as u32),
            magnify: Magnify { scale: 1.0, origin: (region.x as i32, region.y as i32) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn natural() -> Size {
        Size::new(100.0, 50.0)
    }

    fn canvas() -> DeviceRect {
        DeviceRect::new(200.0, 0.0, 600.0, 400.0)
    }

    #[test]
    fn a_scene_inside_its_canvas_is_drawn_at_its_own_extent() {
        // What it looks like is then a property of the scene and the zoom:
        // the texture is the scene's size wherever it lands.
        let fit = Fit { scale: 2.0, dx: 300.4, dy: 100.6 };
        let p = Placement::new(natural(), fit, canvas(), false);
        assert_eq!((p.fit.dx, p.fit.dy), (300.0, 101.0), "the offset is whole pixels");
        assert_eq!(p.size, (200, 100));
        assert_eq!(p.drawn, Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        assert_eq!(p.magnify, Magnify { scale: 1.0, origin: (300, 101) });
    }

    #[test]
    fn the_same_scene_moved_is_drawn_the_same() {
        let a = Placement::new(natural(), Fit { scale: 2.0, dx: 300.0, dy: 100.0 }, canvas(), false);
        let b = Placement::new(natural(), Fit { scale: 2.0, dx: 420.0, dy: 30.0 }, canvas(), false);
        assert_eq!((a.size, a.drawn), (b.size, b.drawn));
    }

    #[test]
    fn a_scene_past_its_canvas_is_drawn_into_the_canvas() {
        // Panned partly off the left: the texture is the canvas, and the
        // scene is offset in it.
        let fit = Fit { scale: 4.0, dx: 150.0, dy: 20.0 };
        let p = Placement::new(natural(), fit, canvas(), false);
        assert_eq!(p.size, (600, 400));
        assert_eq!(p.drawn, Fit { scale: 4.0, dx: -50.0, dy: 20.0 });
        assert_eq!(p.magnify, Magnify { scale: 1.0, origin: (200, 0) });
    }

    #[test]
    fn pixel_mode_draws_at_one_to_one_and_lets_the_copy_enlarge_it() {
        let fit = Fit { scale: 3.0, dx: 250.2, dy: 10.0 };
        let p = Placement::new(Size::new(100.5, 50.0), fit, canvas(), true);
        assert_eq!(p.drawn, Fit::IDENTITY);
        assert_eq!(p.size, (101, 50), "the scene's last part pixel is drawn");
        assert_eq!(p.magnify, Magnify { scale: 3.0, origin: (250, 10) });
        assert_eq!(p.fit, Fit { scale: 3.0, dx: 250.0, dy: 10.0 }, "and it lands where the fit said");
    }
}
