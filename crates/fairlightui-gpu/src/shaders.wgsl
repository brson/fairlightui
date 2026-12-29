// The fragment and vertex shaders. **Not standalone**: `shader_source()` in
// `lib.rs` prepends `struct Globals` and the constants this shares with
// `fairlightui-core`, so a bare `naga shaders.wgsl` will report
// `DIELECTRIC_F0` and friends undeclared. That is deliberate -- writing them
// out twice is what let the lens factor go missing from this file for as long
// as it did, back when there was one.

// fairlightui rendering, in three passes.
//
//   1. rect      instanced rounded rects -> albedo + G-buffer (MRT)
//   2. deferred  G-buffer -> lit HDR linear
//   3. output    HDR linear -> whatever the display can show
//
// The split is the point: pass 1 knows shapes and nothing about light, pass 2
// knows light and nothing about shapes, and pass 3 knows the display and
// nothing about either.

// ---------------------------------------------------------------------------
// Shared
// ---------------------------------------------------------------------------

// `struct Globals` is generated from the Rust declaration and prepended by
// `shader_source()`, so the two cannot disagree about field order or padding.

@group(0) @binding(0) var<uniform> globals: Globals;

// The frame's coats, sheens and textures, one entry per distinct set, three
// rows each. Row 0 is clearcoat, its roughness, sheen, its roughness; rows 1
// and 2 are the texture, as `texture_field` reads them. An instance carries a
// slot here for each surface it draws, and what a fragment writes is what it
// looks up, never the slot, which could not be blended. See `Layers` and
// `LayerEntry` in lib.rs.
@group(0) @binding(1) var<uniform> layer_table: array<vec4<f32>, LAYER_ROWS>;

fn layer(slot: f32) -> vec4<f32> {
    return layer_table[3u * u32(slot + 0.5)];
}

// ---------------------------------------------------------------------------
// Texture. Must match `fairlightui_core::texture`, function for function.
// ---------------------------------------------------------------------------

// What a texture varies, before and after it has.
struct Surface {
    albedo: vec3<f32>,
    roughness: f32,
    elevation: f32,
}

// One step of PCG, as Jarzynski and Olano recommend for hashing on a GPU.
// Unsigned arithmetic wraps in WGSL, as `wrapping_mul` does on the CPU.
fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn lattice_gradient(h: u32) -> vec2<f32> {
    return vec2<f32>(f32(h & 0xffffu), f32(h >> 16u)) / 32767.5 - 1.0;
}

// A lattice row, wrapped into `period` when that is positive, as bits.
//
// One step rather than a remainder: a radial pattern's rows run from about
// minus half the period to half, so a row is never a whole period outside
// it, and an integer division is the dearest thing a fragment could do here.
// The CPU's `rem_euclid` agrees wherever that holds.
fn lattice_row(y: i32, period: i32) -> u32 {
    let below = select(y, y + period, y < 0);
    let wrapped = select(below, below - period, below >= period);
    return bitcast<u32>(select(y, wrapped, period > 0));
}

// Gradient noise on the unit lattice, periodic in y with `period` cells when
// that is positive. See `gradient_noise` in fairlightui-core.
fn gradient_noise(q: vec2<f32>, period: f32, seed: u32) -> f32 {
    let i = floor(q);
    let f = q - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let ix = i32(i.x);
    let iy = i32(i.y);
    let p = i32(period);
    let x0 = bitcast<u32>(ix);
    let x1 = bitcast<u32>(ix + 1);
    let y0 = lattice_row(iy, p);
    let y1 = lattice_row(iy + 1, p);
    // `pcg(x + pcg(y + pcg(seed)))` per corner, with what the corners share
    // hashed once: seven steps of PCG rather than twelve.
    let s = pcg(seed);
    let r0 = pcg(y0 + s);
    let r1 = pcg(y1 + s);
    let g00 = lattice_gradient(pcg(x0 + r0));
    let g10 = lattice_gradient(pcg(x1 + r0));
    let g01 = lattice_gradient(pcg(x0 + r1));
    let g11 = lattice_gradient(pcg(x1 + r1));
    let n00 = g00.x * f.x + g00.y * f.y;
    let n10 = g10.x * (f.x - 1.0) + g10.y * f.y;
    let n01 = g01.x * f.x + g01.y * (f.y - 1.0);
    let n11 = g11.x * (f.x - 1.0) + g11.y * (f.y - 1.0);
    let a = n00 + (n10 - n00) * u.x;
    let b = n01 + (n11 - n01) * u.x;
    return a + (b - a) * u.y;
}

// Worley's cells: the distances to the nearest and second-nearest of one
// point scattered in each unit cell, over the nine cells about `q`'s. See
// `cells` in fairlightui-core.
fn cells(q: vec2<f32>, seed: u32) -> vec2<f32> {
    let ix = i32(floor(q.x));
    let iy = i32(floor(q.y));
    let f = q - vec2<f32>(f32(ix), f32(iy));
    let s = pcg(seed);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var dy = -1; dy <= 1; dy++) {
        let row = pcg(bitcast<u32>(iy + dy) + s);
        for (var dx = -1; dx <= 1; dx++) {
            let h = pcg(bitcast<u32>(ix + dx) + row);
            let px = f32(dx) + f32(h & 0xffffu) / 65536.0 - f.x;
            let py = f32(dy) + f32(h >> 16u) / 65536.0 - f.y;
            let d = px * px + py * py;
            if (d < d1) {
                d2 = d1;
                d1 = d;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec2<f32>(sqrt(d1), sqrt(d2));
}

// Hermite's step from 0 at 0 to 1 at `edge`, as fairlightui-core's.
fn step_to(edge: f32, x: f32) -> f32 {
    let t = clamp(x / edge, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// The texture's fields at `p`, device pixels from the surface's anchor: what
// scales the tone and gloss, what scales the relief, and the slope variance
// of the relief too fine to draw. See `Texture::field` in fairlightui-core,
// which this must match.
//
// `t1` and `t2` are the slot's texture rows; `angle` is a linear grain's
// direction and `centre` where a radial one turns about, from the anchor.
fn texture_field(t1: vec4<f32>, t2: vec4<f32>, p: vec2<f32>, centre: vec2<f32>, angle: f32, node_seed: u32) -> vec3<f32> {
    let kind = u32(t1.x + 0.5);
    let cell = t1.y;
    var q = p / cell;
    var period = 0.0;
    // Infinite on the CPU. Anything past every cell divides out the same.
    var along = 1e30;
    if (kind == 2u) {
        let s = sin(angle);
        let c = cos(angle);
        let a = p.x * c + p.y * s;
        let x = -p.x * s + p.y * c;
        q = vec2<f32>(x / cell, a / (cell * t2.y));
    } else if (kind == 3u) {
        let o = p - centre;
        let r = sqrt(o.x * o.x + o.y * o.y);
        let turn = atan2(o.y, o.x) / (2.0 * PI);
        q = vec2<f32>(r / cell, turn * t2.y);
        period = t2.y;
        along = 2.0 * PI * r / t2.y;
    }
    let seed = u32(t2.w) + node_seed;
    // An octave too fine for relief still draws tone, and where the texture
    // has neither tone nor gloss that is computed only to be multiplied by
    // zero: a pebbled velvet's finest octave, at 4K, was an eighth of its
    // cost. Such a texture draws only the octaves with relief, so its first
    // field is not `Texture::field`'s, and nothing reads it.
    let toned = t1.w != 0.0 || t2.x != 0.0;
    var amp = 1.0;
    var norm = 0.0;
    var tone = 0.0;
    var relief = 0.0;
    var fine = 0.0;
    var scale = 1.0;
    for (var i = 0u; i < TEXTURE_OCTAVES; i++) {
        // The largest octave is the pattern's own shape, and a pebble's
        // fades by its groove, which is what is finest about it.
        var finest = 1.0;
        var slope = NOISE_SLOPE;
        if (i == 0u && kind == 4u) {
            slope = DIMPLE_SLOPE;
        } else if (i == 0u && kind == 5u) {
            finest = 2.0 * PEBBLE_GROOVE;
            slope = PEBBLE_SLOPE;
        }
        let size = min(cell / scale, along / scale);
        let wt = clamp(size * finest / TONE_FINEST - 1.0, 0.0, 1.0);
        let wr = clamp(size * finest / RELIEF_FINEST - 1.0, 0.0, 1.0);
        norm += amp;
        if (select(wr, wt, toned) > 0.0) {
            let at = q * scale;
            var n: f32;
            if (i == 0u && kind == 4u) {
                let w = cells(at, seed);
                n = w.x * w.x - DIMPLE_MEAN;
            } else if (i == 0u && kind == 5u) {
                let w = cells(at, seed);
                n = (step_to(PEBBLE_GROOVE, w.y - w.x) - PEBBLE_MEAN) * PEBBLE_SCALE;
            } else {
                n = gradient_noise(at, period * scale, seed + i);
            }
            tone += amp * wt * n;
            relief += amp * wr * n;
        }
        // The slope this octave would have had, in the part of it not drawn.
        let missing = (1.0 - wr) * amp * slope / size;
        fine += missing * missing;
        amp *= t2.z;
        scale *= 2.0;
    }
    let k = NOISE_GAIN / norm;
    return vec3<f32>(tone * k, relief * k, fine * k * k);
}

// `textured` for a glyph, fill or stroke, whose texture is anchored at its
// command's corner: `surface.w` and `anchor_y` on the instance. A radial
// grain's centre is in `grain.zw`, and a linear one's angle in `grain.y`.
fn anchored(slot: f32, albedo: vec3<f32>, surface: vec4<f32>, anchor_y: f32, screen: vec2<f32>, grain: vec4<f32>, seed: f32) -> Surface {
    let anchor = vec2<f32>(surface.w, anchor_y);
    return textured(slot, Surface(albedo, surface.y, surface.x), screen - anchor, grain.zw - anchor, grain.y, seed);
}

// A surface with its slot's texture laid over it: the albedo scaled by the
// tone, the roughness moved by the gloss and roughened by the relief too fine
// to draw, and the relief added to the height, which the deferred pass turns
// into a normal like any other.
//
// `seed` is the command's, added to the material's so that two surfaces of
// one material differ; see `Physical::seed`.
fn textured(slot: f32, s: Surface, p: vec2<f32>, centre: vec2<f32>, angle: f32, seed: f32) -> Surface {
    let row = 3u * u32(slot + 0.5);
    let t1 = layer_table[row + 1u];
    if (t1.x < 0.5) {
        return s;
    }
    let t2 = layer_table[row + 2u];
    // Truncated, not rounded: a seed is a whole number below 2^24, exact as a
    // float, and from 2^23 up a float has no halves, so adding one to round
    // would land on the next even number.
    let f = texture_field(t1, t2, p, centre, angle, u32(seed));
    var out = s;
    out.albedo = s.albedo * max(1.0 + t1.w * f.x, 0.0);
    // The gloss moves the roughness, and then the relief too fine to draw is
    // folded into it, as `Texture::fold` does: alpha squared gains twice the
    // slope variance, the slopes scaled by the rig's relief as every height
    // the deferred pass differences is.
    let rough = clamp(s.roughness + t2.x * f.x, 0.0, 1.0);
    let h = t1.z * globals.relief;
    let a = rough * rough;
    out.roughness = sqrt(sqrt(a * a + 2.0 * f.z * h * h));
    out.elevation = s.elevation + t1.z * f.y;
    return out;
}

// ---------------------------------------------------------------------------
// Pass 1: rects
// ---------------------------------------------------------------------------

struct Instance {
    @location(0) rect: vec4<f32>,          // x, y, w, h in logical px
    @location(1) radius: vec4<f32>,        // tl, tr, br, bl
    // The face's two colours, linear, the solid or the gradient's start and
    // its end, as four pairs of 16-bit unorms: `RectOut::face` as it is,
    // packed on the CPU. One attribute rather than two, because Mesa's GL
    // counts `vertex_index` and `instance_index` against the sixteen
    // attributes, and Firefox refuses a program that goes over.
    @location(2) face: vec4<u32>,
    @location(3) grad: vec4<f32>,          // dir.xy (zero for a solid fill), the band's layers slot, border_width
    @location(4) border_color: vec4<f32>,
    @location(5) surface: vec4<f32>,       // elevation, roughness, the profile's plane, profile kind
    @location(6) misc: vec4<f32>,          // profile param, dim, metallic, specular
    @location(7) clip: vec4<f32>,          // x, y, w, h in logical px
    @location(8) grain: vec4<f32>,         // see `grain_vector`
    @location(9) emission: vec4<f32>,      // premultiplied light this makes; w the face's layers slot
    // The band's own three terms -- a lit ring on an unlit face, a brushed rim
    // on a plastic one. `w` of each carries the band's grain strength and
    // angle; see `border_grain_of`.
    @location(10) border_emission: vec4<f32>,
    @location(11) border_material: vec4<f32>,
    // The command's texture seed, the angle the band's colours run at, and a
    // series' first column in the curve texture and its count; no columns is
    // an ordinary rect.
    @location(12) seed: vec4<f32>,
    // The colour the band runs to, `border_color` being where it starts.
    @location(13) border_to: vec4<f32>,
};

struct RectOut {
    @builtin(position) pos: vec4<f32>,
    // The position within the rect, in px, and the rect's size: one varying
    // rather than two, to make room for the seed under the downlevel limit.
    @location(0) frame: vec4<f32>,
    // The limit counts varyings rather than lanes, so the seed's three
    // neighbours ride with it for nothing.
    @location(1) @interpolate(flat) seed: vec4<f32>,
    @location(2) radius: vec4<f32>,
    // The face's two colours, as four pairs of 16-bit unorms: `face` on the
    // instance. Packed because the band's gradient needed a varying and the
    // rect was at the limit. An albedo lands in an 8-bit target, so clamping
    // it to [0, 1] in packing loses nothing a plausible one
    // has, and 16 bits hold it to a part in sixty thousand.
    //
    // Not halves: `pack2x16float` needs `SHADER_F16_IN_F32`, which wgpu
    // withholds on lavapipe without native f16, and that is the Android
    // emulator's renderer.
    @location(3) @interpolate(flat) face: vec4<u32>,
    // The band's second colour as two pairs of unorms, and its direction as
    // a pair of snorms; its first is `border_color`.
    @location(4) @interpolate(flat) band: vec4<u32>,
    @location(5) grad: vec4<f32>,
    @location(6) border_color: vec4<f32>,
    @location(7) surface: vec4<f32>,
    @location(8) misc: vec4<f32>,
    @location(9) clip: vec4<f32>,
    @location(10) screen: vec2<f32>,
    @location(11) grain: vec4<f32>,
    @location(12) emission: vec4<f32>,
    @location(13) border_emission: vec4<f32>,
    @location(14) border_material: vec4<f32>,
};

// Unit quad, two triangles, expanded from the vertex index.
fn quad_corner(i: u32) -> vec2<f32> {
    switch i {
        case 0u: { return vec2<f32>(0.0, 0.0); }
        case 1u: { return vec2<f32>(1.0, 0.0); }
        case 2u: { return vec2<f32>(0.0, 1.0); }
        case 3u: { return vec2<f32>(1.0, 0.0); }
        case 4u: { return vec2<f32>(1.0, 1.0); }
        default: { return vec2<f32>(0.0, 1.0); }
    }
}

// A rect's depth: its index, scaled into [0, 1) exactly. The rect passes
// test it against the occluders' (see `occluder_vs`), and nothing else
// reads it.
const DEPTH_STEP: f32 = 1.0 / 16777216.0;

@vertex
fn rect_vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32, inst: Instance) -> RectOut {
    let corner = quad_corner(vi);
    // Grow the quad by a pixel so antialiasing has somewhere to fall off.
    let pad = 1.0;
    let local = corner * (inst.rect.zw + pad * 2.0) - pad;
    let px = inst.rect.xy + local;

    var out: RectOut;
    var ndc = px / globals.viewport * 2.0 - 1.0;
    ndc.y = -ndc.y;
    out.pos = vec4<f32>(ndc, f32(ii) * DEPTH_STEP, 1.0);
    out.frame = vec4<f32>(local, inst.rect.zw);
    out.seed = inst.seed;
    out.radius = inst.radius;
    out.face = inst.face;
    // CSS's convention, as `brush_lanes` turns the face's angle: 0 points up.
    let angle = inst.seed.y;
    out.band = vec4<u32>(
        pack2x16unorm(inst.border_to.xy),
        pack2x16unorm(inst.border_to.zw),
        pack2x16snorm(vec2<f32>(sin(angle), -cos(angle))),
        0u,
    );
    out.grad = inst.grad;
    out.border_color = inst.border_color;
    out.surface = inst.surface;
    out.misc = inst.misc;
    out.clip = inst.clip;
    out.grain = inst.grain;
    out.emission = inst.emission;
    out.border_emission = inst.border_emission;
    out.border_material = inst.border_material;
    out.screen = px;
    return out;
}

// Where a rect covers whole: the part of it every target is written at full
// alpha, as its index for depth, so that the rect passes shade no fragment
// of an earlier rect there. Anything else is collapsed to nothing.
//
// A fragment's alpha in every target is its brush's alpha times its
// coverage. The brush is opaque when both of the face's colours are, and
// the band's if it has one; `brush_at` gives exactly one between two ones.
// Coverage is one where the distance to the outline is at most -0.5, which
// is everywhere at least half a pixel inside the box and clear of its
// corners: inside the box inset by half a pixel along one axis and by its
// largest corner and half a pixel along the other, either way round. So an
// occluder is two quads, `vi` 0 to 5 the wide arm of that cross and 6 to 11
// the tall one, over everything but the four corners; the inset here is a
// pixel and a half rather than a half, for slack. Square corners need one.
// A cut or a column series shapes the outline otherwise, and is not an
// occluder. The clip discards what is outside it, so the box is the clip's
// inset by a pixel too.
//
// With every target at alpha one, blending writes the rect's own values and
// keeps nothing of what was under it, so what was under it need never have
// been shaded: skipping it draws the same frame.
@vertex
fn occluder_vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32, inst: Instance) -> @builtin(position) vec4<f32> {
    let face = (inst.face.y >> 16u) == 0xffffu && (all(inst.grad.xy == vec2<f32>(0.0)) || (inst.face.w >> 16u) == 0xffffu);
    let band = inst.grad.w <= 0.0 || (inst.border_color.a >= 1.0 && inst.border_to.a >= 1.0);
    let r = max(max(inst.radius.x, inst.radius.y), max(inst.radius.z, inst.radius.w));
    let tall = vi >= 6u;
    let inset = select(vec2<f32>(1.5, r + 1.5), vec2<f32>(r + 1.5, 1.5), tall);
    let lo = max(inst.rect.xy + inset, inst.clip.xy + 1.0);
    let hi = min(inst.rect.xy + inst.rect.zw - inset, inst.clip.xy + inst.clip.zw - 1.0);
    if (!face || !band || inst.seed.w != 0.0 || any(hi <= lo) || (tall && r == 0.0)) {
        return vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    let px = lo + quad_corner(vi % 6u) * (hi - lo);
    var ndc = px / globals.viewport * 2.0 - 1.0;
    ndc.y = -ndc.y;
    return vec4<f32>(ndc, f32(ii) * DEPTH_STEP, 1.0);
}

// Signed distance to a rounded rectangle. Negative inside.
fn sd_round_rect(p: vec2<f32>, half: vec2<f32>, radius: vec4<f32>) -> f32 {
    // Pick the radius for the quadrant this point is in.
    var r = select(radius.w, radius.z, p.x > 0.0);      // bottom: bl, br
    let top = select(radius.x, radius.y, p.x > 0.0);    // top: tl, tr
    r = select(top, r, p.y > 0.0);

    let q = abs(p) - half + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// The height of a cylinder's profile, 1 on the axis of a square-cornered box
// and 0 at the edges either side of it.
//
// A solid turned about the axis: at `along` the cross-section is the half
// circle spanning the box's edges there, which a corner of radius `lo` pulls in
// on the low side across the axis and one of `hi` on the high side. Where both
// are pulled in the circle is smaller, so the solid lowers as it narrows, and
// a corner as large as the box's half-width closes it in a hemisphere. Its
// centre sits halfway between the edges, which is off the axis when the two
// corners differ.
//
// With a rim angle, `tan_rim` above zero, the half circle becomes the capped
// dome's `1 - u^n` across the section, scaled by the section's size as the
// circle is. Its slope at the edge is then `n * rise / half_across` whatever
// the section's size, so one `n` gives every section the same rim.
fn lathe(along: f32, across: f32, half_along: f32, half_across: f32, lo: f32, hi: f32, tan_rim: f32, rise: f32) -> f32 {
    let a = abs(along);
    let dlo = max(a - (half_along - lo), 0.0);
    let dhi = max(a - (half_along - hi), 0.0);
    let in_lo = lo - sqrt(max(lo * lo - dlo * dlo, 0.0));
    let in_hi = hi - sqrt(max(hi * hi - dhi * dhi, 0.0));
    let centre = 0.5 * (in_lo - in_hi);
    let radius = half_across - 0.5 * (in_lo + in_hi);
    let off = across - centre;
    let span = max(half_across, 1e-6);
    if (tan_rim > 0.0) {
        let u = clamp(abs(off) / max(radius, 1e-6), 0.0, 1.0);
        let n = max(tan_rim * span / max(abs(rise), 1e-6), 1.0);
        return max(radius, 0.0) / span * (1.0 - pow(u, n));
    }
    return sqrt(max(radius * radius - off * off, 0.0)) / span;
}

// The height of one side of an edge profile, as a fraction of the rise, `s`
// pixels in from that side.
//
// `e` is the side's `EdgeShape`: the cove's width and the round's in pixels,
// the height they meet at as a fraction of the rise, and the tangent of the
// slope they meet at, zero for vertical. A side with no edge is all zeros and
// is the plateau everywhere inside it. `rise` is the shape's, in pixels and
// positive, which an angle's exponents are solved against.
//
// The cove is `meet * u^m` across its width and the round `1 - (1 - meet) *
// v^n` across its own, `v` running from 1 where they meet to 0 at the
// plateau, so each leaves its end flat. Their slopes where they meet are
// `m * meet * rise / cove` and `n * (1 - meet) * rise / round`, and setting
// both to the tangent is what solves `m` and `n`; `EdgeShape` has already
// raised the tangent so that neither is below 1. Vertical is the two
// quarter-ellipses.
fn edge_height(e: vec4<f32>, s: f32, rise: f32) -> f32 {
    let cove = e.x;
    let round = e.y;
    let meet = e.z;
    let tan_meet = e.w;
    if (s >= cove + round) {
        return 1.0;
    }
    if (s <= 0.0) {
        return 0.0;
    }
    if (s < cove) {
        if (meet <= 0.0) {
            return 0.0;
        }
        let u = s / cove;
        if (tan_meet == 0.0) {
            return meet * (1.0 - sqrt(max(1.0 - u * u, 0.0)));
        }
        let m = tan_meet * cove / max(meet * rise, 1e-6);
        return meet * pow(u, m);
    }
    if (meet >= 1.0) {
        return 1.0;
    }
    let v = 1.0 - (s - cove) / round;
    if (tan_meet == 0.0) {
        return meet + (1.0 - meet) * sqrt(max(1.0 - v * v, 0.0));
    }
    let n = tan_meet * round / max((1.0 - meet) * rise, 1e-6);
    return 1.0 - (1.0 - meet) * pow(v, n);
}

// The height of an edge profile, as a fraction of the rise, at `p` from the
// rect's centre. The four sides are at `first` in the curve texture, top,
// right, bottom, left, and after them the plateau's radius at each corner, in
// `radius`'s order.
//
// In a square-cornered quadrant a point is as high as the lowest side allows,
// which mitres two edges meeting there. In a rounded one the two sides that
// meet at its corner are read together by `corner_depth`, at one fraction of
// the way through each side's edge, and blended by the angle around the
// corner: all the one side's where the corner meets that side, all the
// other's where it meets the other. The smoothstep makes the blend's slope
// vanish at both ends, so it joins the straight runs without a crease. The
// far two sides are still the lowest-wins of their own distances, which is
// where opposite edges that reach the centre meet in a ridge.
fn edge_profile(first: u32, p: vec2<f32>, half: vec2<f32>, radius: vec4<f32>, rise: f32) -> f32 {
    let q = quadrant(first, p, half, radius, rise);
    // A square corner with no plateau radius has nowhere to turn, and mitres.
    if (q.r <= 0.0 && q.plateau <= 0.0) {
        return min(q.far, min(edge_height(q.across, q.s.x, rise), edge_height(q.along, q.s.y, rise)));
    }
    let c = corner_depth(q.s, q.r, q.w, q.plateau);
    let blend = smoothstep(0.0, 1.0, c.y);
    let near = mix(edge_height(q.across, c.x * q.w.x, rise), edge_height(q.along, c.x * q.w.y, rise), blend);
    return min(near, q.far);
}

// What an edge profile reads at a point, from the corner of the quadrant it
// is in: the edges of the two sides that meet there, the one across and the
// one along, how far in from each the point is, how deep each edge goes, the
// corner's radius and its plateau's, and the height the far two sides allow.
struct Quadrant {
    across: vec4<f32>,
    along: vec4<f32>,
    s: vec2<f32>,
    // A side with no edge is laid out as deep as the other, so the other's
    // edge turns into the cliff over the whole corner; its height is the
    // plateau's whatever depth it is read at.
    w: vec2<f32>,
    // Whether neither side has an edge, which leaves `w` nothing to take.
    bare: bool,
    r: f32,
    plateau: f32,
    far: f32,
};

fn quadrant(first: u32, p: vec2<f32>, half: vec2<f32>, radius: vec4<f32>, rise: f32) -> Quadrant {
    let top = fetch_segment(first);
    let right = fetch_segment(first + 1u);
    let bottom = fetch_segment(first + 2u);
    let left = fetch_segment(first + 3u);
    let on_right = p.x > 0.0;
    let on_bottom = p.y > 0.0;
    var q: Quadrant;
    q.across = select(left, right, on_right);
    q.along = select(top, bottom, on_bottom);
    let far_across = select(right, left, on_right);
    let far_along = select(bottom, top, on_bottom);
    q.s = half - abs(p);
    q.far = min(edge_height(far_across, 2.0 * half.x - q.s.x, rise), edge_height(far_along, 2.0 * half.y - q.s.y, rise));
    let r = select(radius.w, radius.z, on_right);
    q.r = select(select(radius.x, radius.y, on_right), r, on_bottom);
    let plateaus = fetch_segment(first + 4u);
    let plateau = select(plateaus.w, plateaus.z, on_right);
    q.plateau = select(select(plateaus.x, plateaus.y, on_right), plateau, on_bottom);
    var w = vec2<f32>(q.across.x + q.across.y, q.along.x + q.along.y);
    q.bare = w.x <= 0.0 && w.y <= 0.0;
    w = vec2<f32>(select(w.y, w.x, w.x > 0.0), select(w.x, w.y, w.y > 0.0));
    q.w = max(w, vec2<f32>(1e-3));
    return q;
}

// The most cuts a rect may have: `MAX_CUTS` in lib.rs.
const MAX_CUTS: u32 = 8u;

// A cut as the depth search reads it: how far the point is outside it, its
// edge, that edge's depth, the fillet where it crosses the rect's outline,
// and the plateau's radius there.
struct CutAt {
    d: f32,
    e: vec4<f32>,
    w: f32,
    fillet: f32,
    plateau: f32,
};

// An edge profile on a rect with cuts, where a cut's edge and a side's turn
// into each other round the fillet where the cut crosses the side.
//
// The contours are the rect's own, `t` of the way through each side's edge,
// as `corner_depth` lays them out, less each cut grown by `t` of its edge's
// depth, the two met by `meet_round` with a fillet that runs from the cut's
// `fillet` at the outline to its plateau radius at the plateau. As with a
// rounded corner's radius, the fillet may not shrink faster than the slower
// of the two outlines moves in, or a contour would pass outside the one
// before it. Each contour lies inside the one before, so whether a point is
// inside contour `t` changes once as `t` grows, and `t` is found by
// bisection. The height is the rect's at `t` and each cut's edge at `t` of
// its depth, blended by `meet_weight` round the fillet.
//
// Only the cuts within reach of the point are searched, and with none the
// height is `edge_profile`'s, exactly: a cut further off than its edge's
// depth and its fillet never comes within a fillet of the rect's contours.
fn carved_edge_profile(in: RectOut, first: u32, p: vec2<f32>, half: vec2<f32>, radius: vec4<f32>, rise: f32) -> f32 {
    let cfirst = u32(in.seed.z + 0.5);
    let count = u32(-in.seed.w + 0.5);
    var cuts: array<CutAt, MAX_CUTS>;
    var n = 0u;
    var deepest = 0.0;
    for (var i = 0u; i < count; i++) {
        let at = cfirst + 4u * i;
        let e = fetch_segment(at + 2u);
        let k = fetch_segment(at + 3u);
        let c = CutAt(cut_distance(at, in.screen), e, e.x + e.y, k.x, k.y);
        if (c.d < c.w + max(c.fillet, c.plateau)) {
            cuts[n] = c;
            n++;
            deepest = max(deepest, c.w);
        }
    }
    if (n == 0u) {
        return edge_profile(first, p, half, radius, rise);
    }
    var q = quadrant(first, p, half, radius, rise);
    // Two sides with no edge are laid out as deep as the deepest cut, so its
    // edge turns into their cliffs round the fillet.
    if (q.bare && deepest > 0.0) {
        q.w = vec2<f32>(deepest);
    }
    var lo = 0.0;
    var hi = 1.0;
    for (var j = 0; j < 20; j++) {
        let t = 0.5 * (lo + hi);
        var g = box_contour(t, q);
        for (var i = 0u; i < n; i++) {
            let c = cuts[i];
            g = meet_round(g, t * c.w - c.d, fillet_at(t, c, q));
        }
        if (g < 0.0) {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = 0.5 * (lo + hi);
    var g = box_contour(t, q);
    var h = box_height(t, q, max(-g, 0.0), rise);
    for (var i = 0u; i < n; i++) {
        let c = cuts[i];
        let b = t * c.w - c.d;
        let f = fillet_at(t, c, q);
        h = mix(h, edge_height(c.e, t * c.w, rise), meet_weight(g, b, f));
        g = meet_round(g, b, f);
    }
    return h;
}

// The signed distance, near enough, from a point to the rect's own contour
// `t` of the way through its edges: exact on the straight runs and round a
// circular corner, and with the right sign round an elliptical one, which is
// all the bisection asks of it.
fn box_contour(t: f32, q: Quadrant) -> f32 {
    if (q.r <= 0.0 && q.plateau <= 0.0) {
        return max(t * q.w.x - q.s.x, t * q.w.y - q.s.y);
    }
    let rad = max(contour_radius(t, q.r, q.w, q.plateau), vec2<f32>(1e-6));
    let e = q.s - t * q.w;
    if (e.x < rad.x && e.y < rad.y) {
        return (length((rad - e) / rad) - 1.0) * min(rad.x, rad.y);
    }
    return max(-e.x, -e.y);
}

// A cut's fillet at contour `t`: from its own at the outline to its
// plateau's radius, no faster than the slower of the two outlines it rounds
// moves in.
fn fillet_at(t: f32, c: CutAt, q: Quadrant) -> f32 {
    let slowest = min(min(q.w.x, q.w.y), c.w);
    return max(c.fillet - t * slowest, mix(c.fillet, c.plateau, t));
}

// The rect's own height at contour `t`, for a point `slack` inside that
// contour: what `edge_profile` gives on the contour itself.
//
// Round a rounded corner that is each side's edge at `t` of its depth,
// blended by the angle round the contour's corner. A square corner mitres,
// each side's edge read at the point's own distance from it, less the slack,
// so that where a cut has taken over and the point is inside the rect's
// contour, each side is still read at `t` of its depth.
fn box_height(t: f32, q: Quadrant, slack: f32, rise: f32) -> f32 {
    var near: f32;
    if (q.r <= 0.0 && q.plateau <= 0.0) {
        near = min(
            edge_height(q.across, max(t * q.w.x, q.s.x - slack), rise),
            edge_height(q.along, max(t * q.w.y, q.s.y - slack), rise),
        );
    } else {
        let off = max(t * q.w + contour_radius(t, q.r, q.w, q.plateau) - q.s, vec2<f32>(0.0));
        let blend = smoothstep(0.0, 1.0, atan2(off.y, off.x) / (0.5 * PI));
        near = mix(edge_height(q.across, t * q.w.x, rise), edge_height(q.along, t * q.w.y, rise), blend);
    }
    return min(near, q.far);
}

// The radii, across and along, of a corner's contour `t` of the way through
// edges `w` deep, for a plateau whose corner is `plateau`: for each side,
// `max(r - d, r * (1 - t) + plateau * t)`, `d` being that side's depth `t * w`.
//
// The second term runs from the outline's radius to the plateau's. The first
// is the distance's, which shrinks a pixel a pixel, and is the floor: a radius
// shrinking faster would put a contour outside the one before it.
fn contour_radius(t: f32, r: f32, w: vec2<f32>, plateau: f32) -> vec2<f32> {
    return max(vec2<f32>(r) - t * w, vec2<f32>(mix(r, plateau, t)));
}

// How far through a corner's edges a point is, as a fraction `t` of each
// side's depth, given `s`, its distances from the side across and the side
// along, `r`, the corner's radius, `w`, how deep each side's edge goes, and
// `plateau`, the radius the plateau's corner is to have. Returns `t`, and in
// `y` where around the corner the point is, 0 on the side across and 1 on the
// side along.
//
// **Not the distance from the outline.** The contours of distance into a
// corner of radius `r` are arcs of radius `r - d`, which come to a point once
// `d` passes `r`, so an edge deeper than its corner's radius mitred. Nor one
// distance for both sides, since two sides' edges need not be equally deep.
// The contour `t` of the way in is the rounded rect inset by `t * w` from each
// side, with a quarter-ellipse at the corner whose radius across and along is
// `contour_radius`. With no plateau radius, where an edge fits in the corner
// that is `r - d`, the distance, exactly; where it does not, the radius
// shrinks in proportion and reaches zero only at the plateau, where the edge
// has flattened and a point in the outline has no slope to crease. With one,
// it runs to the plateau's radius instead, so the plateau is rounded and even
// a square corner sweeps round rather than mitring. The price is a corner
// whose edge is wider along the diagonal than along the sides, and so gentler.
//
// With the offset from the contour's centre clamped to the corner's quadrant
// the test of which side of contour `t` a point is on holds for its straight
// runs too, and moves one way as `t` grows, so `t` is found by bisection.
// Twenty halvings is a millionth of the edge. Past the corner's square a
// point is on a straight run, and only the corner pays for the search.
fn corner_depth(s: vec2<f32>, r: f32, w: vec2<f32>, plateau: f32) -> vec2<f32> {
    // A contour's corner is centred no further in than the outline's or the
    // plateau's.
    let reach = max(vec2<f32>(r), w + plateau);
    if (s.x >= reach.x) {
        return vec2<f32>(min(s.y / w.y, 1.0), 1.0);
    }
    if (s.y >= reach.y) {
        return vec2<f32>(min(s.x / w.x, 1.0), 0.0);
    }
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 0; i < 20; i++) {
        let t = 0.5 * (lo + hi);
        let rad = max(contour_radius(t, r, w, plateau), vec2<f32>(1e-6));
        let off = max(t * w + rad - s, vec2<f32>(0.0)) / rad;
        if (dot(off, off) < 1.0) {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = 0.5 * (lo + hi);
    let off = max(t * w + contour_radius(t, r, w, plateau) - s, vec2<f32>(0.0));
    return vec2<f32>(t, atan2(off.y, off.x) / (0.5 * PI));
}

struct RectTargets {
    @location(0) albedo: vec4<f32>,
    // R elevation, G roughness, B dim, A coverage.
    //
    // `emissive` used to sit in G as a scalar multiplier on the albedo, which
    // is why a surface could be paint or light and not both. It is a colour of
    // its own now and has a whole target; `dim` moved up into the slot it
    // vacated, and the target that carried `dim` carries the material terms.
    @location(1) gbuffer: vec4<f32>,
    // R metallic, G specular, B clearcoat, A coverage.
    //
    // Full. Grain moving to a pass of its own left B spare, and the clearcoat
    // took it, so the next per-surface term needs a fifth attachment or a
    // second pass like the grain's.
    @location(2) material: vec4<f32>,
    // RGB the light this surface makes, premultiplied; A coverage.
    //
    // Three channels rather than the one scalar it replaced, which is what
    // forced the relayout: albedo and emission are independent terms of the
    // rendering equation and the buffer has to carry both. The lens factor
    // that used to live here is gone with the model that needed it.
    @location(3) emission: vec4<f32>,
};

// The grain, written by a second pass over the same instances.
//
// Twelve payload channels across four attachments is the ceiling: eight bytes
// each is exactly the 32 the downlevel limit allows, and every attachment
// spends its alpha on coverage because the whole buffer is alpha-blended.
// Emission growing from one channel to three cost one more than that, and
// grain is what moved -- it is two channels where `dim` is one, so shifting it
// buys a spare, and anisotropy is the thing a whole frame most often has none
// of -- so a frame that uses no brushed material skips this pass whole.
//
// The target is pooled between frames, so after a skip it still holds the
// previous frame's grain. The deferred pass therefore binds a single zeroed
// texel in its place, and zero grain is exactly isotropic. See
// `a_pooled_target_carries_nothing_from_the_frame_before`.
struct GrainTargets {
    // RG the grain vector, B spare, A coverage.
    @location(0) aniso: vec4<f32>,
    // R the coat's roughness, G sheen, B the sheen's roughness, A coverage.
    // The coat's amount is in the main pass's `material`, where it was first.
    @location(1) layers: vec4<f32>,
};

// What the layers target takes of a surface's slot.
fn layers_out(slot: f32, alpha: f32) -> vec4<f32> {
    let l = layer(slot);
    return vec4<f32>(l.y, l.z, l.w, alpha);
}

// A surface's grain as a vector the blender can average: its direction at
// double angle, scaled by how strong the grain is.
//
// **Double angle because a grain is an orientation, not a heading.** At plain
// angle a horizontal grain is 0 and its own equal is PI, so an antialiased edge
// between two identical brushed panels would average them to PI/2 -- a grain
// perpendicular to both. Doubling makes the two coincide. It also gives the
// right answer where they genuinely differ: two grains at right angles average
// to zero length, which is no grain, which is what crossed brushing looks like.
//
// `grain.x` is the strength, and **its sign selects the mode**: positive means
// a fixed direction at `grain.y` radians, negative means radial about the point
// `grain.zw`, which is what a lathe leaves on a knob cap. Nothing downstream
// sees the mode -- what reaches the target is the resolved vector -- so the
// buffer holds no flag to be blended into nonsense.
fn grain_vector(grain: vec4<f32>, screen: vec2<f32>) -> vec2<f32> {
    let strength = abs(grain.x);
    if (grain.x >= 0.0) {
        let doubled = grain.y * 2.0;
        return vec2<f32>(cos(doubled), sin(doubled)) * strength;
    }
    // The grain runs around the centre, so it is perpendicular to the offset --
    // a quarter turn, which at double angle is a half turn. Doubling a vector's
    // angle needs no trig: cos 2a is (x^2 - y^2) / r^2 and sin 2a is 2xy / r^2,
    // and negating both is the half turn.
    let offset = screen - grain.zw;
    let r2 = dot(offset, offset);
    let turned =
        vec2<f32>(offset.y * offset.y - offset.x * offset.x, -2.0 * offset.x * offset.y);
    // Dead centre the grain has no direction, which is true of a turned cap.
    return select(vec2<f32>(0.0), turned / r2 * strength, r2 > 1e-6);
}


// Recover a surface property from the coverage-weighted value in the buffer.
//
// **The G-buffer holds two different kinds of quantity and only one of them is
// an average.** Where coverage reaches 1 -- anywhere over an opaque backdrop,
// which is most of a UI -- the blender leaves a genuine weighted average of the
// surfaces that covered the pixel, and that is what the shading wants. Where it
// does not, the blender has mixed the surface with the *clear* value instead,
// and what sits in the channel is the property scaled by coverage rather than
// the property. Shading that directly applies the coverage once, and then the
// premultiplied albedo applies it again.
//
// Emission is where it showed: `albedo * emissive` with the coverage in both
// factors is `a^2`, so a half-covered emitter over the background emitted a
// quarter. `a_partly_transparent_emitter_emits_in_proportion_to_its_alpha`
// could not see it, because it measures over an *opaque* backdrop to hold the
// albedo still -- which is exactly the case where coverage is 1 and there is
// nothing to undo. A metal dims the same way, its base colour being its
// reflectance: `f0` and `metallic` each carry the coverage.
//
// So the properties are unmixed here, shaded at full strength, and the coverage
// re-applied once to the finished radiance. `cleared` is the value the target
// was cleared to, which is 0 for most channels and 1 for the two that describe
// an untouched pixel as undimmed and fully reflective.
//
// The elevation channel is deliberately *not* run through this. It is a height
// field over the whole screen rather than a property of a surface, its clear
// value of 0 is the true height of the background, and the normal is a finite
// difference across neighbouring texels whose coverage is their own. Unmixing
// it would turn the soft ramp at an antialiased edge into a one-texel cliff.
fn unmix(v: f32, coverage: f32, cleared: f32) -> f32 {
    return (v - cleared * (1.0 - coverage)) / max(coverage, 1e-4);
}

// The same, for a colour. Emission is three channels now, and all three were
// blended against the same coverage.
fn unmix3(v: vec3<f32>, coverage: f32, cleared: f32) -> vec3<f32> {
    return (v - vec3<f32>(cleared) * (1.0 - coverage)) / max(coverage, 1e-4);
}

// Everything both rect passes must agree on: the clip, the coverage, and the
// alpha the blender will weight by. Shared rather than copied, because the
// deferred pass unmixes the grain by the *albedo* target's coverage and the two
// have to be the same number to the bit.
// The band's grain, rebuilt from the two lanes it travels in.
//
// Strength and angle are the band's own; the centre a radial grain turns about
// is the rect's, which both surfaces share. Four varyings for two numbers is
// what the downlevel limit could not pay for.
//
// The centre is worked out from the rect rather than taken from the face's
// `grain.zw`, which holds it only when the *face* is radial. A turned band on
// a face brushed straight used to turn about the screen's corner.
fn border_grain_of(in: RectOut) -> vec4<f32> {
    let centre = in.screen - in.frame.xy + in.frame.zw * 0.5;
    return vec4<f32>(in.border_material.w, in.border_emission.w, centre);
}

// Whether this fragment is in the border band rather than on the face.
//
// Both rect passes ask, because the band is a surface of its own: the grain
// pass writes the band's grain where the colour pass writes the band's albedo,
// and a rim of brushed metal on a plastic face needs them to agree.
fn in_border(in: RectOut, d: f32) -> bool {
    return in.grad.w > 0.0 && d > -in.grad.w;
}

// A brush at `p`, measured from the corner of the box it spans, `size`: `from`
// at one side, `to` at the other, along `dir`. A solid has no direction and is
// `start` everywhere.
//
// Every primitive paints through this, so a gradient on a border, a label or a
// path runs exactly as it does on a face.
fn brush_at(start: vec4<f32>, to: vec4<f32>, dir: vec2<f32>, p: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    if (all(dir == vec2<f32>(0.0))) {
        return start;
    }
    // The box projects onto the direction over `extent`, centred on its middle.
    let extent = max(abs(dir.x) * size.x + abs(dir.y) * size.y, 1e-6);
    let t = clamp(dot(p - size * 0.5, dir) / extent + 0.5, 0.0, 1.0);
    // Exactly the shared alpha where the two ends share one, which `mix`
    // need not give: an opaque gradient is opaque, which `occluder_vs` relies
    // on.
    let c = mix(start, to, t);
    return vec4<f32>(c.rgb, select(c.a, start.a, start.a == to.a));
}

fn unpack_colour(a: u32, b: u32) -> vec4<f32> {
    return vec4<f32>(unpack2x16unorm(a), unpack2x16unorm(b));
}

// The albedo of whichever of a rect's two surfaces this fragment is on. Both
// span the rect, so a band's gradient lines up with the face's.
fn rect_brush(in: RectOut, on_band: bool) -> vec4<f32> {
    if (on_band) {
        let to = unpack_colour(in.band.x, in.band.y);
        return brush_at(in.border_color, to, unpack2x16snorm(in.band.z), in.frame.xy, in.frame.zw);
    }
    let start = unpack_colour(in.face.x, in.face.y);
    let to = unpack_colour(in.face.z, in.face.w);
    return brush_at(start, to, in.grad.xy, in.frame.xy, in.frame.zw);
}

// The distance coverage is taken from, given `d`, the distance to the rect.
//
// For a column series the rect is the series' box and the outline is the
// column under the fragment, found in the curve texture. Columns tile the box
// along x with their inner edges on whole pixels, so the column a pixel's
// centre falls in is the only one that covers any of it, and one lookup is the
// whole answer. Every other term is laid over the box, which is what makes a
// series one surface rather than a row of them.
fn shape_distance(in: RectOut, d: f32) -> f32 {
    // A negative count is a rect's cuts, which `carved` has applied to `d`.
    if (in.seed.w <= 0.0) {
        return d;
    }
    let count = i32(in.seed.w + 0.5);
    let first = u32(in.seed.z + 0.5);
    // A rounded inner edge is within half a pixel of where the even split
    // puts it, and a column is at least a pixel wide, so the guess is at most
    // one column out.
    var i = clamp(i32(floor(in.frame.x * f32(count) / in.frame.z)), 0, count - 1);
    var c = fetch_segment(first + u32(i));
    if (in.screen.x < c.x && i > 0) {
        i -= 1;
        c = fetch_segment(first + u32(i));
    } else if (in.screen.x >= c.z && i < count - 1) {
        i += 1;
        c = fetch_segment(first + u32(i));
    }
    let half = (c.zw - c.xy) * 0.5;
    return sd_round_rect(in.screen - c.xy - half, half, vec4<f32>(0.0));
}

// The signed distance to a cut, at `at` in the curve texture: its outline as
// left, top, right, bottom, then its radii. Negative inside the cut.
fn cut_distance(at: u32, screen: vec2<f32>) -> f32 {
    let c = fetch_segment(at);
    let half = (c.zw - c.xy) * 0.5;
    return sd_round_rect(screen - c.xy - half, half, fetch_segment(at + 1u));
}

// The rect's own distance `d` with its cuts taken out, which is what its
// coverage, its band and every profile shaped on the distance read.
//
// A rect with cuts carries the first in `seed.z` and how many, negated, in
// `seed.w`, the lanes a series' columns take. Four entries each: see
// `cut_lanes` in lib.rs. The greater of two distances is exact inside both
// shapes, which is all a profile reads, and a bound outside them, which the
// one pixel of antialiasing does not notice; with a fillet, the corner where
// they cross is rounded by `meet_round`.
fn carved(in: RectOut, d: f32) -> f32 {
    if (in.seed.w >= 0.0) {
        return d;
    }
    let first = u32(in.seed.z + 0.5);
    let count = u32(-in.seed.w + 0.5);
    var out = d;
    for (var i = 0u; i < count; i++) {
        let at = first + 4u * i;
        out = meet_round(out, -cut_distance(at, in.screen), fetch_segment(at + 3u).x);
    }
    return out;
}

// The intersection of two shapes by their signed distances `a` and `b`, with
// the convex corner where their outlines cross rounded to radius `f`: the
// greater of the two, except within `f` of both, where it is the distance
// from a circle of radius `f` tangent to both. Zero is the plain greater,
// which a fillet of zero must be exactly, since a cut with none is that.
fn meet_round(a: f32, b: f32, f: f32) -> f32 {
    if (f <= 0.0) {
        return max(a, b);
    }
    let u = max(vec2<f32>(f + a, f + b), vec2<f32>(0.0));
    return min(-f, max(a, b)) + length(u);
}

// Where a point is around the rounded corner `meet_round` makes, 0 where it
// is on `a`'s outline and 1 on `b`'s, smoothstepped as a rounded corner's
// blend is so it leaves both without a crease. Past the corner it is
// whichever outline is the nearer, and with no fillet always that.
fn meet_weight(a: f32, b: f32, f: f32) -> f32 {
    let u = max(vec2<f32>(f + a, f + b), vec2<f32>(0.0));
    if (f > 0.0 && u.x + u.y > 0.0) {
        return smoothstep(0.0, 1.0, atan2(u.y, u.x) / (0.5 * PI));
    }
    return select(0.0, 1.0, b > a);
}

// The highest the cuts' edges let a point be, as a fraction of the rise: each
// cut's edge is measured in from the cut, and the lowest wins, as it does
// between a rect's own square-cornered sides. A cut with no edge allows the
// whole rise.
fn cut_height(in: RectOut, rise: f32) -> f32 {
    var h = 1.0;
    if (in.seed.w >= 0.0) {
        return h;
    }
    let first = u32(in.seed.z + 0.5);
    let count = u32(-in.seed.w + 0.5);
    for (var i = 0u; i < count; i++) {
        let at = first + 4u * i;
        let e = fetch_segment(at + 2u);
        if (e.x + e.y > 0.0) {
            h = min(h, edge_height(e, cut_distance(at, in.screen), rise));
        }
    }
    return h;
}

fn rect_alpha(in: RectOut) -> f32 {
    if (in.screen.x < in.clip.x || in.screen.y < in.clip.y
        || in.screen.x > in.clip.x + in.clip.z || in.screen.y > in.clip.y + in.clip.w) {
        discard;
    }
    let half = in.frame.zw * 0.5;
    let d = carved(in, sd_round_rect(in.frame.xy - half, half, in.radius));
    let coverage = clamp(0.5 - shape_distance(in, d), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }
    return rect_brush(in, in_border(in, d)).a * coverage;
}

@fragment
fn rect_grain_fs(in: RectOut) -> GrainTargets {
    let a = rect_alpha(in);
    let half = in.frame.zw * 0.5;
    var grain = in.grain;
    var slot = in.emission.w;
    if (in_border(in, carved(in, sd_round_rect(in.frame.xy - half, half, in.radius)))) {
        grain = border_grain_of(in);
        slot = in.grad.z;
    }
    var out: GrainTargets;
    out.aniso = vec4<f32>(grain_vector(grain, in.screen), 0.0, a);
    out.layers = layers_out(slot, a);
    return out;
}

@fragment
fn rect_fs(in: RectOut) -> RectTargets {
    // Outside the clip in force where this command was emitted.
    if (in.screen.x < in.clip.x || in.screen.y < in.clip.y
        || in.screen.x > in.clip.x + in.clip.z || in.screen.y > in.clip.y + in.clip.w) {
        discard;
    }

    let half = in.frame.zw * 0.5;
    let p = in.frame.xy - half;
    let d = carved(in, sd_round_rect(p, half, in.radius));

    // One-pixel analytic antialiasing on the outline.
    let coverage = clamp(0.5 - shape_distance(in, d), 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }

    let on_band = in_border(in, d);
    let color = rect_brush(in, on_band);

    // Border, drawn inside the edge. It is a second surface on this rect, so
    // every term of it swaps: what it reflects, what it is made of, and what
    // it makes.
    var emission = in.emission.rgb;
    var roughness = in.surface.y;
    var metallic = in.misc.z;
    var specular = in.misc.w;
    var slot = in.emission.w;
    var angle = in.grain.y;
    if (on_band) {
        emission = in.border_emission.rgb;
        roughness = in.border_material.x;
        metallic = in.border_material.y;
        specular = in.border_material.z;
        slot = in.grad.z;
        angle = in.border_emission.w;
    }
    let clearcoat = layer(slot).x;

    // Distance inward from the edge, which is what every profile shapes on.
    //
    // A profile ramps between two heights: `plane`, the surface this shape is
    // sitting on, and `base`, where the shape arrives. `rise` is the shape's
    // own relief, and it is what the node asked for -- the sum of the two used
    // to be scaled from zero instead, so a raised parent was multiplied by the
    // shape along with the child and a shape's edge always fell to the
    // backdrop. A dome inside a panel dipped below the panel at its rim, and a
    // child whose elevation cancelled its parent's came out flat.
    let inward = max(-d, 0.0);
    let base = in.surface.x;
    let plane = in.surface.z;
    let rise = base - plane;
    let kind = u32(in.surface.w + 0.5);
    let param = max(in.misc.x, 1e-6);
    var elevation = base;
    if (kind == 1u) {
        // Dome: a hemisphere over the inscribed extent, meeting the plane at
        // the rim and reaching `base` at the summit.
        let t = clamp(inward / max(min(half.x, half.y), 1e-6), 0.0, 1.0);
        elevation = plane + rise * sqrt(max(t * (2.0 - t), 0.0));
    } else if (kind == 2u) {
        // Bevel: ramps off the plane over `param` pixels.
        elevation = plane + rise * clamp(inward / param, 0.0, 1.0);
    } else if (kind == 3u) {
        // Groove: an undercut, twice as far from the plane at the edge as its
        // floor is.
        elevation = plane + rise * (2.0 - clamp(inward / param, 0.0, 1.0));
    } else if (kind == 4u) {
        // Dome with a rim angle: `1 - (r/R)^n`, with `n` solved so the tangent
        // at the rim is the one that was asked for.
        //
        // A half-ellipsoid cannot do this. Its rim is vertical whatever its
        // height, because `sqrt(1 - u*u)` has an infinite tangent at `u = 1`,
        // and no elevation softens it -- which is fine for a shallow dome,
        // where the wall is one pixel and reads as an edge, and is a hard dark
        // band on a tall one. This family has a finite tangent of `n*rise/R`
        // and is a cone at `n = 1`, a paraboloid at 2, a flat top with a
        // rolled edge above that.
        //
        // `n` below 1 would put a spike at the centre rather than a summit, so
        // the shallowest this reaches is the cone, and an angle under
        // `atan(rise/R)` is met with it.
        let radius = max(min(half.x, half.y), 1e-6);
        let u = 1.0 - clamp(inward / radius, 0.0, 1.0);   // r/R
        let n = max(param * radius / max(abs(rise), 1e-6), 1.0);
        elevation = plane + rise * (1.0 - pow(u, n));
    } else if (kind == 5u || kind == 6u) {
        // Cylinder, horizontal as kind 5 and vertical as 6. The corners a
        // point is between are the two at its end of the axis, on the low and
        // the high side across it. The parameter is the tangent of the rim
        // angle, or zero for a vertical rim.
        let r = in.radius;   // tl, tr, br, bl
        let tan_rim = in.misc.x;
        if (kind == 5u) {
            let right = p.x > 0.0;
            elevation = plane + rise * lathe(p.x, p.y, half.x, half.y,
                select(r.x, r.y, right), select(r.w, r.z, right), tan_rim, rise);
        } else {
            let bottom = p.y > 0.0;
            elevation = plane + rise * lathe(p.y, p.x, half.y, half.x,
                select(r.x, r.w, bottom), select(r.y, r.z, bottom), tan_rim, rise);
        }
    } else if (kind == 7u) {
        // Edge: a shaped edge per side around a plateau. The parameter is
        // where the sides are in the curve texture.
        if (in.seed.w < 0.0) {
            elevation = plane + rise * carved_edge_profile(in, u32(in.misc.x + 0.5), p, half, in.radius, abs(rise));
        } else {
            elevation = plane + rise * edge_profile(u32(in.misc.x + 0.5), p, half, in.radius, abs(rise));
        }
    }

    // A cut's edge, where it is lower than the profile. Every profile but
    // the edge and the cylinder already slopes into a cut, being shaped on
    // the carved distance; the cylinder does not, and stops at the cut as a
    // cliff unless it has an edge of its own. An edge profile has taken its
    // cuts' edges in already. Taken only below the full rise, so a groove's
    // undercut, which is above it, is left alone clear of a cut.
    let cut = select(cut_height(in, abs(rise)), 1.0, kind == 7u);
    if (cut < 1.0 && rise != 0.0) {
        elevation = plane + rise * min((elevation - plane) / rise, cut);
    }

    // The texture is anchored at the rect's corner, so it moves with the
    // rect, and turns about its centre, as a radial grain does.
    let surface = textured(slot, Surface(color.rgb, roughness, elevation), in.frame.xy, half, angle, in.seed.x);

    // The G-buffer carries *quantities* -- an elevation in pixels, an emission
    // strength, a material index -- not colours, and it is alpha-blended like
    // the albedo target. `ALPHA_BLENDING` computes `src * src.a + dst * (1-a)`,
    // which is already the coverage-weighted average these channels want, so
    // they are written **straight**. Premultiplying them here applied the alpha
    // a second time: an emitter at half alpha came out at a quarter strength,
    // and every antialiased edge lost its relief and its material id along with
    // it. `a_partly_transparent_emitter_emits_in_proportion_to_its_alpha` pins
    // it, and had to measure in linear light with a non-clipping emission --
    // through the sRGB encode, or above 1.0, the ratio is not a ratio.
    let a = color.a * coverage;
    var out: RectTargets;
    out.albedo = vec4<f32>(surface.albedo, a);
    out.gbuffer = vec4<f32>(surface.elevation, surface.roughness, in.misc.y, a);
    out.material = vec4<f32>(metallic, specular, clearcoat, a);
    out.emission = vec4<f32>(emission, a);
    return out;
}

// ---------------------------------------------------------------------------
// Pass 2 and 3: fullscreen
// ---------------------------------------------------------------------------

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn fullscreen_vs(@builtin(vertex_index) vi: u32) -> FsOut {
    // One oversized triangle; cheaper than a quad and has no diagonal seam.
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: FsOut;
    out.uv = uv;
    out.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.pos.y = -out.pos.y;
    return out;
}

// What the main pass's targets are cleared to, written over a scissored
// region rather than the whole target: a redraw of part of a retained frame
// starts that part from nothing, as a whole frame starts from a clear. Must
// match the clear values in `render_composed`.
@fragment
fn clear_fs(in: FsOut) -> RectTargets {
    var out: RectTargets;
    out.albedo = vec4<f32>(0.0);
    out.gbuffer = vec4<f32>(0.0, 0.0, 1.0, 0.0);
    out.material = vec4<f32>(0.0);
    out.emission = vec4<f32>(0.0);
    return out;
}

// The same for the layers pass's targets.
@fragment
fn clear_grain_fs(in: FsOut) -> GrainTargets {
    var out: GrainTargets;
    out.aniso = vec4<f32>(0.0);
    out.layers = vec4<f32>(0.0);
    return out;
}

@group(1) @binding(0) var albedo_tex: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_tex: texture_2d<f32>;
@group(1) @binding(2) var tex_sampler: sampler;
@group(1) @binding(4) var material_tex: texture_2d<f32>;
@group(1) @binding(5) var emission_tex: texture_2d<f32>;
@group(1) @binding(6) var aniso_tex: texture_2d<f32>;
// The coat's roughness and the sheen, from the layers pass, or the same zero
// texel as `aniso_tex` when the frame has no coat or sheen to read.
@group(1) @binding(8) var layers_tex: texture_2d<f32>;
// The split sum's scale and bias, `n_dot_v` across and roughness down. See
// `env_brdf`.
@group(1) @binding(7) var dfg_tex: texture_2d<f32>;
// The top of the bloom chain, for `output_fs`; a zeroed texel everywhere else.
@group(1) @binding(9) var bloom_tex: texture_2d<f32>;

const PI: f32 = 3.14159265;

// Split a GGX roughness into the two the grain runs along and across.
//
// Burley's mapping. The grain *spends* the lobe's width rather than adding any:
// `ax * ay` is `a * a` whatever the strength, so a brushed surface stretches its
// highlight without also becoming brighter. Must match `anisotropy_axes` in
// `fairlightui-core::lighting`.
fn anisotropy_axes(a: f32, anisotropy: f32) -> vec2<f32> {
    let aspect = sqrt(1.0 - 0.9 * clamp(anisotropy, 0.0, 1.0));
    return vec2<f32>(a / aspect, a * aspect);
}

// Anisotropic GGX, given the half vector resolved along the grain, across it,
// and along the normal.
//
// An exact generalisation of the isotropic form, which is why this runs on
// every fragment rather than behind a branch. Written so it needs no guard:
// `q` is at least about one for any width under one. Must match
// `d_ggx_aniso` in `fairlightui-core::lighting`, which says what the guarded
// form it replaced was costing.
fn d_ggx_aniso(h_dot_t: f32, h_dot_b: f32, n_dot_h: f32, ax: f32, ay: f32) -> f32 {
    let q = (h_dot_t / ax) * (h_dot_t / ax) + (h_dot_b / ay) * (h_dot_b / ay) + n_dot_h * n_dot_h;
    return 1.0 / (PI * ax * ay * q * q);
}

// The tangent of the sun's angular radius, the smallest the key is taken to
// be. Must match `SUN_TAN` in `fairlightui-core::lighting`.
const SUN_TAN: f32 = 0.0047;

// The studio every surface reflects besides the key, in multiples of the
// rig's ambient, along the reflected direction `r` for a lobe of GGX width
// `a`. A bright sweep on the key's side, a floor opposite and a bounce card
// behind the camera, each as the rig says, prefiltered by widening its
// steps. Must match `studio` in `fairlightui-core::lighting`.
fn studio(r: vec3<f32>, a: f32) -> f32 {
    let len = length(globals.key_dir.xy);
    let bearing = select(vec2<f32>(0.0, -1.0), globals.key_dir.xy / max(len, 1e-6), len > 1e-4);
    let along = dot(r.xy, bearing);
    let width = 0.03 + a;
    let sweep = globals.studio_floor + (globals.studio_sweep - globals.studio_floor)
        * smoothstep(-width, width, along - globals.studio_horizon);
    let card = smoothstep(0.7 - 0.7 * a, 1.0, r.z);
    return mix(sweep, globals.studio_card, card);
}

// The split sum's scale and bias on f0, from the table integrated from this
// model's own lobe, bilinearly between its cells. Read texel by texel rather
// than sampled: it is `f32`, which not every adapter filters, and the CPU
// preview does the same arithmetic. Must match `env_brdf` in
// `fairlightui-core::lighting`.
fn env_brdf(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let last = f32(textureDimensions(dfg_tex).x - 1u);
    let f = vec2<f32>(clamp(n_dot_v, 0.0, 1.0), clamp(roughness, 0.0, 1.0)) * last;
    let i0 = vec2<u32>(floor(f));
    let i1 = min(i0 + vec2<u32>(1u), vec2<u32>(u32(last)));
    let t = f - floor(f);
    let a = textureLoad(dfg_tex, vec2<u32>(i0.x, i0.y), 0).rg;
    let b = textureLoad(dfg_tex, vec2<u32>(i1.x, i0.y), 0).rg;
    let c = textureLoad(dfg_tex, vec2<u32>(i0.x, i1.y), 0).rg;
    let d = textureLoad(dfg_tex, vec2<u32>(i1.x, i1.y), 0).rg;
    return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
}

// The sheen's directional albedo, from the same texture's third channel, read
// the same way. Must match `sheen_albedo` in `fairlightui-core::lighting`.
fn sheen_albedo(roughness: f32, n_dot_v: f32) -> f32 {
    let last = f32(textureDimensions(dfg_tex).x - 1u);
    let f = vec2<f32>(clamp(n_dot_v, 0.0, 1.0), clamp(roughness, 0.0, 1.0)) * last;
    let i0 = vec2<u32>(floor(f));
    let i1 = min(i0 + vec2<u32>(1u), vec2<u32>(u32(last)));
    let t = f - floor(f);
    let a = textureLoad(dfg_tex, vec2<u32>(i0.x, i0.y), 0).b;
    let b = textureLoad(dfg_tex, vec2<u32>(i1.x, i0.y), 0).b;
    let c = textureLoad(dfg_tex, vec2<u32>(i0.x, i1.y), 0).b;
    let d = textureLoad(dfg_tex, vec2<u32>(i1.x, i1.y), 0).b;
    return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
}

// The least sheen roughness the lobe is evaluated at. Must match
// `SHEEN_ROUGHNESS_MIN` in `fairlightui-core::lighting`.
const SHEEN_ROUGHNESS_MIN: f32 = 0.07;

// Estevez and Kulla's "Charlie" fibres: brightest where the half vector lies
// in the surface, which is at grazing. Must match `d_charlie`.
fn d_charlie(n_dot_h: f32, roughness: f32) -> f32 {
    let r = clamp(roughness, SHEEN_ROUGHNESS_MIN, 1.0);
    let inv = 1.0 / (r * r);
    let sin2 = max(1.0 - n_dot_h * n_dot_h, 1e-6);
    return (2.0 + inv) * pow(sin2, 0.5 * inv) / (2.0 * PI);
}

// Their fit to the fibres' lambda. Must match `charlie_lambda`.
fn charlie_l(x: f32, a: f32) -> f32 {
    let t = (1.0 - a) * (1.0 - a);
    return mix(21.5473, 25.3245, t) / (1.0 + mix(3.82987, 3.32435, t) * pow(max(x, 1e-6), mix(0.19823, 0.16801, t)))
        + mix(-1.97760, -1.27393, t) * x
        + mix(-4.32054, -4.85967, t);
}

fn charlie_lambda(cos_theta: f32, a: f32) -> f32 {
    if (cos_theta < 0.5) {
        return exp(charlie_l(cos_theta, a));
    }
    return exp(2.0 * charlie_l(0.5, a) - charlie_l(1.0 - cos_theta, a));
}

// The fibres' shadowing of each other, held to at most one. Must match
// `v_charlie`.
fn v_charlie(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = clamp(roughness, SHEEN_ROUGHNESS_MIN, 1.0);
    let a = r * r;
    let lv = charlie_lambda(n_dot_v, a);
    let ll = charlie_lambda(n_dot_l, a);
    return min(1.0 / max((1.0 + lv + ll) * 4.0 * n_dot_v * n_dot_l, 1e-6), 1.0);
}

// A sheen's colour over `albedo`: its hue at full value, halfway to white.
// Must match `sheen_tint`.
fn sheen_tint(albedo: vec3<f32>) -> vec3<f32> {
    let peak = max(albedo.r, max(albedo.g, albedo.b));
    if (peak <= 1e-4) {
        return vec3<f32>(1.0);
    }
    return vec3<f32>(0.5) + 0.5 * clamp(albedo / peak, vec3<f32>(0.0), vec3<f32>(1.0));
}

// How much to scale a specular lobe by for the light one bounce loses: the
// table's scale plus bias is the single-scatter albedo at f0 = 1. Must match
// `energy_compensation` in `fairlightui-core::lighting`.
fn energy_compensation(f0: vec3<f32>, ab: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(1.0) + f0 * (1.0 / max(ab.x + ab.y, 1e-3) - 1.0);
}

// Height-correlated Smith visibility for GGX of width `a`, the shadowing over
// `4 n_dot_v n_dot_l`. Must match `v_smith` in `fairlightui-core::lighting`.
fn v_smith(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let a2 = a * a;
    let lv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let ll = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / max(lv + ll, 1e-6);
}

// The clearcoat: a clear lacquer of an index of about 1.5, and its roughness
// unless the material says otherwise. Must match `CLEARCOAT_ROUGHNESS` and
// `CLEARCOAT_F0` in `fairlightui-core::lighting`.
const CLEARCOAT_F0: f32 = 0.04;

// How much of an emitter's requested drive this display can actually give.
//
// Applied here rather than on the CPU, because capping it before the G-buffer
// throws away what bloom exists to spend: on an SDR panel every request above
// 1.3 arrives as 1.3, so a 6x indicator and a 12x alarm become the same pixel
// and nothing downstream can tell them apart again. Mirrors
// `OutputTransform::grant_emission`.
fn grant_emission(strength: f32) -> f32 {
    let over = strength - 1.0;
    if (over <= 0.0) {
        return strength;
    }
    let budget = (globals.headroom - 1.0) + SDR_EMISSION_ALLOWANCE;
    return 1.0 + min(over, budget);
}

// The same grant, decided on the peak channel so a hue survives being turned
// down. Per channel would grant the dim ones fully and the bright one partly,
// which is a desaturation -- the thing the grant exists to avoid.
fn grant_emission3(c: vec3<f32>) -> vec3<f32> {
    let peak = max(c.r, max(c.g, c.b));
    if (peak <= 0.0) {
        return c;
    }
    return c * (grant_emission(peak) / peak);
}

// The elevation field averaged over a disc about `radius` target pixels
// across, from the pyramid `deferred_fs` binds where other passes have `lit`.
//
// A level of the pyramid is the field halved that many times, so a texel of
// level L averages 2^L pixels and the level for a radius is its log. Between
// levels the sampler blends, which is what makes every radius available rather
// than only the doublings.
fn height_around(uv: vec2<f32>, radius: f32) -> f32 {
    let lod = clamp(log2(max(radius, 1.0)), 0.0, globals.height_levels - 1.0);
    return textureSampleLevel(lit_tex, tex_sampler, uv, lod).r;
}

// The elevation field as the pyramid's first level: the G-buffer's own
// channel, copied out so it can be halved -- twice, since R is halved by
// averaging and G by taking the highest. See `height_down_fs`.
@fragment
fn height_fs(in: FsOut) -> @location(0) vec4<f32> {
    let h = textureSample(gbuffer_tex, tex_sampler, in.uv).r;
    return vec4<f32>(h, h, 0.0, 1.0);
}

// One level of the elevation pyramid from the one below: R the average,
// which is what occlusion and the shadow's march read, and G the highest,
// which is what lets the march be skipped where nothing could cast.
//
// The highest is taken over three by three rather than two by two: an odd
// level's last row and column belong to no block of two, and the max must
// never miss a texel, where the average only blurs.
@fragment
fn height_down_fs(in: FsOut) -> @location(0) vec4<f32> {
    let average = textureSample(lit_tex, tex_sampler, in.uv).r;
    let size = vec2<i32>(textureDimensions(lit_tex));
    let p = vec2<i32>(in.pos.xy) * 2;
    var highest = -1e30;
    for (var y = 0; y < 3; y = y + 1) {
        for (var x = 0; x < 3; x = x + 1) {
            highest = max(highest, textureLoad(lit_tex, min(p + vec2<i32>(x, y), size - 1), 0).g);
        }
    }
    return vec4<f32>(average, highest, 0.0, 1.0);
}

// How much of the sky a point at height `h` sees, 0 to 1, darkened by
// `ao_strength`.
//
// A point is occluded by how far it sits below the average height around it,
// measured at five radii doubling from `ao_radius`. Each measure is that depth
// over its radius -- the slope of the bank around it at that scale -- and the
// steepest is taken, so a crease is dark from its closest measure and a tall
// step still reaches out through its wider ones. A taller step therefore
// darkens further out, and because each measure is an average rather than a
// sample, softly: the extent and the blur both follow the height, and nothing
// is directional, because the sky is not.
//
// The steepest rather than the mean: a mean of five let the four wider
// measures, which see little of a small step, dilute the one that sees it
// best, and the foot of a 5px step lost most of its darkening.
fn ambient_visibility(uv: vec2<f32>, h: f32) -> f32 {
    var occ = 0.0;
    for (var k = 0; k < 5; k = k + 1) {
        let r = globals.ao_radius * exp2(f32(k));
        occ = max(occ, (height_around(uv, 2.0 * r) - h) / max(r, 1e-4));
    }
    return 1.0 - clamp(occ, 0.0, 1.0) * globals.ao_strength;
}

// How much of the key a point at height `h` sees, 0 to 1, before
// `shadow_strength`.
//
// Marched toward the light, as far as a ray rising at the key's elevation can
// still pass under the highest thing in the frame. The key is not a point: at
// distance `d` the ray to it is a cone `d * key_softness` wide, so each step
// asks what fraction of that cone clears the field there. Near the step that
// casts it the cone is
// thin and the shadow's edge is crisp; further away it is wide, so the edge
// blurs in proportion to the distance -- and a taller step, whose shadow
// reaches further, has a softer one.
//
// The steps are packed toward the start, where the edge is sharp and needs
// them, and spread out where the cone has blurred everything anyway.
fn key_visibility(uv: vec2<f32>, h: f32, dir: vec2<f32>, tan_elevation: f32) -> f32 {
    // As far as the cone's *lower* edge can still pass under the highest
    // thing in the frame: the centre of the key clears it sooner, and stopping
    // there cut every shadow's soft tail off square. The lower edge's slope is
    // tan(elevation - radius), and a key whose lower edge is at or below the
    // horizon has no such distance; the march then stops where the slope
    // left over is a sixty-fourth of the centre's.
    let te = tan_elevation;
    let tr = globals.key_softness;
    let lower = max((te - tr) / (1.0 + te * tr), te / 64.0);
    let reach = (globals.height_max - h) / max(lower, 1e-4);
    // Nothing finer than a pixel can be resolved: a step shorter than one
    // reads heights blended from the pixels around the point itself, and a
    // surface a hair below a plateau then saw the plateau as a wall and put a
    // dark ring around the top of every rounded plate.
    if (reach <= 1.0) {
        return 1.0;
    }
    let texel = 1.0 / globals.viewport;
    // Nothing higher anywhere the march would look: then it would find the
    // key whole, and it need not be marched.
    //
    // Whole means every step clears the cone's half-width, `ray - s >=
    // spread` with `ray = h + d tan(e)` and `spread = d softness`, and the
    // nearest step is the hardest, so it holds for all of them when every
    // height read is at most `h + tan(e) - softness` (and the floor the
    // march divides by, below, is cleared too). The heights it reads are
    // averages, and an average is never above the highest it averages, so
    // the highest is enough to know. It reads around the path, not only on
    // it: a sample is averaged over as much as a twelfth of the reach and
    // blended with its neighbours at that level, so the region is the path
    // widened by a third of the reach and two pixels, and the pyramid level
    // whose texels are that wide covers it in two texels a side.
    let clear = h + te - max(globals.key_softness, 0.025);
    if (te >= globals.key_softness) {
        let p = uv * globals.viewport;
        let q = p + dir * reach;
        let margin = reach / 3.0 + 2.0;
        let lo = min(p, q) - vec2<f32>(margin);
        let hi = max(p, q) + vec2<f32>(margin);
        let extent = max(hi.x - lo.x, hi.y - lo.y);
        let level = i32(clamp(ceil(log2(max(extent, 1.0))), 0.0, globals.height_levels - 1.0));
        let size = vec2<i32>(textureDimensions(lit_tex, level));
        let a = clamp(vec2<i32>(floor(lo / exp2(f32(level)))), vec2<i32>(0), size - 1);
        let b = clamp(vec2<i32>(floor(hi / exp2(f32(level)))), vec2<i32>(0), size - 1);
        // Two texels a side when the level is wide enough; at the top of the
        // pyramid, where it may not be, every texel in between as well.
        var highest = -1e30;
        for (var y = a.y; y <= b.y; y = y + 1) {
            for (var x = a.x; x <= b.x; x = x + 1) {
                highest = max(highest, textureLoad(lit_tex, vec2<i32>(x, y), level).g);
            }
        }
        if (highest <= clear) {
            return 1.0;
        }
    }
    let n = 24;
    var vis = 1.0;
    for (var i = 1; i <= n; i = i + 1) {
        let t = f32(i) / f32(n);
        let d = mix(1.0, reach, t * t);
        let ray = h + d * tan_elevation;
        // Half the cone's height at this distance, which is all of the soft
        // edge: the key is hidden by whatever fraction of it is below `s`.
        // Bar a twentieth of a pixel, so that a point light's edge is the
        // field's own rather than a division by nothing.
        let spread = d * globals.key_softness;
        // The field is read averaged over the distance to the next step and
        // no wider. Wide enough that a step falling between two samples is not
        // missed, which would band the shadow; any wider and the average pulls
        // the casting step's edge down to half its height, exactly where the
        // shadow is decided, and a softer key cast a shorter, fainter shadow
        // rather than a longer, softer one.
        let gap = 2.0 * (reach - 1.0) * t / f32(n);
        let s = height_around(uv + dir * texel * d, max(gap, 1.0));
        vis = min(vis, clamp(0.5 + (ray - s) / max(2.0 * spread, 0.05), 0.0, 1.0));
    }
    return vis;
}

// How far apart two heights are, in pixels, before the upsample stops
// trusting one for the other.
const SHADOW_HEIGHT_TOLERANCE: f32 = 1.0;

// The key's visibility over a block of two by two, at the block's mean
// height, and that height: what the deferred pass upsamples.
//
// A soft shadow changes slowly across the surface it falls on, so marching
// once for four pixels loses little, and the march is the most of the
// deferred pass that can be relaxed. Where it changes fast is where the
// height does, at a step's foot and on its rim, and there the upsample
// weights the block nearest in height. The mean rather than the lowest of the
// four: on a slope the lowest marches from the foot of the block, and a
// bevel facing away from the key came out a band darker than it is.
@fragment
fn shadow_fs(in: FsOut) -> @location(0) vec4<f32> {
    let h = textureSample(gbuffer_tex, tex_sampler, in.uv).r;
    let flat_len = length(globals.key_dir.xy);
    var vis = 1.0;
    if (flat_len > 1e-4) {
        vis = key_visibility(in.uv, h, globals.key_dir.xy / flat_len, globals.key_dir.z / flat_len);
    }
    return vec4<f32>(vis, h, 0.0, 1.0);
}

// The key's visibility at `uv`, of height `h`: marched for this pixel, or,
// when the frame asks for half-resolution shadows, `shadow_fs`'s four texels
// around it, each weighted bilinearly and by how near its height is to `h`.
// The half-resolution shadow is bound in the glow's slot, which the deferred
// pass otherwise leaves unread.
fn key_visibility_here(uv: vec2<f32>, h: f32, dir: vec2<f32>, tan_elevation: f32) -> f32 {
    if (globals.half_shadow == 0u) {
        return key_visibility(uv, h, dir, tan_elevation);
    }
    let size = vec2<i32>(textureDimensions(bloom_tex));
    let f = uv * vec2<f32>(size) - 0.5;
    let base = vec2<i32>(floor(f));
    let fr = f - floor(f);
    var sum = 0.0;
    var weight = 0.0;
    for (var j = 0; j < 4; j = j + 1) {
        let o = vec2<i32>(j & 1, j >> 1);
        let t = textureLoad(bloom_tex, clamp(base + o, vec2<i32>(0), size - 1), 0);
        let bilinear = select(1.0 - fr.x, fr.x, o.x == 1) * select(1.0 - fr.y, fr.y, o.y == 1);
        let dh = (t.g - h) / SHADOW_HEIGHT_TOLERANCE;
        // Never quite zero, so that four texels all far from `h` in height
        // still average rather than divide by nothing.
        let w = bilinear / (1.0 + dh * dh) + 1e-6;
        sum += w * t.r;
        weight += w;
    }
    return sum / weight;
}

// sRGB-encoded to linear, for colours written as they would be in a document.
fn srgb_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// The height view's ramp: deep blue at the frame's lowest, through teal and
// green to yellow and a pale cream at its highest. Every step is lighter than
// the last, so it reads in greyscale too.
fn height_ramp(t: f32) -> vec3<f32> {
    let stops = array<vec3<f32>, 5>(
        vec3<f32>(0.106, 0.122, 0.231),
        vec3<f32>(0.184, 0.435, 0.561),
        vec3<f32>(0.247, 0.655, 0.463),
        vec3<f32>(0.851, 0.784, 0.290),
        vec3<f32>(0.957, 0.945, 0.871),
    );
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let i = min(u32(x), 3u);
    return srgb_linear(mix(stops[i], stops[i + 1u], x - f32(i)));
}

// The height at `uv` in logical pixels.
fn view_height(uv: vec2<f32>) -> f32 {
    return textureSample(gbuffer_tex, tex_sampler, uv).r / globals.view_scale;
}

// Whether a contour every `step` of height passes between this pixel and the
// one to its right or below: whether they are in different bands.
//
// **Not a distance to the line, from the height's derivative.** That draws a
// line a pixel wide wherever a slope crosses a contour, and is ill-conditioned
// exactly where it matters most: a round easing flat into a plateau reaches
// the plateau's height so gradually that whether a pixel was within a line's
// width of it came down to sub-pixel placement. A plateau's outline came and
// went with where the shape happened to land. Comparing bands puts the line on
// the pixels where the height crosses, whatever its slope, so the outline of
// every plateau on a contour's height is drawn, all round.
fn contour(h: f32, right: f32, below: f32, step: f32) -> f32 {
    let k = floor(h / step);
    return select(0.0, 1.0, k != floor(right / step) || k != floor(below / step));
}

// `View::Height`: the elevation field as a ramp with contours, premultiplied
// by the coverage as the lit picture is.
fn height_view(uv: vec2<f32>) -> vec4<f32> {
    let texel = 1.0 / globals.viewport;
    let coverage = textureSample(albedo_tex, tex_sampler, uv).a;
    let h = view_height(uv);
    let right = view_height(uv + vec2<f32>(texel.x, 0.0));
    let below = view_height(uv + vec2<f32>(0.0, texel.y));
    let span = max(globals.view_hi - globals.view_lo, 1e-3);
    var c = height_ramp((h - globals.view_lo) / span);
    c *= 1.0 - 0.3 * contour(h, right, below, CONTOUR_MINOR);
    c *= 1.0 - 0.75 * contour(h, right, below, CONTOUR_MAJOR);
    return vec4<f32>(c * coverage, coverage);
}

@fragment
fn deferred_fs(in: FsOut) -> @location(0) vec4<f32> {
    if (globals.view == 1u) {
        return height_view(in.uv);
    }
    let texel = 1.0 / globals.viewport;
    let albedo = textureSample(albedo_tex, tex_sampler, in.uv);
    let g = textureSample(gbuffer_tex, tex_sampler, in.uv);

    // Normal from the elevation field. Screen y grows downward, so the y
    // gradient is negated to keep the normal pointing out of the screen.
    let hl = textureSample(gbuffer_tex, tex_sampler, in.uv - vec2<f32>(texel.x, 0.0)).r;
    let hr = textureSample(gbuffer_tex, tex_sampler, in.uv + vec2<f32>(texel.x, 0.0)).r;
    let hu = textureSample(gbuffer_tex, tex_sampler, in.uv - vec2<f32>(0.0, texel.y)).r;
    let hd = textureSample(gbuffer_tex, tex_sampler, in.uv + vec2<f32>(0.0, texel.y)).r;
    // `relief` scales the height differences, so 0 faces every normal front
    // and the frame shades as if it were painted flat.
    let n = normalize(vec3<f32>((hl - hr) * globals.relief, (hu - hd) * globals.relief, 2.0));
    // Taken before the early return below, which makes what follows
    // non-uniform: a derivative must be asked of every pixel in the quad.
    let dndx = dpdx(n);
    let dndy = dpdy(n);
    // A pixel nothing covered is written as nothing, as it would be at the
    // end, without reading the rest of the G-buffer or marching for it.
    if (albedo.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let px = vec2<i32>(in.pos.xy);

    // Everything below the normal is a property *of a surface*, so it is
    // unmixed against the coverage before use and the coverage re-applied once
    // at the end. An edge against the background is then shaded as the surface
    // it belongs to and attenuated, rather than shaded as a diluted one. See
    // `unmix`, and note that the elevation above is deliberately left alone.
    let coverage = albedo.a;
    let base = albedo.rgb / max(coverage, 1e-4);

    // The material's three numbers, carried per fragment rather than looked up
    // from a table by an index.
    //
    // An index cannot be blended: the G-buffer is alpha-blended like any other
    // target, so a partly covered edge between two materials used to be shaded
    // with the id *between* them, and there is no material between rubber and
    // glass. It picked whatever happened to sit at that number -- a metal, in
    // the case that made it visible, which has no diffuse term and turned the
    // rim of every rubber dome near black. These three interpolate, so an edge
    // is now a surface part way between the two rather than a third one.
    let mat_g = textureLoad(material_tex, px, 0);
    // Premultiplied radiance, so it needs the coverage undone like the rest.
    let emissive = unmix3(textureLoad(emission_tex, px, 0).rgb, coverage, 0.0);
    let roughness = clamp(unmix(g.g, coverage, 0.0), 0.02, 1.0);
    let dim = unmix(g.b, coverage, 1.0);
    let metallic = clamp(unmix(mat_g.r, coverage, 0.0), 0.0, 1.0);
    let specular = clamp(unmix(mat_g.g, coverage, 0.0), 0.0, 1.0);
    let clearcoat = clamp(unmix(mat_g.b, coverage, 0.0), 0.0, 1.0);
    let lay = textureLoad(layers_tex, min(px, vec2<i32>(textureDimensions(layers_tex)) - 1), 0);
    let coat_roughness = clamp(unmix(lay.r, coverage, 0.0), 0.02, 1.0);
    let sheen = clamp(unmix(lay.g, coverage, 0.0), 0.0, 1.0);
    let sheen_roughness = clamp(unmix(lay.b, coverage, 0.0), 0.0, 1.0);
    // Cleared to 1: an untouched pixel is undimmed and returns all of what
    // falls on it, so the mix ran toward 1 rather than 0.

    // Occlusion from the same elevation field the normal came from.
    //
    // Two separate things, and they depend on the rig differently. The crease
    // darkening is the *sky* being blocked, so it does not care where the key
    // is. The cast shadow is the *key* being blocked, so it cares about both of
    // the key's angles.
    var key_vis = 1.0;
    var amb_vis = 1.0;
    if (globals.ao_strength > 0.0) {
        amb_vis = ambient_visibility(in.uv, g.r);
    }
    // A key that is exactly head-on has no direction to cast along, and
    // normalizing its zero-length projection would be a NaN; it casts nothing.
    let flat_len = length(globals.key_dir.xy);
    if (globals.shadow_strength > 0.0 && flat_len > 1e-4) {
        let vis = key_visibility_here(
            in.uv,
            g.r,
            globals.key_dir.xy / flat_len,
            globals.key_dir.z / flat_len,
        );
        key_vis = 1.0 - (1.0 - vis) * globals.shadow_strength;
    }

    let l = normalize(globals.key_dir);
    let v = vec3<f32>(0.0, 0.0, 1.0);
    let h = normalize(l + v);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 1e-4);

    // A dielectric's colour is diffuse albedo and its reflectance is a few
    // percent; a metal has no diffuse and its colour *is* the reflectance.
    let f0 = mix(vec3<f32>(DIELECTRIC_F0 * specular), base, metallic);

    // Recover the grain from the vector the forward pass wrote. Its length is
    // the strength and its direction is the grain's, at double angle -- so
    // halving is a square root rather than an `atan2`:
    // cos t is sqrt((1 + cos 2t) / 2) and sin t is sqrt((1 - cos 2t) / 2),
    // taking the sign from sin 2t. `sign` is wrong for that last part, since a
    // grain straight up the screen has sin 2t of zero and `sign` would return a
    // zero-length tangent.
    // From the grain pass, or from a 1x1 zero texture when the frame had no
    // anisotropic material and the pass was skipped -- which is isotropic, and
    // is what `d_ggx_aniso` reduces to term for term.
    let grain = textureLoad(aniso_tex, min(px, vec2<i32>(textureDimensions(aniso_tex)) - 1), 0).xy / max(coverage, 1e-4);
    let anisotropy = clamp(length(grain), 0.0, 1.0);
    let unit = grain / max(anisotropy, 1e-6);
    let cos2t = select(1.0, unit.x, anisotropy > 1e-4);
    let sin2t = select(0.0, unit.y, anisotropy > 1e-4);
    let flat_t = vec3<f32>(
        sqrt(max(0.5 * (1.0 + cos2t), 0.0)),
        select(1.0, -1.0, sin2t < 0.0) * sqrt(max(0.5 * (1.0 - cos2t), 0.0)),
        0.0,
    );
    // Onto the relief's tangent plane, so a grain on a domed cap follows the
    // dome rather than the screen.
    let t = normalize(flat_t - n * dot(n, flat_t));
    let b = cross(n, t);
    // The key has a size, so a mirror shows it as a disc rather than a point.
    // Karis's representative point: the highlight is evaluated toward the
    // point of the key's disc nearest the reflected ray, which is the ray
    // itself wherever the ray lands on the disc, and the lobe's energy is
    // divided by how much the disc widened it. A glossy surface then shows a
    // softbox with an edge; a rough one, whose lobe is wider than the disc,
    // is as it was. Must match `key_toward` and `key_width` in
    // `fairlightui-core::lighting`.
    let r = reflect(-v, n);
    let disc_cos = inverseSqrt(1.0 + globals.key_softness * globals.key_softness);
    let disc_sin = globals.key_softness * disc_cos;
    let along_key = dot(l, r);
    let off = r - along_key * l;
    let off_len = length(off);
    let toward = select(
        r,
        normalize(disc_cos * l + disc_sin * off / max(off_len, 1e-6)),
        along_key < disc_cos && off_len > 1e-6,
    );
    let hk = normalize(toward + v);
    let n_dot_k = max(dot(n, toward), 0.0);
    // Specular antialiasing (Tokuyoshi and Kaplanyan): the lobe is widened by
    // how fast the normal turns across the pixel, so a mirror's edge is
    // filtered rather than sampled. Nothing turns across a flat surface, and
    // the CPU preview's surfaces sit at no height, so it needs neither term.
    // The elevation is half precision, so the slope differenced from it is
    // only good to half an ulp of the height either side over two texels:
    // `h * 2^-11`. That error is structured rather than random, so the
    // derivatives miss it, and on a mirror it draws a hatched edge. Widening
    // by four times it was found by eye, on a 12px dome under an overhead
    // key: twice left the hatching, and ten times visibly softened the
    // reflection. At an ordinary 1px or 2px of elevation it is invisible.
    let slope_error = abs(g.r) * globals.relief * exp2(-11.0);
    let turning = min(0.5 * (dot(dndx, dndx) + dot(dndy, dndy)) + 16.0 * slope_error * slope_error, 0.18);
    let a = sqrt(max(roughness * roughness, 1e-3) * max(roughness * roughness, 1e-3) + turning);
    let key_a = min(a + 0.5 * max(globals.key_softness, SUN_TAN), 1.0);
    let energy = (a / key_a) * (a / key_a);
    let axes = anisotropy_axes(a, anisotropy);

    let n_dot_hk = max(dot(n, hk), 0.0);
    let ndf = d_ggx_aniso(dot(hk, t), dot(hk, b), n_dot_hk, axes.x, axes.y);
    // The visibility term stays isotropic, at the lobe's area-preserving
    // width. It is the distribution that gives a brushed surface its
    // stretched highlight; Smith's anisotropic form moves the shoulder by a
    // few percent.
    let vis = v_smith(n_dot_v, n_dot_k, a);
    let key_weight = pow(1.0 - max(dot(hk, v), 0.0), 5.0);
    let key_fresnel = f0 + (vec3<f32>(1.0) - f0) * key_weight;
    // A single bounce loses what a rough surface's facets shadow from each
    // other; this puts it back, on the key's highlight and the studio's alike.
    let ab = env_brdf(roughness, n_dot_v);
    let compensation = energy_compensation(f0, ab);
    let key_light = globals.key_intensity * globals.key_color * (n_dot_k * key_vis * globals.specular);
    let spec = ndf * vis * key_fresnel * key_light * energy * compensation;
    // The diffuse split is the key's own direction's, as it always was.
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - max(dot(h, v), 0.0), 5.0);

    // Energy conservation: light that reflects specularly is not also
    // available to scatter diffusely, and a metal has no diffuse path at all.
    let kd = (vec3<f32>(1.0) - fresnel) * (1.0 - metallic);
    let irradiance = globals.key_intensity * globals.key_color * (n_dot_l * key_vis) + globals.ambient * amb_vis;
    let diffuse = base * kd * irradiance;

    // The studio, reflected. A smooth surface shows its sweep and horizon and
    // a rough one their average, which is most of what tells glossy from
    // matte away from the key's highlight. Every material sees it, through
    // the split sum's scale and bias on f0, and the crease occlusion takes it
    // as it takes the ambient it is measured in.
    //
    // A grain smears the studio as it smears the key. The lobe is wide along
    // `t`, so the reflection is taken about a normal bent toward the plane
    // that holds `b` and the view: McAuley's bent normal, as Filament uses
    // it, damped on smooth surfaces, whose lobe is too narrow for the
    // stretch to show. Seen head on, that plane's normal is the surface's,
    // so a flat face is untouched and the preview needs no term for it.
    let bent_to = cross(cross(b, v), b);
    let bent_len = length(bent_to);
    let bend = anisotropy * clamp(5.0 * roughness, 0.0, 1.0);
    // Edge on, `b` runs along the view and the plane is undefined; the
    // reflection is left as it was.
    let bent = normalize(mix(n, bent_to / max(bent_len, 1e-6), bend));
    let r_grain = select(r, reflect(-v, bent), bent_len > 1e-4);
    let seen = studio(r_grain, a) * globals.ambient * amb_vis * globals.specular;
    let ambient_spec = (f0 * ab.x + ab.y) * seen * compensation;

    // The clearcoat: a second, glossy dielectric over all of the above, lit
    // by the same key from the same point of its disc and reflecting the
    // same studio, sharper. What it reflects, the surface under it does not
    // receive, by its Fresnel at the view -- the key's half vector would be
    // a second, slightly different factor for one light, and the preview
    // uses the view's for both.
    //
    // Most of a frame has no coat, and the second lobe and second studio are
    // the dearest thing in this pass, so they run only where there is one:
    // an uncoated region is coherent, and a wave over it skips the lot.
    var under = 1.0;
    var coat = vec3<f32>(0.0);
    if (clearcoat > 0.0) {
        let coat_a2 = max(coat_roughness * coat_roughness, 1e-3);
        let coat_a = sqrt(coat_a2 * coat_a2 + turning);
        let coat_key_a = min(coat_a + 0.5 * max(globals.key_softness, SUN_TAN), 1.0);
        let coat_energy = (coat_a / coat_key_a) * (coat_a / coat_key_a);
        let coat_ndf = d_ggx_aniso(dot(hk, t), dot(hk, b), n_dot_hk, coat_a, coat_a);
        let coat_key = coat_ndf * v_smith(n_dot_v, n_dot_k, coat_a)
            * (CLEARCOAT_F0 + (1.0 - CLEARCOAT_F0) * key_weight) * key_light * coat_energy;
        let coat_ab = env_brdf(coat_roughness, n_dot_v);
        let coat_seen = studio(r, coat_a) * globals.ambient * amb_vis * globals.specular;
        let coat_env = (CLEARCOAT_F0 * coat_ab.x + coat_ab.y) * coat_seen;
        let coat_view = CLEARCOAT_F0 + (1.0 - CLEARCOAT_F0) * pow(1.0 - n_dot_v, 5.0);
        under = 1.0 - coat_view * clearcoat;
        coat = (coat_key + coat_env) * clearcoat;
    }

    // The sheen: fibres over everything, coat included, as OpenPBR's fuzz
    // is. Lit from the key's centre, since the lobe is far wider than the
    // disc, and reflecting the ambient rather than the studio, whose steps
    // it would blur away. What the fibres reflect, what is under them does
    // not receive. Skipped where there is none, as the coat is.
    var fuzz_under = 1.0;
    var fuzz = vec3<f32>(0.0);
    if (sheen > 0.0) {
        let tint = sheen_tint(base);
        let e = sheen_albedo(sheen_roughness, n_dot_v);
        let fuzz_key = d_charlie(max(dot(n, h), 0.0), sheen_roughness)
            * v_charlie(n_dot_v, n_dot_l, sheen_roughness)
            * globals.key_intensity * globals.key_color * (n_dot_l * key_vis);
        let fuzz_env = e * globals.ambient * amb_vis;
        fuzz_under = 1.0 - sheen * max(tint.r, max(tint.g, tint.b)) * e;
        fuzz = (fuzz_key + fuzz_env) * globals.specular * sheen * tint;
    }

    // Emission is light the surface makes, so it ignores the lighting -- and
    // the occlusion with it. A lamp in a crease is still a lamp; the Slint
    // pipeline this replaces multiplied the finished pixel and dimmed its own
    // indicators in their recesses.
    let emission = grant_emission3(emissive);

    // Dimming multiplies the *radiance*, so diffuse, specular and emission all
    // go down together. Scaling the albedo instead would leave the specular
    // sheen at full strength -- a few percent of the key whatever the surface
    // is made of -- which on a dark panel is a 49% error and reads as barely
    // dimmed. See `Surface::dim`.
    let lit = (((diffuse + spec + ambient_spec) * under + coat) * fuzz_under + fuzz + emission)
        * globals.exposure * dim;
    // Premultiplied: the surface was shaded at full strength, so the coverage
    // is applied here, once. Over an opaque backdrop this is a multiply by one
    // and nothing moves; against the background it is what makes a half-covered
    // pixel carry half the light rather than a quarter of it.
    return vec4<f32>(lit * coverage, coverage);
}

// Khronos PBR Neutral without its black toe. Below the knee this is the exact
// identity, which is what lets a palette be authored by eye.
fn pbr_neutral(c: vec3<f32>) -> vec3<f32> {
    let start = TONE_START_COMPRESSION;
    let desat = TONE_DESATURATION;
    let peak = max(c.r, max(c.g, c.b));
    if (peak < start) {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    let scaled = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (desat * (peak - new_peak) + 1.0);
    return mix(scaled, vec3<f32>(new_peak), g);
}

// Scene light to display light. The CPU twin is `fairlightui_core::output::ootf`,
// and `the_two_ootfs_agree` is what keeps the two spellings equal.
//
// Unity is a branch rather than a `pow` because `pow(x, 1.0)` compiles to
// `exp2(1.0 * log2(x))` on several drivers and is not the identity there. The
// default must not move a pixel on any machine.
fn ootf(c: vec3<f32>, gamma: f32) -> vec3<f32> {
    if (gamma == 1.0) {
        return c;
    }
    // A negative base at a fractional exponent is not a number, and the NaN
    // would spread over the whole pixel. This is the domain, not a guard.
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(gamma));
}

// Soft shoulder above diffuse white, asymptotic to the headroom.
fn hdr_rolloff(c: vec3<f32>, headroom: f32) -> vec3<f32> {
    let range = max(headroom - 1.0, 0.0);
    let over = max(c - vec3<f32>(1.0), vec3<f32>(0.0));
    let rolled = vec3<f32>(1.0) + range * (over / (over + vec3<f32>(max(range, 1e-6))));
    return select(c, rolled, c > vec3<f32>(1.0));
}

@group(1) @binding(3) var lit_tex: texture_2d<f32>;

// --- bloom -----------------------------------------------------------------
//
// A chain over `lit`, from half resolution down: keep what is brighter than
// diffuse white, halve it level by level, and tent it back up; `output_fs`
// adds the top level in. Added *before* the output transform rather than
// screen-blended after it, which is the difference from the Slint pipeline this
// replaces: glow is light, so it should be tone mapped with everything else. A panel with headroom then shows it as intensity
// and one without rolls it off, which is the same rule the rest of the renderer
// follows.

@fragment
fn bloom_cut_fs(in: FsOut) -> @location(0) vec4<f32> {
    let c = textureSample(lit_tex, tex_sampler, in.uv).rgb;
    // Only the part above the threshold spreads; what is below is an ordinary
    // surface and an ordinary surface does not glow.
    var excess = max(c - vec3<f32>(globals.bloom_threshold), vec3<f32>(0.0));

    // Plus the light the display refused to pay as intensity. `grant_emission`
    // caps an emitter at what the panel can show, and on SDR that cap is 1.3
    // however hard the thing was driven -- so without this term a 6x indicator
    // and a 12x alarm bloom identically, which is the one case bloom is here
    // for. Spending the remainder on area is how a panel with no headroom still
    // says which is brighter.
    //
    // Unmixed and re-applied the same way `deferred_fs` does it, and for the
    // same reason: the emission carries the coverage, so without this the glow
    // an edge is owed falls off as its square.
    //
    // Read from the emission target rather than multiplied into the albedo:
    // the light an emitter makes is its own colour now, so what the display
    // refused to pay is a colour too.
    let coverage = textureSample(albedo_tex, tex_sampler, in.uv).a;
    let asked = unmix3(textureSample(emission_tex, tex_sampler, in.uv).rgb, coverage, 0.0);
    excess = excess + max(asked - grant_emission3(asked), vec3<f32>(0.0)) * coverage;

    return vec4<f32>(excess * globals.bloom_strength, 1.0);
}

// One level down the chain.
//
// A single bilinear tap, which for a halving is already the correct filter: the
// sample sits at the centre of a 2x2 source block and bilinear averages exactly
// those four. This was a four-tap box for a while, on the belief that one tap
// "misses three quarters of the pixels" -- it does not, at 2x -- and measuring
// it found no difference at all in the glow it produced. The wider taps in the
// literature are there for fireflies at high dynamic range, which the threshold
// here has already dealt with.
@fragment
fn bloom_down_fs(in: FsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(lit_tex, tex_sampler, in.uv).rgb, 1.0);
}

// One level back up: a 3x3 tent, added into the larger level with an additive
// blend. Summing the whole chain this way is what makes the falloff smooth --
// it is a sum of blurs at doubling widths, which approximates the power law a
// real lens scatters by, where one blur of any single width gives a blurred
// *box* with a hard edge where its support ends.
//
// The offset is in source texels scaled by `bloom_radius`, and the source
// halves at every level, so the reach doubles as the chain descends.
//
// It is *not* what keeps the glow steady under zoom, which an earlier comment
// here claimed: the chain gains a whole level whenever the frame doubles, and
// measuring found that ignoring the radius entirely still passed the zoom test.
// What the radius buys is control over the spread, and smoothing over the step
// between one level count and the next.
@fragment
fn bloom_up_fs(in: FsOut) -> @location(0) vec4<f32> {
    let o = (1.0 / vec2<f32>(textureDimensions(lit_tex))) * (globals.bloom_radius / 16.0);
    let c = textureSample(lit_tex, tex_sampler, in.uv).rgb * 4.0;
    let edges = (textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(-o.x, 0.0)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(o.x, 0.0)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(0.0, -o.y)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(0.0, o.y)).rgb)
        * 2.0;
    let corners = textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(-o.x, -o.y)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(o.x, -o.y)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(-o.x, o.y)).rgb
        + textureSample(lit_tex, tex_sampler, in.uv + vec2<f32>(o.x, o.y)).rgb;
    return vec4<f32>((c + edges + corners) / 16.0, 0.0);
}

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

// A pixel's own number in [0, 1), the same every frame: a dither that changed
// every frame would make a still picture fizz.
fn pixel_noise(p: vec2<f32>, salt: u32) -> f32 {
    let x = bitcast<vec2<u32>>(vec2<i32>(p));
    var h = (x.x * 1597334677u) ^ (x.y * 3812015801u) ^ (salt * 2654435769u);
    h = h ^ (h >> 16u);
    h = h * 0x85EBCA6Bu;
    h = h ^ (h >> 13u);
    h = h * 0xC2B2AE35u;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

// Linear light with noise of up to `step` either way added in the target's
// encoding, so that the target's rounding lands on the levels either side of
// the true value in proportion to how near each is, rather than always on
// the nearer. The noise is triangular, which makes the error's spread the
// same whatever the value, and the same for every channel, which keeps a grey
// grey. It narrows toward black and white so that neither moves.
fn dither(c: vec3<f32>, pos: vec2<f32>, step: f32) -> vec3<f32> {
    let n = pixel_noise(pos, 0u) + pixel_noise(pos, 1u) - 1.0;
    let e = srgb_encode(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
    let room = clamp(min(e, 1.0 - e) / step, vec3<f32>(0.0), vec3<f32>(1.0));
    return srgb_linear(e + n * step * room);
}

@fragment
fn output_fs(in: FsOut) -> @location(0) vec4<f32> {
    var c = textureSample(lit_tex, tex_sampler, in.uv);
    // A debugging view is already the colours it means, so it has no glow and
    // no tone curve, only the surface's white.
    if (globals.view != 0u) {
        return vec4<f32>(c.rgb * globals.white_scale, c.a);
    }
    // The glow, from the top of the bloom chain, added as `lit` is read: it
    // used to be a pass of its own blending into `lit`, which wrote the whole
    // frame once more for a sum this pass can make on the way through. Alpha
    // is left alone: it carries coverage, and a glow does not make an
    // uncovered pixel covered.
    if (globals.bloom_strength > 0.0) {
        c = vec4<f32>(c.rgb + textureSample(bloom_tex, tex_sampler, in.uv).rgb, c.a);
    }
    // Scene to display, first: the tone curve's knee and the headroom are both
    // stated in multiples of diffuse white, and 1.0 is a fixed point of any
    // power, so doing this here leaves everything downstream where it was.
    var mapped = ootf(c.rgb, globals.ootf_gamma);
    if (globals.output_mode == 0u) {
        mapped = pbr_neutral(mapped);
    } else if (globals.output_mode == 1u) {
        mapped = hdr_rolloff(mapped, globals.headroom);
    }
    // The anchor, last. Everything above works in multiples of diffuse white,
    // which is the unit the tone curve and the headroom are both stated in;
    // this is the one step that knows what the surface calls white. Doing it
    // here rather than earlier keeps the curve identical on every platform.
    mapped = mapped * globals.white_scale;
    if (globals.dither > 0.0) {
        mapped = dither(mapped, in.pos.xy, globals.dither);
    }
    // Alpha carries coverage: zero where no geometry was drawn. That is real
    // information -- tests use it to assert nothing rendered, and a plugin
    // host may want to composite. Deciding what an uncovered pixel should
    // *look* like is the presenter's job, not the renderer's.
    return vec4<f32>(mapped, c.a);
}

// ---------------------------------------------------------------------------
// Pass 1b: glyphs, by the Slug algorithm
//
// Coverage is computed analytically from the glyph's quadratic Beziers, in the
// fragment shader, with no atlas and no distance field. See Appendix A of
// botdocs/fairlightui-design.md; the magic constant below is from the paper
// and encodes all eight equivalence classes of a quadratic's y-sign pattern.
//
// Rays are cast along both axes and the coverages averaged, as the paper
// does, for isotropy; see `glyph_alpha`.
// ---------------------------------------------------------------------------

struct GlyphInstance {
    @location(0) rect: vec4<f32>,      // screen quad: x, y, w, h
    @location(1) origin: vec4<f32>,    // pen x, baseline y, font size px, _
    @location(2) range: vec4<f32>,     // first curve, curve count, _, _
    @location(3) color: vec4<f32>,
    @location(4) surface: vec4<f32>,   // elevation, roughness, dim, anchor x
    @location(5) clip: vec4<f32>,
    @location(6) material: vec4<f32>,  // metallic, specular, layers slot, anchor y
    @location(7) grain: vec4<f32>,     // see `grain_vector`
    @location(8) emission: vec4<f32>,  // premultiplied light this makes; w the texture seed
    @location(9) color_b: vec4<f32>,   // the colour the albedo runs to
    @location(10) grad: vec4<f32>,     // its direction, and the command's size
};

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) screen: vec2<f32>,
    @location(1) origin: vec4<f32>,
    @location(2) range: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) surface: vec4<f32>,
    @location(5) clip: vec4<f32>,
    @location(6) material: vec4<f32>,
    @location(7) grain: vec4<f32>,
    @location(8) emission: vec4<f32>,
    @location(9) color_b: vec4<f32>,
    @location(10) grad: vec4<f32>,
};

@group(2) @binding(0) var curve_tex: texture_2d<f32>;

@vertex
fn glyph_vs(@builtin(vertex_index) vi: u32, inst: GlyphInstance) -> GlyphOut {
    let corner = quad_corner(vi);
    let px = inst.rect.xy + corner * inst.rect.zw;
    var ndc = px / globals.viewport * 2.0 - 1.0;
    ndc.y = -ndc.y;

    var out: GlyphOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.screen = px;
    out.origin = inst.origin;
    out.range = inst.range;
    out.color = inst.color;
    out.surface = inst.surface;
    out.clip = inst.clip;
    out.material = inst.material;
    out.grain = inst.grain;
    out.emission = inst.emission;
    out.color_b = inst.color_b;
    out.grad = inst.grad;
    return out;
}

// The albedo, spanning the text command's box from its corner, which is the
// texture's anchor.
fn glyph_brush(in: GlyphOut) -> vec4<f32> {
    let p = in.screen - vec2<f32>(in.surface.w, in.material.w);
    return brush_at(in.color, in.color_b, in.grad.xy, p, in.grad.zw);
}

// Two texels per curve: (p0, p1) then (p2, unused).
fn fetch_curve(i: u32) -> array<vec2<f32>, 3> {
    let w = u32(textureDimensions(curve_tex).x);
    let a = i * 2u;
    let b = a + 1u;
    let t0 = textureLoad(curve_tex, vec2<i32>(i32(a % w), i32(a / w)), 0);
    let t1 = textureLoad(curve_tex, vec2<i32>(i32(b % w), i32(b / w)), 0);
    return array<vec2<f32>, 3>(t0.xy, t0.zw, t1.xy);
}

// Coverage from rays cast along one axis.
//
// `vertical` swaps x and y, which is the paper's second pass. A single axis
// cannot resolve features parallel to it: the bottom bar of an L at 6 px is
// thinner than a pixel, so a horizontal ray either lands inside it and reports
// full coverage or misses and reports none. The bar flickers with sub-pixel
// position and, at small sizes, mostly vanishes -- "SLOW" rendered as "SI OW".
fn slug_axis(e: vec2<f32>, first: u32, count: u32, size: f32, vertical: bool) -> f32 {
    var coverage = 0.0;
    for (var k = 0u; k < count; k = k + 1u) {
        let c = fetch_curve(first + k);
        // Translate so the pixel being shaded is at the origin.
        var q0 = c[0] - e;
        var q1 = c[1] - e;
        var q2 = c[2] - e;
        if (vertical) {
            q0 = q0.yx;
            q1 = q1.yx;
            q2 = q2.yx;
        }

        // Classify on the signs of the y coordinates alone. This is the
        // paper's contribution: no range test on t, so no precision failure
        // where a contour is tangent to the ray at a shared control point.
        var code = 0u;
        if (q0.y > 0.0) { code = code + 2u; }
        if (q1.y > 0.0) { code = code + 4u; }
        if (q2.y > 0.0) { code = code + 8u; }
        let bits = 0x2E74u >> code;
        if ((bits & 3u) == 0u) {
            continue;
        }

        let a = q0.y - 2.0 * q1.y + q2.y;
        let b = q0.y - q1.y;
        let cc = q0.y;
        var t0 = 0.0;
        var t1 = 0.0;
        if (abs(a) < 1e-6) {
            // Nearly linear in y: one root.
            let t = cc / (2.0 * b);
            t0 = t;
            t1 = t;
        } else {
            // Clamped so classes C and F, where the discriminant can go
            // negative, collapse to a double root that cancels itself.
            let d = sqrt(max(b * b - a * cc, 0.0));
            t0 = (b - d) / a;
            t1 = (b + d) / a;
        }

        let ax = q0.x - 2.0 * q1.x + q2.x;
        let bx = q0.x - q1.x;
        if ((bits & 1u) != 0u) {
            coverage = coverage + clamp(size * (ax * t0 * t0 - 2.0 * bx * t0 + q0.x) + 0.5, 0.0, 1.0);
        }
        if ((bits & 2u) != 0u) {
            coverage = coverage - clamp(size * (ax * t1 * t1 - 2.0 * bx * t1 + q0.x) + 0.5, 0.0, 1.0);
        }
    }
    return coverage;
}

// The clip, the coverage and the alpha, shared with `glyph_grain_fs` so the two
// passes weight the blender identically. See `rect_alpha`.
fn glyph_alpha(in: GlyphOut) -> f32 {
    if (in.screen.x < in.clip.x || in.screen.y < in.clip.y
        || in.screen.x > in.clip.x + in.clip.z || in.screen.y > in.clip.y + in.clip.w) {
        discard;
    }

    let size = in.origin.z;
    // Screen to em space, relative to the glyph's origin. Font y grows upward.
    let e = vec2<f32>(
        (in.screen.x - in.origin.x) / size,
        -(in.screen.y - in.origin.y) / size,
    );

    let first = u32(in.range.x + 0.5);
    let count = u32(in.range.y + 0.5);

    // Both axes, averaged. Swapping x and y mirrors every contour, so the two
    // windings come out with opposite sign -- take each magnitude rather than
    // summing, or they cancel.
    let horizontal = abs(slug_axis(e, first, count, size, false));
    let vertical = abs(slug_axis(e, first, count, size, true));
    let alpha = clamp((horizontal + vertical) * 0.5, 0.0, 1.0) * glyph_brush(in).a;
    if (alpha <= 0.0) {
        discard;
    }

    return alpha;
}

@fragment
fn glyph_grain_fs(in: GlyphOut) -> GrainTargets {
    let alpha = glyph_alpha(in);
    var out: GrainTargets;
    out.aniso = vec4<f32>(grain_vector(in.grain, in.screen), 0.0, alpha);
    out.layers = layers_out(in.material.z, alpha);
    return out;
}

@fragment
fn glyph_fs(in: GlyphOut) -> RectTargets {
    let alpha = glyph_alpha(in);
    var out: RectTargets;
    let surface = anchored(in.material.z, glyph_brush(in).rgb, in.surface, in.material.w, in.screen, in.grain, in.emission.w);
    out.albedo = vec4<f32>(surface.albedo, alpha);
    // Straight, not premultiplied: see the note in `rect_fs`.
    out.gbuffer = vec4<f32>(surface.elevation, surface.roughness, in.surface.z, alpha);
    out.material = vec4<f32>(in.material.x, in.material.y, layer(in.material.z).x, alpha);
    out.emission = vec4<f32>(in.emission.rgb, alpha);
    return out;
}

// ---------------------------------------------------------------------------
// Pass 1c: stroked paths
//
// Strokes are a distance query, not a winding test, so this does not reuse the
// Slug machinery above. The distance from a point to a quadratic Bezier needs
// a cubic solved per curve per fragment; against a line segment it is a dot
// product. So paths arrive already flattened -- see fairlightui-core's `path`
// module for why that costs nothing: the tolerance is in device pixels and
// flattening happens after the fit, so zooming subdivides further rather than
// magnifying a polygon.
//
// Taking the minimum distance over every segment gives round joins for free,
// and -- unlike drawing each segment as its own quad -- never double-blends
// where segments meet. It gives round caps too; a butt or square cap is a cut
// across the open end, carried by the segments near it. See `capped_distance`.
// ---------------------------------------------------------------------------

struct StrokeInstance {
    @location(0) rect: vec4<f32>,    // screen quad: x, y, w, h
    @location(1) range: vec4<f32>,   // first segment, segment count, half width, any cuts
    @location(2) color: vec4<f32>,
    @location(3) surface: vec4<f32>, // elevation, roughness, dim, anchor x
    @location(4) clip: vec4<f32>,
    @location(5) material: vec4<f32>, // metallic, specular, layers slot, anchor y
    @location(6) grain: vec4<f32>,    // see `grain_vector`
    @location(7) emission: vec4<f32>, // premultiplied light this makes; w the texture seed
    @location(8) color_b: vec4<f32>,  // the colour the albedo runs to
    @location(9) grad: vec4<f32>,     // its direction, and the path's size
};

struct StrokeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) screen: vec2<f32>,
    @location(1) range: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) surface: vec4<f32>,
    @location(4) clip: vec4<f32>,
    @location(5) material: vec4<f32>,
    @location(6) grain: vec4<f32>,
    @location(7) emission: vec4<f32>,
    @location(8) color_b: vec4<f32>,
    @location(9) grad: vec4<f32>,
};

@vertex
fn stroke_vs(@builtin(vertex_index) vi: u32, inst: StrokeInstance) -> StrokeOut {
    let corner = quad_corner(vi);
    let px = inst.rect.xy + corner * inst.rect.zw;
    var ndc = px / globals.viewport * 2.0 - 1.0;
    ndc.y = -ndc.y;

    var out: StrokeOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.screen = px;
    out.range = inst.range;
    out.color = inst.color;
    out.surface = inst.surface;
    out.clip = inst.clip;
    out.material = inst.material;
    out.grain = inst.grain;
    out.emission = inst.emission;
    out.color_b = inst.color_b;
    out.grad = inst.grad;
    return out;
}

// The albedo of a fill or a stroke, spanning the path's box from its corner,
// which is the texture's anchor. A stroke is drawn in bands, and taking the box
// from the path rather than the band is what keeps one gradient across them.
fn stroke_brush(in: StrokeOut) -> vec4<f32> {
    let p = in.screen - vec2<f32>(in.surface.w, in.material.w);
    return brush_at(in.color, in.color_b, in.grad.xy, p, in.grad.zw);
}

// Segments share the curve texture: texel 0 holds (p0, p1), texel 1 the cuts.
// One resource and one upload path rather than two that would drift apart.
fn fetch_segment(i: u32) -> vec4<f32> {
    let w = u32(textureDimensions(curve_tex).x);
    let a = i * 2u;
    return textureLoad(curve_tex, vec2<i32>(i32(a % w), i32(a / w)), 0);
}

// The cuts at the start and the end of a segment's run: each the angle of its
// outward normal and its offset along it. A cut that does not apply sits at
// infinity. See `Seg` in lib.rs.
fn fetch_cuts(i: u32) -> vec4<f32> {
    let w = u32(textureDimensions(curve_tex).x);
    let a = i * 2u + 1u;
    return textureLoad(curve_tex, vec2<i32>(i32(a % w), i32(a / w)), 0);
}

// How far `p` is past a cut, negative on the stroke's side.
fn past_cut(p: vec2<f32>, cut: vec2<f32>) -> f32 {
    return dot(p, vec2<f32>(cos(cut.x), sin(cut.x))) - cut.y;
}

// `dist_to_segment`, cut off by a butt cap.
//
// Coverage is `half_width` minus the result, so a cut enters as `half_width`
// plus the distance past it: on the cut line that is the stroke's edge, and the
// same pixel-wide falloff antialiases it. Past the cut everything is outside.
//
// A cut applies only within `half_width` of the end of the segment that faces
// it, which is where its round join could reach past the cut. The rest of the
// segment is left alone, so a piece just before a sharp turn at the end is not
// sliced by a cut square to the piece after it.
fn capped_distance(p: vec2<f32>, s: vec4<f32>, cuts: vec4<f32>, half_width: f32) -> f32 {
    var d = dist_to_segment(p, s.xy, s.zw);
    let v = s.zw - s.xy;
    let len = length(v);
    var along = 0.0;
    if (len > 0.0) {
        along = dot(p - s.xy, v) / len;
    }
    if (along < half_width) {
        d = max(d, half_width + past_cut(p, cuts.xy));
    }
    if (along > len - half_width) {
        d = max(d, half_width + past_cut(p, cuts.zw));
    }
    return d;
}

fn dist_to_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let v = b - a;
    let w = p - a;
    let len2 = dot(v, v);
    var t = 0.0;
    if (len2 > 0.0) {
        t = clamp(dot(w, v) / len2, 0.0, 1.0);
    }
    return length(w - v * t);
}

// Coverage from rays cast along one axis, for a polygon fill.
//
// This is the line-segment case of Slug's A.3 (see the design document's
// appendix), and it collapses almost to nothing: a segment is a degenerate
// quadratic, so the eight-class sign table is just "do the endpoints straddle
// the ray", and the crossing is a linear interpolation rather than a quadratic
// root. What survives from the paper is the part that matters -- accumulating
// *fractional* coverage from the crossing distance instead of an integer
// winding number, which is what antialiases the edge.
//
// The comparison is half-open, so a vertex sitting exactly on the ray is
// counted by one of its two segments rather than by both or neither.
//
// No `size` factor here, unlike the glyph case: the geometry is already in
// device pixels, so the half-pixel ramp is in the units it is written in.
fn fill_axis(p: vec2<f32>, first: u32, count: u32, vertical: bool) -> f32 {
    var coverage = 0.0;
    for (var k = 0u; k < count; k = k + 1u) {
        let s = fetch_segment(first + k);
        var a = s.xy - p;
        var b = s.zw - p;
        if (vertical) {
            a = a.yx;
            b = b.yx;
        }
        let up = a.y <= 0.0 && b.y > 0.0;
        let down = b.y <= 0.0 && a.y > 0.0;
        if (!up && !down) {
            continue;
        }
        let t = a.y / (a.y - b.y);
        let x = a.x + t * (b.x - a.x);
        let c = clamp(x + 0.5, 0.0, 1.0);
        if (up) {
            coverage = coverage + c;
        } else {
            coverage = coverage - c;
        }
    }
    return coverage;
}

// The clip, the coverage and the alpha, shared with `fill_grain_fs` so the two
// passes weight the blender identically. See `rect_alpha`.
fn fill_alpha(in: StrokeOut) -> f32 {
    if (in.screen.x < in.clip.x || in.screen.y < in.clip.y
        || in.screen.x > in.clip.x + in.clip.z || in.screen.y > in.clip.y + in.clip.w) {
        discard;
    }

    let first = u32(in.range.x + 0.5);
    let count = u32(in.range.y + 0.5);

    // Both axes, averaged, for the same reason glyphs need it: one axis alone
    // is blind to features parallel to it, and a filled thumbnail is fourteen
    // pixels tall.
    //
    // Taking each magnitude rather than summing makes the fill insensitive to
    // contour direction, so a clockwise path fills like a counter-clockwise
    // one. That is the non-zero rule for simple contours and departs from it
    // for self-intersecting ones, which nothing here draws.
    let horizontal = abs(fill_axis(in.screen, first, count, false));
    let vertical = abs(fill_axis(in.screen, first, count, true));
    let alpha = clamp((horizontal + vertical) * 0.5, 0.0, 1.0) * stroke_brush(in).a;
    if (alpha <= 0.0) {
        discard;
    }

    return alpha;
}

@fragment
fn fill_grain_fs(in: StrokeOut) -> GrainTargets {
    let alpha = fill_alpha(in);
    var out: GrainTargets;
    out.aniso = vec4<f32>(grain_vector(in.grain, in.screen), 0.0, alpha);
    out.layers = layers_out(in.material.z, alpha);
    return out;
}

@fragment
fn fill_fs(in: StrokeOut) -> RectTargets {
    let alpha = fill_alpha(in);
    var out: RectTargets;
    let surface = anchored(in.material.z, stroke_brush(in).rgb, in.surface, in.material.w, in.screen, in.grain, in.emission.w);
    out.albedo = vec4<f32>(surface.albedo, alpha);
    // Straight, not premultiplied: see the note in `rect_fs`.
    out.gbuffer = vec4<f32>(surface.elevation, surface.roughness, in.surface.z, alpha);
    out.material = vec4<f32>(in.material.x, in.material.y, layer(in.material.z).x, alpha);
    out.emission = vec4<f32>(in.emission.rgb, alpha);
    return out;
}

// The clip, the coverage and the alpha, shared with `stroke_grain_fs` so the two
// passes weight the blender identically. See `rect_alpha`.
fn stroke_alpha(in: StrokeOut) -> f32 {
    if (in.screen.x < in.clip.x || in.screen.y < in.clip.y
        || in.screen.x > in.clip.x + in.clip.z || in.screen.y > in.clip.y + in.clip.w) {
        discard;
    }

    let first = u32(in.range.x + 0.5);
    let count = u32(in.range.y + 0.5);
    let half_width = in.range.z;

    // Only a band holding a path's open end reads the cuts, so the rest of a
    // long path pays one fetch a segment, as a round-capped one does.
    var d = 1e30;
    if (in.range.w > 0.5) {
        for (var k = 0u; k < count; k = k + 1u) {
            let s = fetch_segment(first + k);
            d = min(d, capped_distance(in.screen, s, fetch_cuts(first + k), half_width));
        }
    } else {
        for (var k = 0u; k < count; k = k + 1u) {
            let s = fetch_segment(first + k);
            d = min(d, dist_to_segment(in.screen, s.xy, s.zw));
        }
    }

    // A pixel-wide falloff either side of the edge. The geometry is already in
    // device pixels, so this needs no derivative.
    let alpha = (1.0 - smoothstep(half_width - 0.5, half_width + 0.5, d)) * stroke_brush(in).a;
    if (alpha <= 0.0) {
        discard;
    }

    return alpha;
}

@fragment
fn stroke_grain_fs(in: StrokeOut) -> GrainTargets {
    let alpha = stroke_alpha(in);
    var out: GrainTargets;
    out.aniso = vec4<f32>(grain_vector(in.grain, in.screen), 0.0, alpha);
    out.layers = layers_out(in.material.z, alpha);
    return out;
}

@fragment
fn stroke_fs(in: StrokeOut) -> RectTargets {
    let alpha = stroke_alpha(in);
    var out: RectTargets;
    let surface = anchored(in.material.z, stroke_brush(in).rgb, in.surface, in.material.w, in.screen, in.grain, in.emission.w);
    out.albedo = vec4<f32>(surface.albedo, alpha);
    // Straight, not premultiplied: see the note in `rect_fs`.
    out.gbuffer = vec4<f32>(surface.elevation, surface.roughness, in.surface.z, alpha);
    out.material = vec4<f32>(in.material.x, in.material.y, layer(in.material.z).x, alpha);
    out.emission = vec4<f32>(in.emission.rgb, alpha);
    return out;
}
