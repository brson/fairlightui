//! The editor against a model on a `String`: every command's text and
//! selections after it, worked out a char at a time, and undo and redo
//! against the texts and selections before and after each step.

use super::*;
use fairlightui_core::ui::LocalClipboard;
use rmx::proptest::prelude::*;
use rmx::unicode_segmentation::UnicodeSegmentation;

const ALPHABET: &[&str] = &["a", "b", "_", " ", "\t", "\n", "\r\n", ".", "é", "e\u{301}", "👍", "x y"];

const TAB: usize = 4;

/// The model: the text, the selections as `(tail, head, goal)`, the
/// clipboard, and undo as the states before and after each step.
#[derive(Clone, Debug, PartialEq)]
struct State {
    text: String,
    spans: Vec<(usize, usize, Option<usize>)>,
}

struct Model {
    now: State,
    clipboard: Option<String>,
    undo: Vec<(State, State)>,
    redo: Vec<(State, State)>,
    /// The run of edits the last step was, if it may be continued.
    run: Option<Run>,
}

fn range(s: (usize, usize, Option<usize>)) -> Range<usize> {
    s.0.min(s.1)..s.0.max(s.1)
}

fn boundaries(t: &str) -> Vec<usize> {
    t.grapheme_indices(true).map(|(i, _)| i).chain([t.len()]).collect()
}

fn prev(t: &str, at: usize) -> usize {
    boundaries(t).into_iter().rev().find(|&b| b < at).unwrap_or(0)
}

fn next(t: &str, at: usize) -> usize {
    boundaries(t).into_iter().find(|&b| b > at).unwrap_or(at)
}

/// The row and the start of the row `at` is on.
fn row_of(t: &str, at: usize) -> (usize, usize) {
    let row = t[..at].matches('\n').count();
    (row, t[..at].rfind('\n').map_or(0, |i| i + 1))
}

/// Each line's bytes, without its `\n` or a `\r` before that.
fn lines(t: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for line in t.split('\n') {
        let end = start + line.len();
        let end = if end < t.len() && line.ends_with('\r') { end - 1 } else { end };
        out.push(start..end);
        start += line.len() + 1;
    }
    out
}

fn columns(chars: impl Iterator<Item = char>) -> Vec<usize> {
    let mut c = 0;
    chars
        .map(|ch| {
            c = if ch == '\t' { (c / TAB + 1) * TAB } else { c + 1 };
            c
        })
        .collect()
}

fn column(t: &str, at: usize) -> usize {
    let (_, start) = row_of(t, at);
    columns(t[start..at].chars()).last().copied().unwrap_or(0)
}

fn at_column(t: &str, row: usize, goal: usize) -> usize {
    let line = lines(t)[row].clone();
    let mut at = line.start;
    for (ch, c) in t[line.clone()].chars().zip(columns(t[line].chars())) {
        if c > goal {
            break;
        }
        at += ch.len_utf8();
    }
    boundaries(t).into_iter().rev().find(|&b| b <= at).unwrap_or(0)
}

fn kind(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

fn word_left(t: &str, at: usize) -> usize {
    let before: Vec<char> = t[..at].chars().collect();
    let mut i = before.len();
    while i > 0 && kind(before[i - 1]) == 0 {
        i -= 1;
    }
    if i > 0 {
        let k = kind(before[i - 1]);
        while i > 0 && kind(before[i - 1]) == k {
            i -= 1;
        }
    }
    let to = before[..i].iter().map(|c| c.len_utf8()).sum();
    boundaries(t).into_iter().rev().find(|&b| b <= to).unwrap_or(0)
}

fn word_right(t: &str, at: usize) -> usize {
    let after: Vec<char> = t[at..].chars().collect();
    let mut i = 0;
    while i < after.len() && kind(after[i]) == 0 {
        i += 1;
    }
    if i < after.len() {
        let k = kind(after[i]);
        while i < after.len() && kind(after[i]) == k {
            i += 1;
        }
    }
    let to = at + after[..i].iter().map(|c| c.len_utf8()).sum::<usize>();
    boundaries(t).into_iter().find(|&b| b >= to).unwrap_or(t.len())
}

/// Sorted, and merged where they overlap or carets meet.
fn merge(mut spans: Vec<(usize, usize, Option<usize>)>) -> Vec<(usize, usize, Option<usize>)> {
    spans.sort_by_key(|&s| (range(s).start, range(s).end));
    let mut out: Vec<(usize, usize, Option<usize>)> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(last) if range(s).start < range(*last).end || range(s) == range(*last) => {
                let r = range(*last).start..range(*last).end.max(range(s).end);
                *last = if last.1 >= last.0 { (r.start, r.end, None) } else { (r.end, r.start, None) };
            }
            _ => out.push(s),
        }
    }
    out
}

fn moved(t: &str, s: (usize, usize, Option<usize>), motion: Motion, extend: bool) -> (usize, usize, Option<usize>) {
    let (tail, head, goal) = s;
    if !extend && tail != head {
        match motion {
            Motion::Left => return (range(s).start, range(s).start, None),
            Motion::Right => return (range(s).end, range(s).end, None),
            _ => {}
        }
    }
    let rows = lines(t);
    let (row, start) = row_of(t, head);
    let mut new_goal = None;
    let to = match motion {
        Motion::Left => prev(t, head),
        Motion::Right => next(t, head),
        Motion::WordLeft => word_left(t, head),
        Motion::WordRight => word_right(t, head),
        Motion::Up | Motion::Down => {
            let g = goal.unwrap_or_else(|| column(t, head));
            new_goal = Some(g);
            match motion {
                Motion::Up if row == 0 => 0,
                Motion::Down if row + 1 == rows.len() => t.len(),
                Motion::Up => at_column(t, row - 1, g),
                _ => at_column(t, row + 1, g),
            }
        }
        Motion::LineStart => {
            let line = &t[rows[row].clone()];
            let first = start + line.len() - line.trim_start_matches([' ', '\t']).len();
            if head == first { start } else { first }
        }
        Motion::LineEnd => rows[row].end,
        Motion::Start => 0,
        Motion::End => t.len(),
    };
    (if extend { tail } else { to }, to, new_goal)
}

impl Model {
    /// Replace each selection with its text, leaving a caret after each,
    /// and keep it for undo as `run`.
    fn replace(&mut self, texts: Vec<String>, run: Option<Run>) {
        self.replace_spans(self.now.spans.clone(), texts, run);
    }

    /// The same for `spans` rather than the selections, which undo puts
    /// back.
    fn replace_spans(&mut self, spans: Vec<(usize, usize, Option<usize>)>, texts: Vec<String>, run: Option<Run>) {
        let before = self.now.clone();
        if spans.iter().zip(&texts).all(|(s, t)| s.0 == s.1 && t.is_empty()) {
            return;
        }
        let mut text = before.text.clone();
        for (s, t) in spans.iter().zip(&texts).rev() {
            text.replace_range(range(*s), t);
        }
        let mut shift = 0isize;
        let mut carets = Vec::new();
        for (s, t) in spans.iter().zip(&texts) {
            let at = (range(*s).start as isize + shift) as usize + t.len();
            shift += t.len() as isize - range(*s).len() as isize;
            carets.push((at, at, None));
        }
        self.now = State { text, spans: merge(carets) };
        self.redo.clear();
        match (run, self.run) {
            (Some(r), Some(last)) if r == last => self.undo.last_mut().expect("a run continued").1 = self.now.clone(),
            _ => self.undo.push((before, self.now.clone())),
        }
        self.run = run;
    }

    fn apply(&mut self, command: &Command) {
        let t = self.now.text.clone();
        match command {
            Command::Move { motion, extend } => {
                self.run = None;
                self.now.spans = merge(self.now.spans.iter().map(|&s| moved(&t, s, *motion, *extend)).collect());
            }
            Command::Insert(s) => self.replace(vec![s.clone(); self.now.spans.len()], Some(Run::Typing)),
            Command::Newline => {
                let texts = self
                    .now
                    .spans
                    .iter()
                    .map(|&s| {
                        let (_, start) = row_of(&t, range(s).start);
                        let indent: String = t[start..range(s).start].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                        format!("\n{indent}")
                    })
                    .collect();
                self.replace(texts, None);
            }
            Command::Backspace { word } | Command::Delete { word } => {
                let forward = matches!(command, Command::Delete { .. });
                let motion = match (word, forward) {
                    (false, false) => Motion::Left,
                    (true, false) => Motion::WordLeft,
                    (false, true) => Motion::Right,
                    (true, true) => Motion::WordRight,
                };
                let spans = merge(
                    self.now.spans.iter().map(|&s| if s.0 == s.1 { moved(&t, s, motion, true) } else { s }).collect(),
                );
                let texts = vec![String::new(); spans.len()];
                self.replace_spans(spans, texts, Some(Run::Deleting));
            }
            Command::SelectAll => {
                self.run = None;
                self.now.spans = vec![(0, t.len(), None)];
            }
            Command::AddCaret { below } => {
                self.run = None;
                let from = if *below { *self.now.spans.last().unwrap() } else { self.now.spans[0] };
                let motion = if *below { Motion::Down } else { Motion::Up };
                let added = moved(&t, (from.1, from.1, None), motion, false);
                self.now.spans.push(added);
                self.now.spans = merge(self.now.spans.clone());
            }
            Command::Collapse => {
                self.run = None;
                let head = self.now.spans[0].1;
                self.now.spans = vec![(head, head, None)];
            }
            Command::Undo => {
                self.run = None;
                if let Some((before, after)) = self.undo.pop() {
                    self.now = before.clone();
                    self.redo.push((before, after));
                }
            }
            Command::Redo => {
                self.run = None;
                if let Some((before, after)) = self.redo.pop() {
                    self.now = after.clone();
                    self.undo.push((before, after));
                }
            }
            Command::Copy | Command::Cut => {
                if self.now.spans.iter().all(|s| s.0 == s.1) {
                    return;
                }
                let parts: Vec<&str> = self.now.spans.iter().map(|&s| &t[range(s)]).collect();
                self.clipboard = Some(parts.join("\n"));
                if *command == Command::Cut {
                    self.replace(vec![String::new(); self.now.spans.len()], None);
                }
            }
            Command::Paste => {
                let Some(clip) = self.clipboard.clone() else { return };
                let parts: Vec<String> = clip.split('\n').map(str::to_string).collect();
                let n = self.now.spans.len();
                let texts = if parts.len() == n && n > 1 { parts } else { vec![clip; n] };
                self.replace(texts, None);
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Op {
    Command(Command),
    Click(usize, bool),
    /// An edit made elsewhere: the bytes from about `.0` to about `.1`
    /// replaced by `.2`.
    Elsewhere(usize, usize, String),
}

fn motion() -> impl Strategy<Value = Motion> {
    prop::sample::select(vec![
        Motion::Left,
        Motion::Right,
        Motion::WordLeft,
        Motion::WordRight,
        Motion::Up,
        Motion::Down,
        Motion::LineStart,
        Motion::LineEnd,
        Motion::Start,
        Motion::End,
    ])
}

fn text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(ALPHABET), 0..max).prop_map(|v| v.concat())
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (motion(), any::<bool>()).prop_map(|(motion, extend)| Op::Command(Command::Move { motion, extend })),
        6 => text(4).prop_map(|t| Op::Command(Command::Insert(t))),
        1 => Just(Op::Command(Command::Newline)),
        2 => any::<bool>().prop_map(|word| Op::Command(Command::Backspace { word })),
        2 => any::<bool>().prop_map(|word| Op::Command(Command::Delete { word })),
        1 => Just(Op::Command(Command::SelectAll)),
        2 => any::<bool>().prop_map(|below| Op::Command(Command::AddCaret { below })),
        1 => Just(Op::Command(Command::Collapse)),
        2 => Just(Op::Command(Command::Undo)),
        1 => Just(Op::Command(Command::Redo)),
        1 => Just(Op::Command(Command::Cut)),
        1 => Just(Op::Command(Command::Copy)),
        1 => Just(Op::Command(Command::Paste)),
        2 => (any::<usize>(), any::<bool>()).prop_map(|(at, extend)| Op::Click(at, extend)),
        2 => (any::<usize>(), any::<usize>(), text(3)).prop_map(|(a, b, t)| Op::Elsewhere(a, b, t)),
    ]
}

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(1024)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn an_editor_is_its_model(start in text(30), ops in prop::collection::vec(op(), 1..80)) {
        let mut editor = Editor::new(Buffer::new(&start), TAB);
        let mut clipboard = LocalClipboard::default();
        let mut model = Model {
            now: State { text: start, spans: vec![(0, 0, None)] },
            clipboard: None,
            undo: Vec::new(),
            redo: Vec::new(),
            run: None,
        };
        for op in ops {
            match op {
                Op::Command(c) => {
                    model.apply(&c);
                    editor.run(c, &mut clipboard);
                }
                Op::Click(at, extend) => {
                    let b = boundaries(&model.now.text);
                    let at = b[at % b.len()];
                    let tail = if extend { model.now.spans.last().unwrap().0 } else { at };
                    model.now.spans = vec![(tail, at, None)];
                    model.run = None;
                    editor.click(at, extend);
                }
                Op::Elsewhere(a, b, t) => {
                    let bs = boundaries(&model.now.text);
                    let (a, b) = (bs[a % bs.len()], bs[b % bs.len()]);
                    let r = a.min(b)..a.max(b);
                    if r.is_empty() && t.is_empty() {
                        continue;
                    }
                    // A caret stays before the edit, or goes after what
                    // it wrote: it is stuck to the byte after it, and text
                    // written where it was, or over it, goes before that.
                    let to = |p: usize| if p < r.start { p } else { p.max(r.end) + t.len() - r.len() };
                    let before = model.now.clone();
                    model.now.text.replace_range(r.clone(), &t);
                    let spans = model.now.spans.iter().map(|&(tail, head, goal)| (to(tail), to(head), goal)).collect();
                    model.now.spans = merge(spans);
                    model.undo.push((before, model.now.clone()));
                    model.redo.clear();
                    model.run = None;
                    let steps = editor.steps();
                    editor.edit_elsewhere(r, &t);
                    prop_assert_eq!(editor.steps(), steps + 1);
                }
            }
            if let Err(e) = editor.buffer().check() {
                panic!("{e}");
            }
            prop_assert_eq!(editor.buffer().text().to_string(), model.now.text.clone());
            let spans: Vec<_> = editor.spans().iter().map(|s| (s.tail, s.head, s.goal)).collect();
            prop_assert_eq!(spans, model.now.spans.clone());
        }
    }
}

fn editor(text: &str) -> (Editor, LocalClipboard) {
    (Editor::new(Buffer::new(text), TAB), LocalClipboard::default())
}

fn text_of(e: &Editor) -> String {
    e.buffer().text().to_string()
}

#[test]
fn a_run_of_typing_is_undone_as_one() {
    let (mut e, mut c) = editor("");
    for ch in ["a", "b", "c"] {
        e.run(Command::Insert(ch.into()), &mut c);
    }
    e.run(Command::Backspace { word: false }, &mut c);
    e.run(Command::Backspace { word: false }, &mut c);
    e.run(Command::Insert("x".into()), &mut c);
    assert_eq!(text_of(&e), "ax");
    e.run(Command::Undo, &mut c);
    assert_eq!(text_of(&e), "a");
    e.run(Command::Undo, &mut c);
    assert_eq!(text_of(&e), "abc");
    assert_eq!(e.spans(), vec![Span::caret(3)]);
    e.run(Command::Undo, &mut c);
    assert_eq!(text_of(&e), "");
    e.run(Command::Redo, &mut c);
    assert_eq!((text_of(&e), e.spans()), ("abc".to_string(), vec![Span::caret(3)]));
}

#[test]
fn every_caret_types() {
    let (mut e, mut c) = editor("one\ntwo\nthree");
    e.run(Command::AddCaret { below: true }, &mut c);
    e.run(Command::AddCaret { below: true }, &mut c);
    e.run(Command::Move { motion: Motion::LineEnd, extend: false }, &mut c);
    e.run(Command::Insert(";".into()), &mut c);
    assert_eq!(text_of(&e), "one;\ntwo;\nthree;");
    // Copied from three selections, pasted back one line to each.
    e.run(Command::Move { motion: Motion::LineStart, extend: true }, &mut c);
    e.run(Command::Copy, &mut c);
    e.run(Command::Move { motion: Motion::LineEnd, extend: false }, &mut c);
    e.run(Command::Paste, &mut c);
    assert_eq!(text_of(&e), "one;one;\ntwo;two;\nthree;three;");
}

#[test]
fn a_new_line_keeps_the_indent_and_the_caret_keeps_its_column() {
    let (mut e, mut c) = editor("\tif x {");
    e.run(Command::Move { motion: Motion::End, extend: false }, &mut c);
    e.run(Command::Newline, &mut c);
    assert_eq!(text_of(&e), "\tif x {\n\t");
    // Up from column 4 is column 4, after the tab, then back down.
    e.run(Command::Move { motion: Motion::Up, extend: false }, &mut c);
    assert_eq!(e.spans()[0].head, 1);
    e.run(Command::Move { motion: Motion::Down, extend: false }, &mut c);
    assert_eq!(e.spans()[0].head, 9);
}
