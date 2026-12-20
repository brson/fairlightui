//! Pixel mode: render a frame at 1:1, then enlarge it, nearest-neighbour.
//!
//! Every other zoom re-rasterizes, so a bevel's ramp and a glyph's edge gain
//! detail as they grow and never show what one pixel at the authored size
//! actually holds. This draws the frame once at its own size into a texture
//! and gives each target pixel the texel its centre falls in, which is
//! nearest-neighbour by construction: a texel is loaded, never sampled. A
//! whole `scale` makes square blocks; any other makes blocks of two widths.
//!
//! At a scale of 1 it is a placement rather than an enlargement, and the
//! viewer draws every scene that way: into a texture of the scene's own
//! extent, copied to where the scene sits in the window, so that what the
//! renderer makes of it does not depend on the window's size or the pan.
//!
//! The copy is exact. The intermediate texture is in the target's own format
//! and the output transform has already run when the frame is drawn into it,
//! so the blit moves finished display values and does nothing else to them.

use crate::{Compose, Frame, Image, READBACK_FORMAT, Renderer};

/// Where and how large a magnified frame lands in its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnify {
    /// Target pixels per frame pixel.
    pub scale: f32,
    /// The target pixel the frame's top left texel lands on. May be negative,
    /// or past the far edge, when the frame is panned partly out of view.
    pub origin: (i32, i32),
}

const SHADER: &str = r#"
struct Params {
    origin: vec2<f32>,
    scale: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var src: texture_2d<f32>;

@vertex
fn magnify_vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

@fragment
fn magnify_fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    // The pixel's centre, which `pos` already is. A float quotient is not
    // correctly rounded on a GPU, and dividing the pixel's corner instead put
    // 3.0 / 3.0 just under one and started a block a pixel late; a centre is
    // half a pixel from any boundary a whole scale can make.
    let at = floor((pos.xy - params.origin) / params.scale);
    let size = vec2<f32>(textureDimensions(src));
    if at.x < 0.0 || at.y < 0.0 || at.x >= size.x || at.y >= size.y {
        return vec4<f32>(0.0);
    }
    return textureLoad(src, vec2<i32>(at), 0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    origin: [f32; 2],
    scale: f32,
    _pad: f32,
}

/// What pixel mode keeps between frames.
#[derive(Default)]
pub(crate) struct Cache {
    shader: Option<wgpu::ShaderModule>,
    layout: Option<wgpu::BindGroupLayout>,
    pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// The 1:1 frame, kept while its size and format hold.
    source: Option<Source>,
    /// What `source` was last drawn from, so the next frame draws again only
    /// what differs; see [`crate::Retained`].
    retained: crate::Retained,
}

struct Source {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    view: wgpu::TextureView,
}

impl Renderer {
    /// Draw `frame` at `size`, then enlarge it into `target` by `magnify`,
    /// replacing what was there.
    ///
    /// `frame` is laid out for `size` as any frame is for its target: the
    /// caller fits it at a scale of 1, which is the point. Target pixels the
    /// enlarged frame does not reach are cleared to transparent, as an
    /// uncovered pixel is by [`Renderer::render`]. Dithered as that is, so
    /// that the enlarged pixels are the ones the screen would show.
    pub fn render_magnified(
        &mut self,
        frame: &Frame<'_>,
        size: (u32, u32),
        magnify: Magnify,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        self.magnified(frame, size, magnify, target, format, crate::dither_step(format));
    }

    fn magnified(
        &mut self,
        frame: &Frame<'_>,
        size: (u32, u32),
        magnify: Magnify,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        dither: f32,
    ) {
        let size = (size.0.max(1), size.1.max(1));
        let stale = self.magnify.source.as_ref().is_none_or(|s| s.size != size || s.format != format);
        if stale {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("magnify source"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            self.magnify.source =
                Some(Source { size, format, view: texture.create_view(&Default::default()) });
            // A new texture holds nothing of the last frame.
            self.magnify.retained.forget();
        }
        let src = self.magnify.source.as_ref().expect("just built").view.clone();
        let mut retained = std::mem::take(&mut self.magnify.retained);
        self.render_composed(frame, &src, format, size.0, size.1, Compose::Replace, dither, Some(&mut retained));
        self.magnify.retained = retained;

        let pipeline = self.magnify_pipeline(format).clone();
        let params = Params {
            origin: [magnify.origin.0 as f32, magnify.origin.1 as f32],
            scale: magnify.scale,
            _pad: 0.0,
        };
        let buffer = wgpu::util::DeviceExt::create_buffer_init(
            &self.device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("magnify params"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        );
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("magnify"),
            layout: self.magnify.layout.as_ref().expect("built with the pipeline"),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&src),
                },
            ],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("magnify"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(enc.finish()));
    }

    /// The same, read back as 8-bit sRGB, `width` by `height`, and undithered
    /// as [`Renderer::render_to_image`] is.
    pub fn render_magnified_to_image(
        &mut self,
        frame: &Frame<'_>,
        size: (u32, u32),
        magnify: Magnify,
        width: u32,
        height: u32,
    ) -> Image {
        let (texture, view) = self.readback_target(width, height);
        self.magnified(frame, size, magnify, &view, READBACK_FORMAT, 0.0);
        self.read_back(&texture, width, height)
    }

    fn magnify_pipeline(&mut self, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        if let Some(i) = self.magnify.pipelines.iter().position(|(f, _)| *f == format) {
            return &self.magnify.pipelines[i].1;
        }
        let device = &self.device;
        let shader = self.magnify.shader.get_or_insert_with(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("magnify"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            })
        });
        let layout = self.magnify.layout.get_or_insert_with(|| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("magnify"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            })
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("magnify"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("magnify"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("magnify_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("magnify_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.magnify.pipelines.push((format, p));
        &self.magnify.pipelines.last().expect("just pushed").1
    }
}
