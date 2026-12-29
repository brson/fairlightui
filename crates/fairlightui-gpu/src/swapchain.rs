//! A window's surface, configured for the renderer, and the frames drawn into
//! it.
//!
//! Every host has one: the viewer's window, the plugin's, the web page's
//! canvas. What a host decides for itself is the format and colour space,
//! with [`surface_choice`](crate::surface_choice), and when to resize; the
//! rest is the same everywhere and is here.

/// A surface, its configuration, and the device it is configured for.
pub struct Swapchain {
    /// Declared first so it is dropped first. A host whose window outlives
    /// this does not care; the viewer, whose surface holds the window, does.
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    config: wgpu::SurfaceConfiguration,
}

/// One frame's texture, viewed in the format it is drawn in.
pub struct Target {
    pub frame: wgpu::SurfaceTexture,
    /// The frame in [`format`](Self::format).
    pub view: wgpu::TextureView,
    /// The format to draw in, which is the `*Srgb` twin of the surface's
    /// where it is not one itself; see [`drawn_format`](crate::drawn_format).
    pub format: wgpu::TextureFormat,
}

impl Target {
    pub fn present(self, queue: &wgpu::Queue) {
        queue.present(self.frame);
    }
}

impl Swapchain {
    /// Configure `surface` for `device`, presenting in `format` and
    /// `color_space` as [`surface_choice`](crate::surface_choice) chose them,
    /// at `width` by `height` physical pixels.
    ///
    /// `usage` is wanted beside `RENDER_ATTACHMENT`, and given where the
    /// surface offers it; [`config`](Self::config) says what was.
    ///
    /// Opaque where the surface offers it: the renderer leaves alpha at zero
    /// on uncovered pixels, so a compositing alpha mode would let whatever is
    /// behind the window show through the letterbox.
    pub fn new(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        (format, color_space): (wgpu::TextureFormat, wgpu::SurfaceColorSpace),
        (width, height): (u32, u32),
        usage: wgpu::TextureUsages,
    ) -> Swapchain {
        let caps = surface.get_capabilities(adapter);
        let max = device.limits().max_texture_dimension_2d;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | (usage & caps.usages),
            format,
            color_space,
            width: width.clamp(1, max),
            height: height.clamp(1, max),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                .unwrap_or(caps.alpha_modes[0]),
            view_formats: crate::surface_view_formats(format),
        };
        let swapchain = Swapchain { surface, device: device.clone(), config };
        swapchain.configure();
        swapchain
    }

    /// Configure the surface as `config` says, once the GPU has finished
    /// everything submitted.
    ///
    /// wgpu waits for that itself, with no timeout, which reaches Vulkan as
    /// `UINT64_MAX` nanoseconds; a PowerVR driver answered that with
    /// `VK_TIMEOUT` now and then, and wgpu made it a validation error, so a
    /// phone rotated while a frame was in flight panicked. Waited for here
    /// in slices first, wgpu's own wait finds the work done.
    ///
    /// Not on the web, where no wait can end: a WebGL fence is signalled only
    /// once the page yields, and the browser orders the work itself.
    fn configure(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::wait_for_gpu(&self.device, None);
        self.surface.configure(&self.device, &self.config);
    }

    pub fn surface(&self) -> &wgpu::Surface<'static> {
        &self.surface
    }

    pub fn config(&self) -> &wgpu::SurfaceConfiguration {
        &self.config
    }

    /// The size frames are drawn at, in whole device pixels; see
    /// `fairlightui_core::window::DeviceSize::from_whole`.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Draw at `width` by `height` from the next frame, if that is not the
    /// size already. Never nothing, and never more than the device can draw.
    pub fn resize(&mut self, width: u32, height: u32) {
        let max = self.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.clamp(1, max), height.clamp(1, max));
        if (width, height) == self.size() {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.configure();
    }

    /// Present in `format` and `color_space` from the next frame, and say
    /// whether that was a change.
    pub fn present_in(&mut self, format: wgpu::TextureFormat, color_space: wgpu::SurfaceColorSpace) -> bool {
        if (format, color_space) == (self.config.format, self.config.color_space) {
            return false;
        }
        self.config.format = format;
        self.config.view_formats = crate::surface_view_formats(format);
        self.config.color_space = color_space;
        self.configure();
        true
    }

    /// The next frame to draw into, reconfiguring once if the surface has
    /// none to give.
    ///
    /// **A surface that hands back no texture has to be reconfigured.** One
    /// left outdated or lost -- by a host mapping or moving the window it
    /// parented, a display change, a device reset -- gives nothing until it
    /// is, and skipping the frame instead is a window that stays black.
    /// Suboptimal still holds a usable texture, and the frame after a resize
    /// is routinely suboptimal, so it is drawn.
    pub fn acquire(&mut self) -> Option<Target> {
        use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
        let frame = match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => frame,
            _ => {
                self.configure();
                match self.surface.get_current_texture() {
                    Success(frame) | Suboptimal(frame) => frame,
                    _ => return None,
                }
            }
        };
        let format = crate::drawn_format(self.config.format);
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(format), ..Default::default() });
        Some(Target { frame, view, format })
    }
}
