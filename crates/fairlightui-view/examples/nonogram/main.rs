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
//! hundred cells -- and `nonogram.fui` is the board, which is everything you
//! see. They meet in the document's model: this side writes the clues, the
//! cells and whether each line is satisfied, and reads back what a click
//! wrote. The document is reloaded when it is saved, and the game keeps its
//! place across the reload because the game's state lives here, not there.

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
use fairlightui_lang::{Document, Hosted, Value};
use rmx::rand::SeedableRng as _;
use rmx::rand_pcg::Pcg64;

use pattern::Pattern;
use puzzle::{Puzzle, Tier};

const EMPTY: u8 = 0;
const FILLED: u8 = 1;

struct Game {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the board was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
    rng: Pcg64,
    /// How hard the next puzzle is to be.
    tier: Tier,
    /// What the next puzzle is to be a picture of.
    pattern: Pattern,
    puzzle: Puzzle,
    /// Empty, filled or marked, as the document numbers them.
    cells: Vec<Vec<u8>>,
    /// Whether a left click marks rather than fills.
    marking: bool,
    /// The board before each change, latest last.
    ///
    /// A snapshot is taken as a gesture on a cell begins, so a stroke across
    /// a row is one entry however many cells it changed.
    history: Vec<Vec<Vec<u8>>>,
}

impl Game {
    fn new(path: PathBuf, seed: u64, n: usize, tier: Tier, pattern: Pattern) -> Game {
        let doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let mut rng = Pcg64::seed_from_u64(seed);
        let puzzle = Puzzle::generate(n, tier, pattern, &mut rng);
        let game = Game {
            stamp: RefCell::new(doc.stamp()),
            path,
            hosted: RefCell::new(Hosted::new(doc)),
            rng,
            tier,
            pattern,
            puzzle,
            cells: vec![vec![EMPTY; n]; n],
            marking: false,
            history: Vec::new(),
        };
        game.sync();
        game
    }

    fn size(&self) -> usize {
        self.puzzle.size()
    }

    fn filled(&self) -> puzzle::Grid {
        self.cells.iter().map(|row| row.iter().map(|&c| c == FILLED).collect()).collect()
    }

    /// Start over on a new puzzle of `n` by `n`, at `tier`, drawn from `pattern`.
    fn fresh(&mut self, n: usize, tier: Tier, pattern: Pattern) {
        self.tier = tier;
        self.pattern = pattern;
        self.puzzle = Puzzle::generate(n, tier, pattern, &mut self.rng);
        self.cells = vec![vec![EMPTY; n]; n];
        self.history.clear();
    }

    fn is_cell(&self, id: Id) -> bool {
        (0..self.size() * self.size()).any(|i| id == Id::new("cells").indexed(i))
    }

    /// Write everything the document reads.
    fn sync(&self) {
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

        let model = &mut self.hosted.borrow_mut().doc.model;
        model.set("rows", clues(&self.puzzle.rows));
        model.set("cols", clues(&self.puzzle.cols));
        model.set("row_done", done(puzzle::row, &self.puzzle.rows));
        model.set("col_done", done(puzzle::col, &self.puzzle.cols));
        // The generator only keeps puzzles with one answer, so matching the
        // solution and satisfying every clue are the same thing.
        model.set("solved", Value::Bool(filled == self.puzzle.solution));
        model.set("n", Value::num(self.size() as f32));
        model.set("level", Value::num(self.tier as u8 as f32));
        model.set("pattern", Value::num(self.pattern as u8 as f32));
        model.set("offered", list(Tier::ALL.into_iter().map(|t| Value::Bool(self.pattern.offers(self.size(), t)))));
        model.set("marking", Value::Bool(self.marking));
        model.set("fresh", Value::num(0.0));
        model.set("clear", Value::num(0.0));
        model.set("undo", Value::num(0.0));
        for (r, row) in self.cells.iter().enumerate() {
            for (c, &s) in row.iter().enumerate() {
                model.set(&slot(self.size(), r, c), Value::num(s as f32));
            }
        }
    }

    /// Read back what the document wrote, and act on the buttons.
    fn absorb(&mut self) {
        let n = self.size();
        let hosted = self.hosted.borrow();
        let model = &hosted.doc.model;
        let num = |name: &str| model.get(name).and_then(Value::as_num).expect("the game writes every slot it reads");
        let fresh = num("fresh") != 0.0;
        let clear = num("clear") != 0.0;
        let undo = num("undo") != 0.0;
        let size = num("n") as usize;
        let tier = Tier::ALL[num("level") as usize];
        let pattern = Pattern::ALL[num("pattern") as usize];
        self.marking = model.get("marking").and_then(Value::as_bool).expect("the game writes every slot it reads");
        for r in 0..n {
            for c in 0..n {
                self.cells[r][c] = num(&slot(n, r, c)) as u8;
            }
        }
        drop(hosted);

        if fresh || size != n || tier != self.tier || pattern != self.pattern {
            // A level the new picture or size does not offer becomes the
            // nearest one it does, and the buttons show the change.
            let tier = Tier::ALL
                .into_iter()
                .filter(|&t| pattern.offers(size, t))
                .min_by_key(|&t| ((t as i32 - tier as i32).abs(), t))
                .expect("every picture offers easy");
            self.fresh(size, tier, pattern);
        } else if clear {
            self.history.push(std::mem::replace(&mut self.cells, vec![vec![EMPTY; n]; n]));
        } else if undo && let Some(before) = self.history.pop() {
            self.cells = before;
        }
    }

    /// Reparse if the file was saved, keeping the game where it was.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;
        match Document::open(&self.path) {
            Ok(doc) => {
                *self.stamp.borrow_mut() = doc.stamp();
                self.hosted.borrow_mut().reload(doc);
                self.sync();
                eprintln!("{}: reloaded", self.path.display());
            }
            Err(e) => eprintln!("{}: changed, and will not parse\n{e}", self.path.display()),
        }
    }
}

impl fairlightui_view::App for Game {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        let scene = hosted.frame(t, metrics);
        for w in hosted.doc.take_warnings() {
            eprint!("{w}");
        }
        scene
    }

    fn apply(&mut self, action: Action) {
        if let Action::Begin { id } = action
            && self.is_cell(id)
        {
            self.history.push(self.cells.clone());
        }
        self.hosted.borrow_mut().apply(action);
        self.absorb();
        self.sync();
    }

    fn title(&self) -> &str {
        "fairlightui - nonogram"
    }
}

fn slot(n: usize, r: usize, c: usize) -> String {
    format!("c{}", r * n + c)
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
    fairlightui_view::run(Game::new(path, seed, n, tier, pattern));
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

    fn game(n: usize) -> Game {
        let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/nonogram/nonogram.fui"));
        Game::new(path, 7, n, Tier::Medium, Pattern::Random)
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
        let id = Id::new("cells").indexed(r * g.size() + c);
        click(g, ui, id);
    }

    fn empty(g: &Game) -> bool {
        g.cells.iter().flatten().all(|&c| c == EMPTY)
    }

    fn solved(g: &Game) -> bool {
        g.hosted.borrow().doc.model.get("solved").and_then(Value::as_bool).unwrap()
    }

    #[test]
    fn left_toggles_the_fill_and_right_the_mark() {
        let mut g = game(10);
        let mut ui = Ui::new();
        let id = Id::new("cells").indexed(3 * 10 + 4);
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
            assert_eq!(g.cells[3][4], want, "after {button:?}");
        }
        assert!(empty(&g));
    }

    #[test]
    fn a_stroke_along_a_row_fills_only_the_empty_cells() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_with(&mut g, &mut ui, Id::new("cells").indexed(2), Button::Right);
        click_with(&mut g, &mut ui, Id::new("cells").indexed(3), Button::Left);
        assert_eq!(g.cells[0], vec![0, 0, 2, 1, 0]);

        // From the first cell to the last, wandering half a cell down.
        let mut m = FixedMetrics::default();
        let s = g.scene(0.0, &mut m);
        let centre = |i: usize| {
            let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("cells").indexed(i))).unwrap();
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
        assert_eq!(g.cells[0], vec![1, 1, 2, 1, 1]);
        assert!(g.cells[1].iter().all(|&c| c == EMPTY), "the stroke strayed into the next row");
    }

    /// Drag from one cell to another, through the real router.
    fn stroke(g: &mut Game, ui: &mut Ui, from: usize, to: usize) {
        let mut m = FixedMetrics::default();
        let s = g.scene(0.0, &mut m);
        let centre = |i: usize| {
            let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("cells").indexed(i))).unwrap();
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
        click_with(&mut g, &mut ui, Id::new("cells").indexed(7), Button::Right);
        stroke(&mut g, &mut ui, 0, 4);
        click(&mut g, &mut ui, Id::new("clear/hit"));
        assert!(empty(&g));

        click(&mut g, &mut ui, Id::new("undo/hit"));
        assert_eq!(g.cells[0], vec![1; 5]);
        click(&mut g, &mut ui, Id::new("undo/hit"));
        assert_eq!(g.cells[0], vec![0; 5], "one undo takes back the whole stroke");
        assert_eq!(g.cells[1][2], 2);
        click(&mut g, &mut ui, Id::new("undo/hit"));
        assert!(empty(&g));
        // Nothing left to undo, and asking again changes nothing.
        click(&mut g, &mut ui, Id::new("undo/hit"));
        assert!(empty(&g));
    }

    #[test]
    fn a_new_puzzle_cannot_undo_into_the_old_one() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_with(&mut g, &mut ui, Id::new("cells").indexed(0), Button::Left);
        click(&mut g, &mut ui, Id::new("fresh/hit"));
        click(&mut g, &mut ui, Id::new("undo/hit"));
        assert!(empty(&g));
    }

    #[test]
    fn mark_mode_swaps_the_buttons() {
        let mut g = game(5);
        let mut ui = Ui::new();
        let id = Id::new("cells").indexed(0);
        click(&mut g, &mut ui, Id::new("mode/hit"));
        assert!(g.marking);
        click_with(&mut g, &mut ui, id, Button::Left);
        assert_eq!(g.cells[0][0], 2);
        click_with(&mut g, &mut ui, id, Button::Right);
        assert_eq!(g.cells[0][0], 1);
        click(&mut g, &mut ui, Id::new("mode/hit"));
        assert!(!g.marking);
        click_with(&mut g, &mut ui, id, Button::Left);
        assert_eq!(g.cells[0][0], 0);
    }

    #[test]
    fn filling_the_solution_solves_it() {
        for n in [5, 10] {
            let mut g = game(n);
            let mut ui = Ui::new();
            let answer = g.puzzle.solution.clone();
            for (r, row) in answer.iter().enumerate() {
                for (c, &filled) in row.iter().enumerate() {
                    if filled {
                        assert!(!solved(&g));
                        click_cell(&mut g, &mut ui, r, c);
                    }
                }
            }
            assert!(solved(&g), "{n}x{n}");
            let done = g.hosted.borrow().doc.model.get("row_done").cloned().unwrap();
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

        let before = g.puzzle.solution.clone();
        click_cell(&mut g, &mut ui, 0, 0);
        click(&mut g, &mut ui, Id::new("fresh/hit"));
        assert!(empty(&g));
        assert_ne!(g.puzzle.solution, before);
    }

    #[test]
    fn the_size_buttons_start_a_new_puzzle_at_that_size() {
        let mut g = game(10);
        let mut ui = Ui::new();
        click_cell(&mut g, &mut ui, 0, 0);
        click(&mut g, &mut ui, Id::new("options/hit"));
        click(&mut g, &mut ui, choice("size", 5));
        assert_eq!(g.size(), 5);
        assert!(empty(&g));
        click(&mut g, &mut ui, Id::new("done/hit"));

        // The last cell of a 5x5 board is drawn, and one past it is not.
        assert!(drawn(&g, Id::new("cells").indexed(24)));
        assert!(!drawn(&g, Id::new("cells").indexed(25)));

        click(&mut g, &mut ui, Id::new("options/hit"));
        click(&mut g, &mut ui, choice("size", 10));
        assert_eq!(g.size(), 10);
    }

    #[test]
    fn the_level_buttons_start_a_new_puzzle_at_that_level() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click(&mut g, &mut ui, Id::new("options/hit"));
        for (i, tier) in Tier::ALL.into_iter().enumerate().rev() {
            click(&mut g, &mut ui, choice("level", i));
            assert_eq!(g.tier, tier);
            let graded = puzzle::grade(&g.puzzle.rows, &g.puzzle.cols, Tier::Expert).map(|(_, t)| t);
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
            assert_eq!(g.pattern, pattern);
        }
    }

    #[test]
    fn a_level_the_picture_does_not_offer_moves_to_the_nearest_and_cannot_be_chosen() {
        let mut g = game(10);
        let mut ui = Ui::new();
        click(&mut g, &mut ui, Id::new("options/hit"));
        assert_eq!(g.tier, Tier::Medium);
        let truchet = Pattern::ALL.iter().position(|&p| p == Pattern::Truchet).unwrap();
        click(&mut g, &mut ui, choice("picture", truchet));
        assert_eq!(g.pattern, Pattern::Truchet);
        // Easy and hard are as near as each other, and the easier wins.
        assert_eq!(g.tier, Tier::Easy);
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
    fn options_replace_the_board_and_keep_the_game() {
        let mut g = game(5);
        let mut ui = Ui::new();
        click_cell(&mut g, &mut ui, 0, 0);
        assert!(!drawn(&g, choice("size", 5)));

        click(&mut g, &mut ui, Id::new("options/hit"));
        assert!(drawn(&g, choice("size", 5)));
        assert!(!drawn(&g, Id::new("cells").indexed(0)));
        assert!(!drawn(&g, Id::new("fresh/hit")));

        // Leaving without a change returns to the same game.
        click(&mut g, &mut ui, Id::new("done/hit"));
        assert!(drawn(&g, Id::new("cells").indexed(0)));
        assert_eq!(g.cells[0][0], FILLED);
    }
}
