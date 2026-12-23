//! The `.flui` file: a [`Scene`] written to disk.
//!
//! What lets a scene made in one program be drawn in another: `--dump` writes
//! one, and the viewer opens one as a [`SceneFile`], re-reading it when it
//! changes. That is how
//! the renderer is developed without a UI in front of it, and how a frame is
//! kept to look at later.
//!
//! # Stability
//!
//! Versioned and checked. This is a debugging and tooling format between two
//! builds of the same code, not an archival one: a version bump is a hard
//! error rather than a migration, because a silently misread scene is worse
//! than a refusal.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;

use crate::{App, NextFrame, Scheme};

/// File magic: "FLUI" and a byte that is not valid UTF-8 continuation, so a
/// scene file is never mistaken for text.
pub const MAGIC: [u8; 5] = *b"FLUI\x00";

/// Bumped whenever the encoding of any type in a scene changes.
///
/// 2: `Semantics` gained a `Control`, so a control declares how it is driven
/// rather than having it inferred from its `Role`.
///
/// 3: `Physical::emissive`, a scalar multiplying the primitive's own colour,
/// became `Physical::emission`, a colour of its own. A surface reflects and
/// emits independently now, so the two cannot share a slot.
///
/// 4: albedo, material and emission left `Physical` for a `Finish` per drawn
/// surface. A command that draws two -- a rect with a border, a path with a
/// fill and a stroke -- carries two, so what a decoder must read is no longer
/// one set of terms per command.
///
/// 5: `Physical::plane`, the elevation a command's profile is shaped from. A
/// profile is a ramp between two heights and only carried one, so it could be
/// scaled from zero and nothing else -- which made a child's `elevation` stop
/// meaning its own relief as soon as its parent was raised.
///
/// 6: `Profile::Dome` takes an optional rim angle. A half-ellipsoid's rim is
/// vertical whatever its height, so the angle a dome meets its plane at was not
/// a thing a document could choose.
///
/// 7: the rig carries the studio every surface reflects -- `studio_sweep`,
/// `studio_floor`, `studio_card` and `studio_horizon_deg` -- so a scene file
/// says what its surfaces reflect as well as what lights them.
///
/// 8: a material carries `clearcoat`, a lacquer over it.
///
/// 9: a material carries `clearcoat_roughness`, `sheen` and
/// `sheen_roughness`: a coat need not be polished, and fibres over a surface
/// are a layer of their own.
///
/// 10: a material carries a `texture`, and a display list the `scale` its fit
/// applied, which is what a texture's lengths are multiplied by.
///
/// 11: a command's `Physical` carries its texture `seed`.
///
/// 12: `Profile::Cylinder`, a solid turned about a horizontal or vertical axis.
///
/// 13: `Profile::Cylinder` takes an optional rim angle.
///
/// 14: every drawing command carries its node's `Key`, which says which node
/// it is from frame to frame.
///
/// 15: every drawing command carries its `Motion`, how it moves when it
/// changes.
///
/// 16: every drawing command carries its `Entry`, how it comes and goes.
///
/// 17: a scene no longer carries its viewport beside its display list's.
///
/// 18: `Profile::Edge`, a plateau with a shaped edge on each side.
///
/// 19: an edge's `plateau_radius`, and a rect's `cuts`.
///
/// 20: a cut's `fillet`.
pub const VERSION: u16 = 20;

/// Why a scene could not be read or written.
#[derive(Debug)]
pub enum Error {
    /// The bytes do not begin with [`MAGIC`].
    NotAScene,
    /// Written by a different version of the format.
    Version { found: u16, expected: u16 },
    /// The header is present but the body is truncated or malformed.
    Malformed(postcard::Error),
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotAScene => write!(f, "not a fairlightui scene file"),
            Error::Version { found, expected } => write!(
                f,
                "scene is format version {found}, this build reads {expected}; \
                 regenerate it rather than trusting a misread"
            ),
            Error::Malformed(e) => write!(f, "malformed scene: {e}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Encode a scene, header and all.
pub fn to_bytes(scene: &Scene) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    let body = postcard::to_allocvec(scene).map_err(Error::Malformed)?;
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decode a scene, checking the header first.
pub fn from_bytes(bytes: &[u8]) -> Result<Scene, Error> {
    const HEADER: usize = MAGIC.len() + 2;
    if bytes.len() < HEADER || bytes[..MAGIC.len()] != MAGIC {
        return Err(Error::NotAScene);
    }
    let found = u16::from_le_bytes([bytes[MAGIC.len()], bytes[MAGIC.len() + 1]]);
    if found != VERSION {
        return Err(Error::Version { found, expected: VERSION });
    }
    postcard::from_bytes(&bytes[HEADER..]).map_err(Error::Malformed)
}

/// Write a scene to a file.
pub fn write(path: impl AsRef<Path>, scene: &Scene) -> Result<(), Error> {
    std::fs::write(path, to_bytes(scene)?)?;
    Ok(())
}

/// Read a scene from a file.
pub fn read(path: impl AsRef<Path>) -> Result<Scene, Error> {
    from_bytes(&std::fs::read(path)?)
}

/// An [`App`] that is a `.flui` file on disk, re-read every frame.
///
/// A picture, not a program: the router still hit-tests it, but there is no
/// model for an intent to land in. Re-reading is what makes hot reload a file
/// watch -- leave the viewer open and rewrite the file.
pub struct SceneFile {
    path: PathBuf,
    /// The last scene that parsed.
    ///
    /// A generator rewriting the file is not atomic, so a frame can land on a
    /// half-written one; showing the previous scene for that frame is the only
    /// answer that is not a lie about what the file contains.
    last: RefCell<Scene>,
    /// When the file was last written, as of the last time it was read.
    stamp: Cell<Option<SystemTime>>,
}

impl SceneFile {
    /// Read `path` now, so a bad path fails before a window opens.
    pub fn open(path: impl AsRef<Path>) -> SceneFile {
        let path = path.as_ref().to_path_buf();
        let scene = read(&path).unwrap_or_else(|e| {
            eprintln!("{}: {e}", path.display());
            std::process::exit(1);
        });
        let stamp = Cell::new(modified(&path));
        SceneFile { path, last: RefCell::new(scene), stamp }
    }
}

/// When `path` was last written, if that can be said.
fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl App for SceneFile {
    /// A scene file is a picture with its paint already decided, so it has
    /// one look whatever is asked.
    fn scheme(&mut self, _scheme: Scheme) {}

    /// Nor are its sizes, which were laid out when it was written.
    fn text_scale(&mut self, _scale: f32) {}

    fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
        self.stamp.set(modified(&self.path));
        if let Ok(fresh) = read(&self.path) {
            *self.last.borrow_mut() = fresh;
        }
        self.last.borrow().clone()
    }

    /// A scene file has no clock, so it changes only when it is rewritten.
    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(fairlightui_host::RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        modified(&self.path) != self.stamp.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::color::Color;
    use fairlightui_core::display::Cmd;
    use fairlightui_core::prelude::*;
    use fairlightui_core::material::Material;

    fn sample() -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
            b.child(
                Node::rounded(Style::stack().at(4.0, 4.0).size(40.0, 20.0), Color::hex(0x3f3f3f), 3.0)
                    .relief(Relief::raised(1.0).with_profile(Profile::Bevel(2.0)))
                    .id(Id::new("panel"))
                    .semantics(Semantics::new(Role::Button).label("MAIN").actions(Actions::ACTIVATE)),
                |b| {
                    b.leaf(Node::text(
                        Style::inset_fill(0.0),
                        TextSpec::new("MAIN".to_string(), Font::new(8.0).weight(700)),
                        Color::hex(0x9898a8),
                    ));
                },
            );
            b.leaf(
                Node::fill(Style::stack().at(4.0, 30.0).size(20.0, 6.0), Color::hex(0x4fc3f7))
                    .emission(Color::hex(0x4fc3f7).scale(6.0))
                    .id(Id::new("lamp")),
            );
            // An edge profile, the one whose sides carry units, an optional
            // angle each, and may be missing.
            let side = Edge { cove: Measure::Px(2.0), round: Measure::Pct(0.5), meet: Measure::Pct(0.4), angle: Some(0.7), plateau_radius: 3.0 };
            b.leaf(
                Node::rounded(Style::stack().at(26.0, 30.0).size(20.0, 8.0), Color::hex(0x3f3f3f), 2.0).relief(
                    Relief::raised(3.0)
                        .with_profile(Profile::Edge([Some(side), None, Some(Edge { angle: None, ..side }), None])),
                )
                // Cut by the lamp beside it, the one command with cuts.
                .carve([Carve { by: Id::new("lamp"), gap: 1.0, edge: Some(side), fillet: 2.0 }]),
            );
            b.leaf(Node::path(
                Style::stack().at(50.0, 4.0).size(10.0, 10.0),
                [PathCmd::MoveTo(0.0, 0.0), PathCmd::LineTo(1.0, 1.0)].as_slice(),
                Stroke::new(Color::WHITE, 1.5).cap(LineCap::Round),
            ));
            b.leaf(
                Node::filled_path(
                    Style::stack().at(62.0, 4.0).size(10.0, 10.0),
                    [
                        PathCmd::MoveTo(0.0, 1.0),
                        PathCmd::LineTo(0.5, 0.0),
                        PathCmd::LineTo(1.0, 1.0),
                        PathCmd::Close,
                    ]
                    .as_slice(),
                    Color::hex(0x9898a8),
                )
                // A lit outline over an unlit interior: the one pairing that
                // does not fit in the node's single emission, so the one a
                // round trip could lose without any other field noticing.
                .stroked(Stroke::new(Color::WHITE, 1.0).with_emission(Color::hex(0x4fc3f7).scale(6.0))),
            );
            // More columns than the box is wide, so the file has to carry the
            // series rather than the geometry: a decoder that resolved it early
            // would lose the samples the display might have been able to show.
            b.leaf(Node::columns(
                Style::stack().at(4.0, 20.0).size(20.0, 8.0),
                (0..64).map(|i| Column::new(i as f32 / 128.0, 1.0)).collect::<Vec<_>>(),
                Color::hex(0x9898a8),
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(80.0, 40.0), &mut m);
        let dl = display::flatten(tree, &l);

        let mut mats = MaterialTable::new();
        mats.push(Material { name: "lens".into(), roughness: 0.15, ..Default::default() });
        Scene::new(dl, mats, Lighting::STUDIO)
    }

    #[test]
    fn a_scene_survives_a_round_trip() {
        let a = sample();
        let bytes = to_bytes(&a).unwrap();
        let b = from_bytes(&bytes).unwrap();

        // The display list is the payload, so compare it exactly.
        assert_eq!(a.display.cmds.len(), b.display.cmds.len());
        assert_eq!(a.display.cmds, b.display.cmds);
        assert_eq!(a.display.semantics, b.display.semantics);
        assert_eq!(a.viewport(), b.viewport());
        assert_eq!(a.lighting, b.lighting);
        assert_eq!(a.materials.len(), b.materials.len());
    }

    #[test]
    fn the_snapshot_of_a_decoded_scene_is_identical() {
        // The strongest statement available without a renderer: whatever the
        // encoding does to the bits, the scene reads the same afterwards.
        let a = sample();
        let b = from_bytes(&to_bytes(&a).unwrap()).unwrap();
        assert_eq!(a.display.snapshot(), b.display.snapshot());
    }

    #[test]
    fn physical_metadata_survives() {
        let b = from_bytes(&to_bytes(&sample()).unwrap()).unwrap();
        let elevations: Vec<f32> = b
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { physical, .. } => Some(physical.elevation),
                _ => None,
            })
            .collect();
        assert!(elevations.contains(&1.0), "the raised panel lost its elevation: {elevations:?}");

        // Emission is a colour, so what has to survive is all three channels
        // and not a drive: the indicator emits its own hue at six times white.
        let want = Color::hex(0x4fc3f7).scale(6.0);
        let emitted: Vec<Color> = b
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { finish, .. } => Some(finish.emission),
                _ => None,
            })
            .collect();
        assert!(
            emitted.iter().any(|e| e.r == want.r && e.g == want.g && e.b == want.b),
            "the indicator lost its light: {emitted:?}"
        );

        assert!(
            b.display.cmds.iter().any(|c| matches!(
                c,
                Cmd::Rect { physical, .. } if matches!(physical.profile, Profile::Bevel(_))
            )),
            "a profile was lost"
        );
    }

    #[test]
    fn text_and_paths_survive() {
        let b = from_bytes(&to_bytes(&sample()).unwrap()).unwrap();
        let text = b.display.cmds.iter().find_map(|c| match c {
            Cmd::Text { spec, .. } => Some(spec.clone()),
            _ => None,
        });
        let spec = text.expect("the label vanished");
        assert_eq!(spec.text.as_str(), "MAIN");
        assert_eq!(spec.font.weight, 700);

        let path = b.display.cmds.iter().find_map(|c| match c {
            Cmd::Path { cmds, stroke, .. } => Some((cmds.clone(), *stroke)),
            _ => None,
        });
        let (cmds, stroke) = path.expect("the path vanished");
        assert_eq!(cmds.len(), 2);
        assert_eq!(stroke.expect("the stroke vanished").cap, LineCap::Round);
    }

    #[test]
    fn a_column_series_survives_as_data_not_as_rectangles() {
        let b = from_bytes(&to_bytes(&sample()).unwrap()).unwrap();
        let series = b.display.cmds.iter().find_map(|c| match c {
            Cmd::Columns { values, rect, .. } => Some((values.clone(), *rect)),
            _ => None,
        });
        let (values, rect) = series.expect("the series vanished");
        // All 64 samples, not the 20 the box could draw at this size.
        assert_eq!(values.len(), 64);
        assert_eq!(values[0], Column::new(0.0, 1.0));
        assert_eq!(rect.w, 20.0);
    }

    #[test]
    fn a_fill_and_its_stroke_both_survive() {
        let b = from_bytes(&to_bytes(&sample()).unwrap()).unwrap();
        let both = b.display.cmds.iter().find_map(|c| match c {
            Cmd::Path { fill: Some(f), stroke: Some(s), .. } => Some((*f, *s)),
            _ => None,
        });
        let (fill, stroke) = both.expect("the filled path vanished");
        assert_eq!(fill.albedo, Brush::Solid(Color::hex(0x9898a8)));
        assert_eq!(stroke.width, 1.0);
        // A finish per surface, so a lit outline over an unlit interior is two
        // different payloads in one command -- the pairing a decoder cannot
        // reconstruct from anything else, and so the one worth pinning.
        assert!(stroke.finish.emission.b > 1.0, "{:?}", stroke.finish.emission);
        assert_eq!(fill.emission, Color::BLACK, "the interior gained a light");
        // And a stroke-only path is still stroke-only rather than gaining one.
        assert!(b.display.cmds.iter().any(|c| matches!(c, Cmd::Path { fill: None, .. })));
    }

    #[test]
    fn material_names_survive_so_a_viewer_can_name_them() {
        let b = from_bytes(&to_bytes(&sample()).unwrap()).unwrap();
        assert_eq!(b.materials.find("lens").map(|i| i.0), Some(1));
    }

    #[test]
    fn emissive_colours_above_white_survive() {
        // The one place a lossy encoding would quietly ruin the point of the
        // whole pipeline.
        let mut s = sample();
        s.display.cmds.push(Cmd::Rect {
            rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            radius: Corners::ZERO,
            finish: Finish::new(Color::linear(6.0, 3.0, 0.5, 1.0))
                .with_emission(Color::linear(12.0, 6.0, 1.0, 1.0)),
            border: None,
            physical: Physical::default(),
            cuts: Default::default(),
            id: None,
            key: fairlightui_core::node::Key::ROOT,
            motion: fairlightui_core::motion::Motion::Still,
            entry: fairlightui_core::motion::Entry::None,
        });
        let b = from_bytes(&to_bytes(&s).unwrap()).unwrap();
        match b.display.cmds.last().unwrap() {
            Cmd::Rect { finish, .. } => {
                let c = finish.solid();
                assert_eq!((c.r, c.g, c.b), (6.0, 3.0, 0.5));
                let e = finish.emission;
                assert_eq!((e.r, e.g, e.b), (12.0, 6.0, 1.0));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_non_scene_is_refused() {
        assert!(matches!(from_bytes(b"not a scene at all"), Err(Error::NotAScene)));
        assert!(matches!(from_bytes(b""), Err(Error::NotAScene)));
    }

    #[test]
    fn a_future_version_is_refused_rather_than_misread() {
        let mut bytes = to_bytes(&sample()).unwrap();
        bytes[MAGIC.len()] = 99;
        match from_bytes(&bytes) {
            Err(Error::Version { found, expected }) => {
                assert_eq!(found, 99);
                assert_eq!(expected, VERSION);
            }
            other => panic!("expected a version error, got {other:?}"),
        }
    }

    #[test]
    fn a_truncated_body_is_an_error_not_a_panic() {
        let bytes = to_bytes(&sample()).unwrap();
        let cut = &bytes[..bytes.len() / 2];
        assert!(matches!(from_bytes(cut), Err(Error::Malformed(_))));
    }

    #[test]
    fn a_file_round_trips() {
        let dir = std::env::temp_dir().join("fairlightui-scenefile-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.flui");
        let a = sample();
        write(&path, &a).unwrap();
        let b = read(&path).unwrap();
        assert_eq!(a.display.snapshot(), b.display.snapshot());
        let _ = std::fs::remove_file(&path);
    }
}
