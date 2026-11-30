//! Where a frame's CPU time actually goes: build, layout, flatten.
//!
//!     cargo run --release -p fairlightui-view --example stages
//!
//! `scale.rs` says what a frame costs; this says which stage to fix. The
//! `nofont` column re-runs layout with metrics that do no font work, so the
//! gap against `layout` is what text measurement costs inside the traversal.
//!
//! Measured at 512 sliders: layout is 94% of the frame, and about half of
//! layout is text measurement. Build and flatten together are 6% -- which is
//! why parallelising them would buy nothing.

use fairlightui_core::prelude::*;

/// The shape of `uilib/slider.fui`, in plain nodes: a label, a track with a
/// thumb on it, and a readout. This times the stages of a frame, which a
/// document does not expose one by one, so it builds the tree directly; it
/// measured the Rust `config_slider` until the widgets were deleted.
fn slider(b: &mut Builder, i: usize) {
    let text = |t: String, w: f32| {
        Node::text(Style::stack().w(w), TextSpec::new(t, Font::new(7.0)), Albedo::hex(0x9898a8))
    };
    b.child(Node::new(Style::row().w(240.0).h(18.0).gap(4.0).align(Align::Center)), |b| {
        b.leaf(text("ATK".into(), 30.0));
        b.child(Node::new(Style::stack().grow(1.0).h(18.0)), |b| {
            b.leaf(Node::rounded(Style::stack().pin_x(5.0, 5.0).at_y(7.5).h(3.0), Albedo::hex(0x2b2b31), 1.5));
            b.child(Node::new(Style::stack().pin_x(5.0, 5.0).h(18.0)).id(Id::new("s").indexed(i)), |b| {
                b.leaf(Node::rounded(Style::stack().at(0.0, 4.0).size(10.0, 10.0), Albedo::hex(0x1c5168), 5.0));
            });
        });
        b.leaf(text(format!("{}ms", i % 100), 40.0));
    });
}

fn build(n: usize) -> Builder {
    let cols = 8;
    let mut b = Builder::new();
    b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
        b.child(Node::new(Style::column().pin(0.0).gap(2.0)), |b| {
            for r in 0..n.div_ceil(cols) {
                b.child(Node::new(Style::row().gap(2.0)), |b| {
                    for c in 0..cols {
                        let i = r * cols + c;
                        if i >= n { break }
                        slider(b, i);
                    }
                });
            }
        });
    });
    b
}

/// Counts measure calls, to tell a per-node cost from a repeated-call one.
struct Counting<'a> { inner: &'a mut dyn fairlightui_core::text::TextMeasure, calls: usize, distinct: std::collections::HashSet<(String, u32)> }
impl fairlightui_core::text::TextMeasure for Counting<'_> {
    fn measure(&mut self, spec: &fairlightui_core::text::TextSpec, w: fairlightui_core::text::Available) -> Size {
        self.calls += 1;
        self.distinct.insert((spec.text.to_string(), spec.font.size.to_bits()));
        self.inner.measure(spec, w)
    }

    fn identity(&self) -> u64 {
        self.inner.identity()
    }
}

fn main() {
    let mut m = fairlightui_text::bundled::shaper();
    let vp = Size::new(2400.0, 1600.0);
    println!("{:>8} {:>10} {:>10} {:>10} {:>10} {:>12} {:>7} {:>9}", "sliders", "build us", "layout us", "flatten us", "cmds", "nofont us", "measures", "distinct");
    for n in [32usize, 128, 512] {
        let reps = 200;
        for _ in 0..10 { std::hint::black_box(build(n)); }

        let t = std::time::Instant::now();
        for _ in 0..reps { std::hint::black_box(build(n)); }
        let tb = t.elapsed().as_secs_f64() * 1e6 / reps as f64;

        let holder = build(n);
        let tree = holder.tree();
        let t = std::time::Instant::now();
        for _ in 0..reps { std::hint::black_box(layout::solve(tree, vp, &mut m)); }
        let tl = t.elapsed().as_secs_f64() * 1e6 / reps as f64;

        let l = layout::solve(tree, vp, &mut m);
        let t = std::time::Instant::now();
        let mut cmds = 0;
        for _ in 0..reps { let d = display::flatten(tree, &l); cmds = d.len(); std::hint::black_box(&d); }
        let tf = t.elapsed().as_secs_f64() * 1e6 / reps as f64;

        // Same layout, but with metrics that do no font work at all. The gap
        // is what text measurement costs inside the layout traversal.
        let mut fixed = FixedMetrics::default();
        let t = std::time::Instant::now();
        for _ in 0..reps { std::hint::black_box(layout::solve(tree, vp, &mut fixed)); }
        let tfix = t.elapsed().as_secs_f64() * 1e6 / reps as f64;
        let mut c = Counting { inner: &mut m, calls: 0, distinct: Default::default() };
        let _ = layout::solve(tree, vp, &mut c);
        let (calls, distinct) = (c.calls, c.distinct.len());
        println!("{n:>8} {tb:>10.0} {tl:>10.0} {tf:>10.0} {cmds:>10} {tfix:>12.0} {calls:>7} {distinct:>9}");
    }
}
