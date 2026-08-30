//! wgpu renderer: G-buffer, deferred lighting, output transform.
//!
//! Three passes, and the split is the architecture rather than an
//! optimisation. The rect pass knows shapes and nothing about light. The
//! deferred pass knows light and nothing about shapes. The output pass knows
//! the display and nothing about either — which is why a scene file carries no
//! display capability, and why the same scene can be shown on an SDR panel and
//! one with headroom without being re-authored.
//!
//! Everything composites in `Rgba16Float` linear light. Encoding happens once,
//! at the very end.
//!
//! Text and paths are not drawn yet; those are M2. What exists is the rect
//! path, which is 53 of the roughly 140 elements in the UIs being ported.

use bytemuck::{Pod, Zeroable};
use fairlightui_core::color::{Brush, Color};
use fairlightui_core::display::{column_rects, Cmd, DisplayList, Physical};
use fairlightui_core::path;
use fairlightui_core::geom::{Corners, Rect};
use fairlightui_core::node::Border;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::output::OutputTransform;
use fairlightui_core::surface::{MaterialTable, Profile};

/// Colour and G-buffer are both float so nothing clamps before the output
/// transform.
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Glyph outlines the renderer can draw, uploaded once and indexed per glyph.
///
/// Produced by `fairlightui-text`. Kept as a plain slice of quadratics so this
/// crate needs no font dependency: the GPU half of Slug does not care where
/// the curves came from.
#[derive(Clone, Debug, Default)]
pub struct GlyphAtlas {
    /// Flattened quadratics: p0, p1, p2 per curve, in em space.
    pub curves: Vec<[f32; 6]>,
    /// Per placed glyph, resolved by the caller: which curves and where.
    pub placements: Vec<GlyphPlacement>,
}

/// One glyph to draw.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GlyphPlacement {
    /// Index of the `Cmd::Text` this glyph belongs to.
    pub cmd: u32,
    /// Pen origin in logical pixels; y is the baseline.
    pub origin: [f32; 2],
    pub font_size: f32,
    /// Bounding box in em space: min x, min y, max x, max y.
    pub bounds: [f32; 4],
    pub first_curve: u32,
    pub curve_count: u32,
}

/// Everything the renderer needs that is not the display list.
#[derive(Clone, Debug)]
pub struct Frame<'a> {
    pub display: &'a DisplayList,
    pub materials: &'a MaterialTable,
    pub lighting: Lighting,
    pub transform: OutputTransform,
    /// Glyphs to draw. Empty renders no text, which is what happens when no
    /// font is available.
    pub glyphs: &'a GlyphAtlas,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    viewport: [f32; 2],
    _pad0: [f32; 2],
    key_dir: [f32; 3],
    key_intensity: f32,
    ambient: f32,
    exposure: f32,
    output_mode: u32,
    headroom: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct GlyphInst {
    rect: [f32; 4],
    origin: [f32; 4],
    range: [f32; 4],
    color: [f32; 4],
    surface: [f32; 4],
    clip: [f32; 4],
}

/// One stroked path. `range` is (first segment, segment count, half width, _).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct StrokeInst {
    rect: [f32; 4],
    range: [f32; 4],
    color: [f32; 4],
    surface: [f32; 4],
    clip: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Instance {
    rect: [f32; 4],
    radius: [f32; 4],
    color_a: [f32; 4],
    color_b: [f32; 4],
    grad: [f32; 4],
    border_color: [f32; 4],
    surface: [f32; 4],
    misc: [f32; 4],
    clip: [f32; 4],
}

fn profile_kind(p: Profile) -> (f32, f32) {
    match p {
        Profile::Flat => (0.0, 0.0),
        Profile::Dome => (1.0, 0.0),
        Profile::Bevel(w) => (2.0, w),
        Profile::Groove(w) => (3.0, w),
    }
}

fn rgba(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

/// Turn a display list into instances, dropping what this pass cannot draw.
///
/// Clip regions are honoured by intersecting rectangles rather than by a
/// scissor stack: a rect is the only primitive here, so the cheap thing is
/// also the correct thing. Text and paths are skipped until M2.
fn build_instances(list: &DisplayList) -> Vec<Instance> {
    let mut out = Vec::with_capacity(list.cmds.len());
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded = Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);

    for cmd in &list.cmds {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            Cmd::Rect { rect, radius, brush, border, physical, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                if region.intersect(rect).is_empty() {
                    continue;
                }
                out.push(rect_instance(*rect, *radius, brush, *border, physical, region));
            }
            Cmd::Columns { rect, values, brush, physical, .. } => {
                // Expanded here, not at flatten, because the count depends on
                // device pixels and the fit has already been applied. A zoomed
                // series therefore gains columns rather than widening them,
                // exactly as a zoomed path gains segments.
                let region = clip.last().copied().unwrap_or(unbounded);
                if region.intersect(rect).is_empty() {
                    continue;
                }
                for r in column_rects(*rect, values) {
                    if region.intersect(&r).is_empty() {
                        continue;
                    }
                    out.push(rect_instance(r, Corners::ZERO, brush, None, physical, region));
                }
            }
            Cmd::Text { .. } | Cmd::Path { .. } => {}
        }
    }
    out
}

/// One rounded-rect instance. Shared so a column series produces exactly what
/// an ordinary rect does rather than a near-copy that can drift from it.
fn rect_instance(
    rect: Rect,
    radius: Corners,
    brush: &Brush,
    border: Option<Border>,
    physical: &Physical,
    region: Rect,
) -> Instance {
    let (kind, param) = profile_kind(physical.profile);
    let (color_a, color_b, grad_dir, is_grad) = match brush {
        Brush::Solid(c) => (rgba(*c), rgba(*c), [0.0, 0.0], 0.0),
        Brush::Linear { angle_deg, from, to } => {
            // CSS convention: 0 points up, 90 right.
            let a = angle_deg.to_radians();
            (rgba(*from), rgba(*to), [a.sin(), -a.cos()], 1.0)
        }
    };
    let (bw, bc) = match border {
        Some(b) => (
            b.width,
            match b.brush {
                Brush::Solid(c) => rgba(c),
                Brush::Linear { from, .. } => rgba(from),
            },
        ),
        None => (0.0, [0.0; 4]),
    };
    Instance {
        rect: [rect.x, rect.y, rect.w, rect.h],
        radius: radius_array(radius),
        color_a,
        color_b,
        grad: [grad_dir[0], grad_dir[1], is_grad, bw],
        border_color: bc,
        surface: [physical.elevation, physical.emissive, physical.material.0 as f32, kind],
        misc: [param, 0.0, 0.0, 0.0],
        clip: [region.x, region.y, region.w, region.h],
    }
}

/// Clip, colour and surface for one text command.
type TextPaint = (Rect, [f32; 4], [f32; 4]);

/// Glyph instances, resolved against the clip in force for each text command.
fn build_glyphs(list: &DisplayList, atlas: &GlyphAtlas, t: OutputTransform) -> Vec<GlyphInst> {
    // Clip and paint per text command, walked the same way as the rects.
    let mut per_cmd: Vec<Option<TextPaint>> = vec![None; list.cmds.len()];
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded =
        Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);
    for (i, cmd) in list.cmds.iter().enumerate() {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            Cmd::Text { color, physical, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                per_cmd[i] = Some((
                    region,
                    rgba(*color),
                    [
                        physical.elevation,
                        t.grant_emission(physical.emissive),
                        physical.material.0 as f32,
                        profile_kind(physical.profile).0,
                    ],
                ));
            }
            _ => {}
        }
    }

    let mut out = Vec::with_capacity(atlas.placements.len());
    for g in &atlas.placements {
        let Some(Some((region, color, surface))) = per_cmd.get(g.cmd as usize).copied() else {
            continue;
        };
        if g.curve_count == 0 {
            continue;
        }
        // The glyph's em-space bounds, in screen pixels, padded by a pixel so
        // antialiasing at the outline has somewhere to fall off.
        let s = g.font_size;
        let pad = 1.0;
        let x0 = g.origin[0] + g.bounds[0] * s - pad;
        let x1 = g.origin[0] + g.bounds[2] * s + pad;
        // Font y grows up, screen y grows down.
        let y0 = g.origin[1] - g.bounds[3] * s - pad;
        let y1 = g.origin[1] - g.bounds[1] * s + pad;
        let rect = Rect::new(x0, y0, x1 - x0, y1 - y0);
        if region.intersect(&rect).is_empty() {
            continue;
        }
        out.push(GlyphInst {
            rect: [rect.x, rect.y, rect.w, rect.h],
            origin: [g.origin[0], g.origin[1], s, 0.0],
            range: [g.first_curve as f32, g.curve_count as f32, 0.0, 0.0],
            color,
            surface,
            clip: [region.x, region.y, region.w, region.h],
        });
    }
    out
}

/// Stroke instances, plus the flattened segments they index into.
///
/// Flattening happens here rather than in the display list because the
/// tolerance is in device pixels, and by this point the fit has been applied --
/// so a zoomed path is subdivided further instead of being magnified.
fn build_strokes(
    list: &DisplayList,
    t: OutputTransform,
    seg_base: usize,
) -> (Vec<StrokeInst>, Vec<[f32; 4]>) {
    let mut out = Vec::new();
    let mut segs: Vec<[f32; 4]> = Vec::new();
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded = Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);

    for cmd in &list.cmds {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            Cmd::Path { rect, cmds, stroke, physical, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                let polys = path::flatten(cmds, *rect, path::TOLERANCE);
                let these = path::segments(&polys);
                if these.is_empty() {
                    continue;
                }
                let half = (stroke.width * 0.5).max(0.5);
                // Bounds from the segments themselves rather than the node's
                // rect: a path need not fill its viewbox, and a fat stroke can
                // spill past it.
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for s in &these {
                    for (x, y) in [(s[0], s[1]), (s[2], s[3])] {
                        b[0] = b[0].min(x);
                        b[1] = b[1].min(y);
                        b[2] = b[2].max(x);
                        b[3] = b[3].max(y);
                    }
                }
                let pad = half + 1.0;
                let quad = Rect::new(
                    b[0] - pad,
                    b[1] - pad,
                    (b[2] - b[0]) + pad * 2.0,
                    (b[3] - b[1]) + pad * 2.0,
                );
                if region.intersect(&quad).is_empty() {
                    continue;
                }
                let color = match stroke.brush {
                    Brush::Solid(c) => rgba(c),
                    Brush::Linear { from, .. } => rgba(from),
                };
                out.push(StrokeInst {
                    rect: [quad.x, quad.y, quad.w, quad.h],
                    range: [(seg_base + segs.len()) as f32, these.len() as f32, half, 0.0],
                    color,
                    surface: [
                        physical.elevation,
                        t.grant_emission(physical.emissive),
                        physical.material.0 as f32,
                        profile_kind(physical.profile).0,
                    ],
                    clip: [region.x, region.y, region.w, region.h],
                });
                segs.extend(these);
            }
            _ => {}
        }
    }
    (out, segs)
}

fn radius_array(c: Corners) -> [f32; 4] {
    [c.tl, c.tr, c.br, c.bl]
}

fn material_array(t: &MaterialTable) -> Vec<[f32; 4]> {
    let mut v = vec![[0.6, 0.0, 0.5, 0.0]; 256];
    for (i, m) in t.iter().enumerate().take(256) {
        v[i] = [m.roughness, m.metallic, m.specular, 0.0];
    }
    v
}

/// A GPU device plus the pipelines, reusable across frames and targets.
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    globals: wgpu::Buffer,
    materials: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_capacity: u64,
    globals_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    globals_bind: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    rect_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    glyph_instances: wgpu::Buffer,
    glyph_capacity: u64,
    stroke_pipeline: wgpu::RenderPipeline,
    stroke_instances: wgpu::Buffer,
    stroke_capacity: u64,
    curve_layout: wgpu::BindGroupLayout,
    empty_bind: wgpu::BindGroup,
    deferred_pipeline: wgpu::RenderPipeline,
    output_pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    shader: wgpu::ShaderModule,
}

impl Renderer {
    /// Pick an adapter and build the pipelines.
    pub async fn new() -> Result<Self, wgpu::RequestDeviceError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .expect("no graphics adapter available");
        Self::with_adapter(&adapter).await
    }

    pub async fn with_adapter(adapter: &wgpu::Adapter) -> Result<Self, wgpu::RequestDeviceError> {
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("fairlightui"),
                    required_features: wgpu::Features::empty(),
                    // Downlevel feature limits, but the adapter's real
                    // resolution limits. The downlevel baseline caps textures
                    // at 2048, which is not a feature question but a size one:
                    // it would refuse to render a window merely for being
                    // wider than 2048 px, and a maximised window on any modern
                    // display is. `using_resolution` raises exactly the
                    // dimension limits and leaves the rest downlevel.
                    required_limits: wgpu::Limits::downlevel_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await?;
        Ok(Self::build(device, queue))
    }

    fn build(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fairlightui"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let materials = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("materials"),
            size: (256 * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: materials.as_entire_binding() },
            ],
        });

        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("textures"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex_entry(3),
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear-clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // The rect pass writes the albedo and G-buffer targets, so it must not
        // also bind them: a texture cannot be sampled and written in one pass.
        let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rects"),
            bind_group_layouts: &[&globals_layout],
            push_constant_ranges: &[],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fullscreen"),
            bind_group_layouts: &[&globals_layout, &tex_layout],
            push_constant_ranges: &[],
        });

        // Instance layout mirrors `Instance`, eight vec4s.
        let attrs: Vec<wgpu::VertexAttribute> = (0..9)
            .map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: (i * 16) as u64,
                shader_location: i as u32,
            })
            .collect();

        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rects"),
            layout: Some(&rect_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("rect_vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("rect_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let deferred_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("deferred"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("deferred_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // Curves live in a texture rather than a storage buffer so the
        // downlevel limits stay reachable; fragment-stage storage buffers are
        // not available everywhere.
        let curve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("curves"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        // Group 1 is empty on purpose. The glyph pass writes the albedo and
        // G-buffer targets, so it must not bind them, but the curve texture
        // sits at group 2 in the shared shader module and bind group layouts
        // have to be contiguous.
        let empty_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("empty"),
            entries: &[],
        });
        let empty_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("empty"),
            layout: &empty_layout,
            entries: &[],
        });
        let glyph_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyphs"),
            bind_group_layouts: &[&globals_layout, &empty_layout, &curve_layout],
            push_constant_ranges: &[],
        });
        let glyph_attrs: Vec<wgpu::VertexAttribute> = (0..6)
            .map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: (i * 16) as u64,
                shader_location: i as u32,
            })
            .collect();
        let stroke_attrs: Vec<wgpu::VertexAttribute> = (0..5)
            .map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: (i * 16) as u64,
                shader_location: i as u32,
            })
            .collect();
        let stroke_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("strokes"),
            // The same layout as glyphs: strokes read the shared geometry
            // texture at group 2 and must not bind the targets they write.
            layout: Some(&glyph_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("stroke_vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StrokeInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &stroke_attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("stroke_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let glyph_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyphs"),
            layout: Some(&glyph_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("glyph_vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlyphInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &glyph_attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("glyph_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let stroke_capacity = 64;
        let stroke_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stroke instances"),
            size: stroke_capacity * std::mem::size_of::<StrokeInst>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glyph_capacity = 256;
        let glyph_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glyph instances"),
            size: glyph_capacity * std::mem::size_of::<GlyphInst>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instance_capacity = 256;
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: instance_capacity * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Renderer {
            device,
            queue,
            globals,
            materials,
            instances,
            instance_capacity,
            globals_layout,
            tex_layout,
            globals_bind,
            sampler,
            rect_pipeline,
            glyph_pipeline,
            glyph_instances,
            glyph_capacity,
            stroke_pipeline,
            stroke_instances,
            stroke_capacity,
            curve_layout,
            empty_bind,
            deferred_pipeline,
            output_pipelines: Vec::new(),
            shader,
        }
    }

    /// The output pass writes straight to the surface, whose format varies, so
    /// its pipeline is built per format and cached.
    fn output_pipeline(&mut self, format: wgpu::TextureFormat) -> &wgpu::RenderPipeline {
        if let Some(i) = self.output_pipelines.iter().position(|(f, _)| *f == format) {
            return &self.output_pipelines[i].1;
        }
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("output"),
            bind_group_layouts: &[&self.globals_layout, &self.tex_layout],
            push_constant_ranges: &[],
        });
        let p = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("output"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("output_fs"),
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
            multiview: None,
            cache: None,
        });
        self.output_pipelines.push((format, p));
        &self.output_pipelines.last().unwrap().1
    }

    fn upload(&mut self, frame: &Frame<'_>, width: u32, height: u32) -> u32 {
        let g = Globals {
            viewport: [width as f32, height as f32],
            _pad0: [0.0; 2],
            key_dir: frame.lighting.key_direction(),
            key_intensity: frame.lighting.key_intensity,
            ambient: frame.lighting.ambient,
            exposure: frame.lighting.exposure,
            output_mode: match frame.transform {
                OutputTransform::Sdr => 0,
                OutputTransform::Hdr { .. } => 1,
                OutputTransform::Linear => 2,
            },
            headroom: frame.transform.headroom(),
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        self.queue
            .write_buffer(&self.materials, 0, bytemuck::cast_slice(&material_array(frame.materials)));

        let mut instances = build_instances(frame.display);
        // Emission strength is a request; the display decides what it pays.
        for i in &mut instances {
            i.surface[1] = frame.transform.grant_emission(i.surface[1]);
        }
        if instances.is_empty() {
            return 0;
        }
        let needed = instances.len() as u64;
        if needed > self.instance_capacity {
            self.instance_capacity = needed.next_power_of_two();
            self.instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances"),
                size: self.instance_capacity * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        instances.len() as u32
    }

    /// Upload glyph instances and the curve texture they index into.
    /// Upload glyph curves and path segments, and the instances indexing them.
    ///
    /// One texture for both. A glyph curve is three points and a path segment
    /// is two, but both fit in the same two-texel slot, so sharing the resource
    /// costs an unused texel per segment and saves a second upload path that
    /// would have drifted from this one.
    fn upload_geometry(&mut self, frame: &Frame<'_>) -> (u32, u32, Option<wgpu::BindGroup>) {
        let glyphs = build_glyphs(frame.display, frame.glyphs, frame.transform);
        let have_glyphs = !glyphs.is_empty() && !frame.glyphs.curves.is_empty();
        let glyph_curves = if have_glyphs { frame.glyphs.curves.len() } else { 0 };
        // Segments are numbered from the end of the glyph curves, so one range
        // scheme addresses both.
        let (strokes, segments) = build_strokes(frame.display, frame.transform, glyph_curves);
        if !have_glyphs && strokes.is_empty() {
            return (0, 0, None);
        }

        // Two RGBA32F texels per entry: a curve is (p0, p1) then (p2, unused);
        // a segment is (p0, p1) then unused.
        const W: u32 = 1024;
        let entries = glyph_curves + segments.len();
        let texels = entries * 2;
        let rows = (texels as u32).div_ceil(W).max(1);
        let mut data = vec![0f32; (W * rows * 4) as usize];
        if have_glyphs {
            for (i, c) in frame.glyphs.curves.iter().enumerate() {
                let a = i * 8;
                data[a] = c[0];
                data[a + 1] = c[1];
                data[a + 2] = c[2];
                data[a + 3] = c[3];
                data[a + 4] = c[4];
                data[a + 5] = c[5];
            }
        }
        for (i, seg) in segments.iter().enumerate() {
            let a = (glyph_curves + i) * 8;
            data[a] = seg[0];
            data[a + 1] = seg[1];
            data[a + 2] = seg[2];
            data[a + 3] = seg[3];
        }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("curves"),
            size: wgpu::Extent3d { width: W, height: rows, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 16),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d { width: W, height: rows, depth_or_array_layers: 1 },
        );
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("curves"),
            layout: &self.curve_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())),
            }],
        });

        if !strokes.is_empty() {
            let needed = strokes.len() as u64;
            if needed > self.stroke_capacity {
                self.stroke_capacity = needed.next_power_of_two();
                self.stroke_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("stroke instances"),
                    size: self.stroke_capacity * std::mem::size_of::<StrokeInst>() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            self.queue.write_buffer(&self.stroke_instances, 0, bytemuck::cast_slice(&strokes));
        }

        let needed = glyphs.len().max(1) as u64;
        if needed > self.glyph_capacity {
            self.glyph_capacity = needed.next_power_of_two();
            self.glyph_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glyph instances"),
                size: self.glyph_capacity * std::mem::size_of::<GlyphInst>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !glyphs.is_empty() {
            self.queue.write_buffer(&self.glyph_instances, 0, bytemuck::cast_slice(&glyphs));
        }
        (glyphs.len() as u32, strokes.len() as u32, Some(bind))
    }

    /// Run all three passes into `target`.
    pub fn render(
        &mut self,
        frame: &Frame<'_>,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) {
        let count = self.upload(frame, width, height);
        let (glyph_count, stroke_count, curve_bind) = self.upload_geometry(frame);

        let make = |label, device: &wgpu::Device| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let albedo = make("albedo", &self.device);
        let gbuffer = make("gbuffer", &self.device);
        let lit = make("lit", &self.device);

        let bind = |label, slot3: &wgpu::TextureView, device: &wgpu::Device, layout, sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&albedo),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&gbuffer),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(slot3),
                    },
                ],
            })
        };
        // The deferred pass writes `lit`, so it binds `albedo` in that slot and
        // never samples it; the output pass reads `lit` and writes elsewhere.
        let deferred_bind = bind("deferred", &albedo, &self.device, &self.tex_layout, &self.sampler);
        let output_bind = bind("output", &lit, &self.device, &self.tex_layout, &self.sampler);

        let mut enc = self.device.create_command_encoder(&Default::default());

        {
            let clear = wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rects"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &albedo,
                        resolve_target: None,
                        ops: clear,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &gbuffer,
                        resolve_target: None,
                        ops: clear,
                    }),
                ],
                ..Default::default()
            });
            if count > 0 {
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..6, 0..count);
            }
            // Glyphs after rects, so text sits on the surfaces beneath it.
            if let Some(curves) = curve_bind.as_ref()
                && glyph_count > 0
            {
                pass.set_pipeline(&self.glyph_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, curves, &[]);
                pass.set_vertex_buffer(0, self.glyph_instances.slice(..));
                pass.draw(0..6, 0..glyph_count);
            }
            // Strokes last: an indicator line sits on top of the control it
            // points at, and of any label sharing the same box.
            if let Some(geometry) = curve_bind.as_ref()
                && stroke_count > 0
            {
                pass.set_pipeline(&self.stroke_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, geometry, &[]);
                pass.set_vertex_buffer(0, self.stroke_instances.slice(..));
                pass.draw(0..6, 0..stroke_count);
            }
        }

        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("deferred"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &lit,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.deferred_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &deferred_bind, &[]);
            pass.draw(0..3, 0..1);
        }

        {
            let pipeline = self.output_pipeline(format) as *const wgpu::RenderPipeline;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("output"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            // Safe: `output_pipeline` only appends to a Vec that is not touched
            // again before the pass ends, and the borrow checker cannot see that.
            pass.set_pipeline(unsafe { &*pipeline });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &output_bind, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit(Some(enc.finish()));
    }

    /// Render to an offscreen texture and read it back as 8-bit sRGB.
    ///
    /// This is how the renderer is tested: no window, no display, and an
    /// assertion about a pixel rather than an opinion about a screenshot.
    pub fn render_to_image(&mut self, frame: &Frame<'_>, width: u32, height: u32) -> Image {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("readback"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        self.render(frame, &view, format, width, height);

        // Copy rows must be 256-byte aligned.
        let unpadded = width * 4;
        let padded = unpadded.div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map").expect("map");

        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            pixels.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        buffer.unmap();
        Image { width, height, pixels }
    }
}

/// An 8-bit sRGB image read back from the GPU.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    /// The pixel at `(x, y)` as `[r, g, b, a]`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]]
    }

    pub fn hex(&self, x: u32, y: u32) -> String {
        let [r, g, b, _] = self.pixel(x, y);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// Write a PPM, which needs no image crate and every viewer opens.
    pub fn write_ppm(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        for p in self.pixels.chunks_exact(4) {
            out.extend_from_slice(&p[..3]);
        }
        std::fs::write(path, out)
    }
}
