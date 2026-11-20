//! A 10x10 or 5x5 nonogram, with a new puzzle generated for every game at the
//! chosen level and of the chosen kind of picture.
//!
//!     cargo run -p fairlightui-view --example nonogram
//!     cargo run -p fairlightui-view --example nonogram -- --png /tmp/nonogram.png
//!     NONOGRAM_SEED=7 NONOGRAM_SIZE=5 NONOGRAM_LEVEL=hard NONOGRAM_PICTURE=blobs \
//!         cargo run -p fairlightui-view --example nonogram
//!
//! The work is split along the line the language draws. `puzzle.rs` is the
//! part a document cannot say -- randomness, a solver, a verdict over a
//! hundred cells -- and `board.fui` is the board, which is everything you
//! see of it. `Board` joins them as the board component's controller: it
//! writes the clues, the cells and whether each line is satisfied into the
//! board's slots, reads back what a click wrote, and hears through the slots
//! `nonogram.fui` passes it when the header or the options ask for a new
//! puzzle. The documents are reloaded when one is saved, and the game keeps
//! its place across the reload because the game's state lives here, not
//! there.

mod pattern;
mod puzzle;
mod wfc;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};
use rmx::rand::SeedableRng as _;
use rmx::rand_pcg::Pcg64;

use pattern::Pattern;
use puzzle::{Puzzle, Tier};

const EMPTY: u8 = 0;
const FILLED: u8 = 1;

/// The game, behind the board component.
struct Board {
    rng: Pcg64,
    /// How hard the puzzle is.
    tier: Tier,
    /// What the puzzle is a picture of.
    pattern: Pattern,
    puzzle: Puzzle,
    /// Empty, filled or marked, as the document numbers them.
    cells: Vec<Vec<u8>>,
    /// The board before each change, latest last.
    ///
    /// A snapshot is taken as a gesture on a cell begins, so a stroke across
    /// a row is one entry however many cells it changed.
    history: Vec<Vec<Vec<u8>>>,
}

impl Board {
    fn new(seed: u64, n: usize, tier: Tier, pattern: Pattern) -> Board {
        let mut rng = Pcg64::seed_from_u64(seed);
        let puzzle = Puzzle::generate(n, tier, pattern, &mut rng);
        Board { rng, tier, pattern, puzzle, cells: vec![vec![EMPTY; n]; n], history: Vec::new() }
    }

    fn size(&self) -> usize {
        self.puzzle.size()
    }

    fn filled(&self) -> puzzle::Grid {
        self.cells.iter().map(|row| row.iter().map(|&c| c == FILLED).collect()).collect()
    }

    /// Start over on a new puzzle of what the board was last asked for.
    ///
    /// A level the picture or size does not offer becomes the nearest one it
    /// does, and the level buttons show the change.
    fn fresh(&mut self, scope: &Scope<'_>) {
        let num = |name: &str| scope.get(name).as_num().expect("the board's slots are numbers");
        let n = num("n") as usize;
        let pattern = Pattern::ALL[num("pattern") as usize];
        let asked = Tier::ALL[num("level") as usize];
        let tier = Tier::ALL
            .into_iter()
            .filter(|&t| pattern.offers(n, t))
            .min_by_key(|&t| ((t as i32 - asked as i32).abs(), t))
            .expect("every picture offers easy");
        self.tier = tier;
        self.pattern = pattern;
        self.puzzle = Puzzle::generate(n, tier, pattern, &mut self.rng);
        self.cells = vec![vec![EMPTY; n]; n];
        self.history.clear();
    }

    /// Read back what the grid wrote.
    fn absorb(&mut self, scope: &Scope<'_>) {
        let n = self.size();
        let Value::List(cells) = scope.get("cells") else { panic!("the board's cells are a list") };
        assert_eq!(cells.len(), n * n, "the grid wrote a board of another size");
        for (i, s) in cells.iter().enumerate() {
            self.cells[i / n][i % n] = s.as_num().expect("a cell is a number") as u8;
        }
    }

    /// Write everything the board reads.
    fn sync(&self, scope: &mut Scope<'_>) {
        let filled = self.filled();
        let clues = |cs: &[Vec<u8>]| list(cs.iter().map(|c| {
            // A line with no runs is written as a zero, which is what a
            // printed puzzle does, rather than as nothing at all.
            let c = if c.is_empty() { &[0][..] } else { c };
            list(c.iter().map(|&n| Value::num(n as f32)))
        }));
        let done = |line: fn(&puzzle::Grid, usize) -> Vec<bool>, clues: &[Vec<u8>]| {
            list((0..self.size()).map(|i| Value::Bool(puzzle::clue(&line(&filled, i)) == clues[i])))
        };

        scope.set("rows", clues(&self.puzzle.rows));
        scope.set("cols", clues(&self.puzzle.cols));
        scope.set("row_done", done(puzzle::row, &self.puzzle.rows));
        scope.set("col_done", done(puzzle::col, &self.puzzle.cols));
        // The generator only keeps puzzles with one answer, so matching the
        // solution and satisfying every clue are the same thing.
        scope.set("solved", Value::Bool(filled == self.puzzle.solution));
        scope.set("n", Value::num(self.size() as f32));
        scope.set("level", Value::num(self.tier as u8 as f32));
        scope.set("pattern", Value::num(self.pattern as u8 as f32));
        scope.set("offered", list(Tier::ALL.into_iter().map(|t| Value::Bool(self.pattern.offers(self.size(), t)))));
        scope.set("cells", list(self.cells.iter().flatten().map(|&s| Value::num(s as f32))));
    }

    fn is_cell(&self, scope: &Scope<'_>, id: fairlightui_core::node::Id) -> bool {
        (0..self.size() * self.size()).any(|i| id == scope.id("cells").indexed(i))
    }
}

impl Controller for Board {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.sync(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        // A `Begin` writes nothing, so the cells are still as they were; what
        // the gesture goes on to write is heard as `cells` changing.
        if let Action::Begin { id } = action
            && self.is_cell(scope, id)
        {
            self.history.push(self.cells.clone());
        }
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        match slot {
            "cells" => self.absorb(scope),
            "fresh" | "n" | "level" | "pattern" => self.fresh(scope),
            "clear" => {
                let n = self.size();
                self.history.push(std::mem::replace(&mut self.cells, vec![vec![EMPTY; n]; n]));
            }
            "undo" => {
                if let Some(before) = self.history.pop() {
                    self.cells = before;
                }
            }
            // FILL/MARK, which is the grid's business alone.
            "marking" => return,
            other => unreachable!("the board reads `{other}` and does nothing with it"),
        }
        self.sync(scope);
    }
}

/// The screen, hosting the board.
struct Nonogram {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the screen was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
}

impl Nonogram {
    fn new(path: PathBuf, seed: u64, n: usize, tier: Tier, pattern: Pattern) -> Nonogram {
        let doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let board = path.with_file_name("board.fui");
        let stamp = RefCell::new(doc.stamp());
        let mut hosted = Hosted::new(doc);
        hosted.control(board, move |_| Box::new(Board::new(seed, n, tier, pattern)));
        Nonogram { path, hosted: RefCell::new(hosted), stamp }
    }

    /// Reparse if a file was saved, keeping the game where it was.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;
        match Document::open(&self.path) {
            Ok(doc) => {
                *self.stamp.borrow_mut() = doc.stamp();
                match self.hosted.borrow_mut().reload(doc) {
                    Ok(()) => eprintln!("{}: reloaded", self.path.display()),
                    Err(e) => eprintln!("{}: changed, and will not draw in this scheme\n{e}", self.path.display()),
                }
            }
            Err(e) => eprintln!("{}: changed, and will not parse\n{e}", self.path.display()),
        }
    }
}

impl fairlightui_view::App for Nonogram {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        let scene = hosted.frame(t, metrics);
        for w in hosted.doc.take_warnings() {
            eprint!("{w}");
        }
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: fairlightui_view::Scheme) {
        if let Err(e) = self.hosted.borrow_mut().doc.set_scheme(scheme) {
            eprintln!("{}: will not draw {scheme}\n{e}", self.path.display());
        }
    }

    fn title(&self) -> &str {
        "fairlightui - nonogram"
    }
}

fn list(xs: impl Iterator<Item = Value>) -> Value {
    Value::List(xs.collect::<Arc<[Value]>>())
}

fn main() {
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/nonogram/nonogram.fui"));
    let seed = match std::env::var("NONOGRAM_SEED") {
        Ok(s) => s.parse().expect("NONOGRAM_SEED is a number"),
        Err(_) => SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos() as u64,
    };
    let n = match std::env::var("NONOGRAM_SIZE") {
        Ok(s) => match s.parse() {
            Ok(n @ (5 | 10)) => n,
            _ => panic!("NONOGRAM_SIZE is 5 or 10"),
        },
        Err(_) => 10,
    };
    let tier = match std::env::var("NONOGRAM_LEVEL").as_deref() {
        Ok("easy") => Tier::Easy,
        Ok("medium") | Err(_) => Tier::Medium,
        Ok("hard") => Tier::Hard,
        Ok("expert") => Tier::Expert,
        Ok(_) => panic!("NONOGRAM_LEVEL is easy, medium, hard or expert"),
    };
    let pattern = match std::env::var("NONOGRAM_PICTURE").as_deref() {
        Ok("random") | Err(_) => Pattern::Random,
        Ok("shapes") => Pattern::Shapes,
        Ok("blobs") => Pattern::Blobs,
        Ok("caves") => Pattern::Caves,
        Ok("truchet") => Pattern::Truchet,
        Ok("mirror") => Pattern::Mirror,
        Ok("pipes") => Pattern::Pipes,
        Ok("circuit") => Pattern::Circuit,
        Ok(_) => panic!("NONOGRAM_PICTURE is random, shapes, blobs, caves, truchet, mirror, pipes or circuit"),
    };
    assert!(pattern.offers(n, tier), "{pattern:?} is not offered at {tier:?} on {n}x{n}");
    fairlightui_view::run(Nonogram::new(path, seed, n, tier, pattern));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Point;
    use fairlightui_core::interact::{Button, Event};
    use fairlightui_core::node::Id;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    type Game = Nonogram;

    fn game(n: usize) -> Game {
        let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/nonogram/nonogram.fui"));
        let g = Nonogram::new(path, 7, n, Tier::Medium, Pattern::Random);
        // The board's controller is made when the board is first drawn.
        g.scene(0.0, &mut FixedMetrics::default());
        g
    }

    /// The game behind the board.
    fn board(g: &Game) -> std::cell::Ref<'_, Board> {
        std::cell::Ref::map(g.hosted.borrow(), |h| h.controller::<Board>("board").expect("the board is controlled"))
    }

    fn cells(g: &Game) -> Vec<Vec<u8>> {
        board(g).cells.clone()
    }

    fn cell(i: usize) -> Id {
        Id::new("board/cells").indexed(i)
    }

    fn marking(g: &Game) -> bool {
        g.hosted.borrow().doc.model.get("board/marking").and_then(Value::as_bool).unwrap_or(false)
    }

    fn click(g: &mut Game, ui: &mut Ui, id: Id) {
        click_with(g, ui, id, Button::Left);
    }

    fn click_with(g: &mut Game, ui: &mut Ui, id: Id, button: Button) {
        let mut m = FixedMetrics::default();
        let s = g.scene(0.0, &mut m);
        let e = s.display.semantics.iter().find(|e| e.id == Some(id)).expect("the control is drawn");
        let p = Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0);
        for ev in [Event::down(p, 0.0), Event::up(p, 0.05)] {
            let ev = ev.with_button(button);
            let s = g.scene(0.0, &mut m);
            for a in ui.event(ev, &s.display) {
                g.apply(a);
            }
        }
    }

    fn click_cell(g: &mut Game, ui: &mut Ui, r: usize, c: usize) {
        let id = cell(r * board(g).size() + c);
        click(g, ui, id);
    }

    fn empty(g: &Game) -> bool {
        cells(g).iter().flatten().all(|&c| c == EMPTY)
    }

    fn solved(g: &Game) -> bool {
        g.hosted.borrow().doc.model.get("solved").and_then(Value::as_bool).unwrap()
    }

    #[test]
    fn left_toggles_the_fill_and_right_the_mark() {
        let mut g = game(10);
        let mut ui = Ui::new();
        let id = cell(3 * 10 + 4);
        for (button, want) in [
            (Button::Left, 1),
            (Button::Left, 0),
            (Button::Right, 2),
            (Button::Right, 0),
            // Each replaces the other.
            (Button::Left, 1),
            (Button::Right, 2),
            (Button::Left, 1),
            (Button::Left, 0),
        ] {
            click_with(&mut g, &mut ui, id, button);
            assert_eq!(cells(&g)[3][4], want, "after {button:?}");
        }
        assert!(empty(&g));
    }

    #[test]
    fn a_stroke_along_a_row_fills_only_the_empty_cells() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_with(&mut g, &mut ui, cell(2), Button::Right);
        click_with(&mut g, &mut ui, cell(3), Button::Left);
        assert_eq!(cells(&g)[0], vec![0, 0, 2, 1, 0]);

        // From the first cell to the last, wandering half a cell down.
        let mut m = FixedMetrics::default();
        let s = g.scene(0.0, &mut m);
        let centre = |i: usize| {
            let e = s.display.semantics.iter().find(|e| e.id == Some(cell(i))).unwrap();
            Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
        };
        let (from, to) = (centre(0), centre(4));
        let to = Point::new(to.x, to.y + 14.0);
        for ev in [Event::down(from, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)] {
            let s = g.scene(0.0, &mut m);
            for a in ui.event(ev, &s.display) {
                g.apply(a);
            }
        }
        assert_eq!(cells(&g)[0], vec![1, 1, 2, 1, 1]);
        assert!(cells(&g)[1].iter().all(|&c| c == EMPTY), "the stroke strayed into the next row");
    }

    /// Drag from one cell to another, through the real router.
    fn stroke(g: &mut Game, ui: &mut Ui, from: usize, to: usize) {
        let mut m = FixedMetrics::default();
        let s = g.scene(0.0, &mut m);
        let centre = |i: usize| {
            let e = s.display.semantics.iter().find(|e| e.id == Some(cell(i))).unwrap();
            Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
        };
        let (from, to) = (centre(from), centre(to));
        for ev in [Event::down(from, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)] {
            let s = g.scene(0.0, &mut m);
            for a in ui.event(ev, &s.display) {
                g.apply(a);
            }
        }
    }

    #[test]
    fn undo_takes_back_a_click_a_whole_stroke_and_a_clear() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_with(&mut g, &mut ui, cell(7), Button::Right);
        stroke(&mut g, &mut ui, 0, 4);
        click(&mut g, &mut ui, Id::new("clear/hit"));
        assert!(empty(&g));

        click(&mut g, &mut ui, Id::new("board/undo/hit"));
        assert_eq!(cells(&g)[0], vec![1; 5]);
        click(&mut g, &mut ui, Id::new("board/undo/hit"));
        assert_eq!(cells(&g)[0], vec![0; 5], "one undo takes back the whole stroke");
        assert_eq!(cells(&g)[1][2], 2);
        click(&mut g, &mut ui, Id::new("board/undo/hit"));
        assert!(empty(&g));
        // Nothing left to undo, and asking again changes nothing.
        click(&mut g, &mut ui, Id::new("board/undo/hit"));
        assert!(empty(&g));
    }

    #[test]
    fn a_new_puzzle_cannot_undo_into_the_old_one() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_with(&mut g, &mut ui, cell(0), Button::Left);
        click(&mut g, &mut ui, Id::new("fresh/hit"));
        click(&mut g, &mut ui, Id::new("board/undo/hit"));
        assert!(empty(&g));
    }

    #[test]
    fn mark_mode_swaps_the_buttons() {
        let mut g = game(5);
        let mut ui = Ui::new();
        let id = cell(0);
        click(&mut g, &mut ui, Id::new("board/mode/hit"));
        assert!(marking(&g));
        click_with(&mut g, &mut ui, id, Button::Left);
        assert_eq!(cells(&g)[0][0], 2);
        click_with(&mut g, &mut ui, id, Button::Right);
        assert_eq!(cells(&g)[0][0], 1);
        click(&mut g, &mut ui, Id::new("board/mode/hit"));
        assert!(!marking(&g));
        click_with(&mut g, &mut ui, id, Button::Left);
        assert_eq!(cells(&g)[0][0], 0);
    }

    #[test]
    fn filling_the_solution_solves_it() {
        for n in [5, 10] {
            let mut g = game(n);
            let mut ui = Ui::new();
            let answer = board(&g).puzzle.solution.clone();
            for (r, row) in answer.iter().enumerate() {
                for (c, &filled) in row.iter().enumerate() {
                    if filled {
                        assert!(!solved(&g));
                        click_cell(&mut g, &mut ui, r, c);
                    }
                }
            }
            assert!(solved(&g), "{n}x{n}");
            let done = g.hosted.borrow().doc.model.get("board/row_done").cloned().unwrap();
            assert!((0..n).all(|i| done.index(i).and_then(|v| v.as_bool()) == Some(true)));
        }
    }

    #[test]
    fn clear_empties_the_board_and_new_changes_the_puzzle() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_cell(&mut g, &mut ui, 0, 0);
        click(&mut g, &mut ui, Id::new("clear/hit"));
        assert!(empty(&g));

        let before = board(&g).puzzle.solution.clone();
        click_cell(&mut g, &mut ui, 0, 0);
        click(&mut g, &mut ui, Id::new("fresh/hit"));
        assert!(empty(&g));
        assert_ne!(board(&g).puzzle.solution, before);
    }

    #[test]
    fn the_size_buttons_start_a_new_puzzle_at_that_size() {
        let mut g = game(10);
        let mut ui = Ui::new();
        click_cell(&mut g, &mut ui, 0, 0);
        click(&mut g, &mut ui, Id::new("options/hit"));
        click(&mut g, &mut ui, choice("size", 5));
        assert_eq!(board(&g).size(), 5);
        assert!(empty(&g));
        click(&mut g, &mut ui, Id::new("done/hit"));

        // The last cell of a 5x5 board is drawn, and one past it is not.
        assert!(drawn(&g, cell(24)));
        assert!(!drawn(&g, cell(25)));

        click(&mut g, &mut ui, Id::new("options/hit"));
        click(&mut g, &mut ui, choice("size", 10));
        assert_eq!(board(&g).size(), 10);
    }

    #[test]
    fn the_level_buttons_start_a_new_puzzle_at_that_level() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click(&mut g, &mut ui, Id::new("options/hit"));
        for (i, tier) in Tier::ALL.into_iter().enumerate().rev() {
            click(&mut g, &mut ui, choice("level", i));
            assert_eq!(board(&g).tier, tier);
            let graded = { let b = board(&g); puzzle::grade(&b.puzzle.rows, &b.puzzle.cols, Tier::Expert).map(|(_, t)| t) };
            assert_eq!(graded, Some(tier));
        }
    }

    #[test]
    fn the_picture_buttons_start_a_new_puzzle_of_that_picture() {
        let mut g = game(10);
        let mut ui = Ui::new();
        click(&mut g, &mut ui, Id::new("options/hit"));
        for (i, pattern) in Pattern::ALL.into_iter().enumerate() {
            click(&mut g, &mut ui, choice("picture", i));
            assert_eq!(board(&g).pattern, pattern);
        }
    }

    #[test]
    fn a_level_the_picture_does_not_offer_moves_to_the_nearest_and_cannot_be_chosen() {
        let mut g = game(10);
        let mut ui = Ui::new();
        click(&mut g, &mut ui, Id::new("options/hit"));
        assert_eq!(board(&g).tier, Tier::Medium);
        let truchet = Pattern::ALL.iter().position(|&p| p == Pattern::Truchet).unwrap();
        click(&mut g, &mut ui, choice("picture", truchet));
        assert_eq!(board(&g).pattern, Pattern::Truchet);
        // Easy and hard are as near as each other, and the easier wins.
        assert_eq!(board(&g).tier, Tier::Easy);
        assert!(!drawn(&g, choice("level", Tier::Medium as usize)));
        assert!(drawn(&g, choice("level", Tier::Hard as usize)));
    }

    /// The button of the `i`th choice of a setting on the options screen.
    fn choice(setting: &str, i: usize) -> Id {
        Id::new(&format!("{setting}[{i}]/pick/hit"))
    }

    fn drawn(g: &Game, id: Id) -> bool {
        let mut m = FixedMetrics::default();
        g.scene(0.0, &mut m).display.semantics.iter().any(|e| e.id == Some(id))
    }

    #[test]
    fn a_button_held_down_is_drawn_held_until_it_is_let_go() {
        let mut g = game(5);
        let mut ui = Ui::new();
        let mut m = FixedMetrics::default();
        let id = Id::new("fresh/hit");
        let frame = |g: &mut Game, ui: &Ui, m: &mut FixedMetrics| {
            g.pointer(ui.hover(), ui.pressed());
            g.scene(0.0, m).display
        };
        let up = frame(&mut g, &ui, &mut m);
        let e = up.semantics.iter().find(|e| e.id == Some(id)).unwrap();
        let p = Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0);

        ui.event(Event::down(p, 0.0), &up);
        let held = frame(&mut g, &ui, &mut m);
        // The button and the label sitting on it go down together.
        let face = |d: &fairlightui_core::display::DisplayList| {
            d.snapshot().lines().filter(|l| l.contains("elev=-0.5")).count()
        };
        assert_eq!((face(&up), face(&held)), (0, 2), "held, the button sits below the panel");

        for a in ui.event(Event::up(p, 0.05), &held) {
            g.apply(a);
        }
        let after = frame(&mut g, &ui, &mut m);
        assert_eq!(face(&after), face(&up), "it springs back");
    }

    #[test]
    fn options_replace_the_board_and_keep_the_game() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_cell(&mut g, &mut ui, 0, 0);
        assert!(!drawn(&g, choice("size", 5)));

        click(&mut g, &mut ui, Id::new("options/hit"));
        assert!(drawn(&g, choice("size", 5)));
        assert!(!drawn(&g, cell(0)));
        assert!(!drawn(&g, Id::new("fresh/hit")));

        // Leaving without a change returns to the same game.
        click(&mut g, &mut ui, Id::new("done/hit"));
        assert!(drawn(&g, cell(0)));
        assert_eq!(cells(&g)[0][0], FILLED);
    }
}
