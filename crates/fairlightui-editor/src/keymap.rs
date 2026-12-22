//! Which command a key is, and what a key does to a search.

use fairlightui_core::interact::{KeyName, KeyPress};

use crate::editor::{Command, Motion};

/// The command `press` is bound to, if any.
///
/// Ctrl stands for Command on macOS, and a word at a time is Ctrl or Alt,
/// as in the toolkit's text fields. What a key types comes apart from it,
/// as [`Command::Insert`].
pub fn command(press: KeyPress) -> Option<Command> {
    let m = press.mods;
    let (word, extend) = (m.ctrl || m.alt, m.shift);
    let go = |motion| Some(Command::Move { motion, extend });
    match press.key {
        KeyName::Left if word => go(Motion::WordLeft),
        KeyName::Right if word => go(Motion::WordRight),
        KeyName::Left => go(Motion::Left),
        KeyName::Right => go(Motion::Right),
        KeyName::Up if m.ctrl && m.alt => Some(Command::AddCaret { below: false }),
        KeyName::Down if m.ctrl && m.alt => Some(Command::AddCaret { below: true }),
        KeyName::Up => go(Motion::Up),
        KeyName::Down => go(Motion::Down),
        KeyName::Home if m.ctrl => go(Motion::Start),
        KeyName::End if m.ctrl => go(Motion::End),
        KeyName::Home => go(Motion::LineStart),
        KeyName::End => go(Motion::LineEnd),
        KeyName::Backspace => Some(Command::Backspace { word }),
        KeyName::Delete => Some(Command::Delete { word }),
        KeyName::Enter => Some(Command::Newline),
        KeyName::Tab => Some(Command::Insert("    ".into())),
        KeyName::Escape => Some(Command::Collapse),
        KeyName::Char(c) if m.ctrl => match c {
            'a' => Some(Command::SelectAll),
            'z' if m.shift => Some(Command::Redo),
            'z' => Some(Command::Undo),
            'y' => Some(Command::Redo),
            'x' => Some(Command::Cut),
            'c' => Some(Command::Copy),
            'v' => Some(Command::Paste),
            _ => None,
        },
        KeyName::Char(_) => None,
    }
}

/// What a key does to a search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Find {
    /// Open the find bar, or look for what is selected in it.
    Open,
    /// Select the next match, or the one before, going round.
    Next,
    Previous,
    /// A caret on every match, as a selection of it.
    All,
    /// Close the find bar, leaving the match selected.
    Close,
    /// Take the query's last char back, or all of it.
    Erase { all: bool },
    /// Paste the clipboard's first line into the query.
    Paste,
}

/// What `press` does to a search, while the find bar is `open` or not.
///
/// While it is open, Enter goes to the next match, and the keys that edit
/// the query edit it; while it is closed, only Ctrl+F, which opens it, and
/// Ctrl+G, which goes on looking for what it last looked for.
pub fn find(press: KeyPress, open: bool) -> Option<Find> {
    let m = press.mods;
    match press.key {
        KeyName::Char('f') if m.ctrl => Some(Find::Open),
        KeyName::Char('g') if m.ctrl && m.shift => Some(Find::Previous),
        KeyName::Char('g') if m.ctrl => Some(Find::Next),
        _ if !open => None,
        KeyName::Enter if m.alt => Some(Find::All),
        KeyName::Enter if m.shift => Some(Find::Previous),
        KeyName::Enter => Some(Find::Next),
        KeyName::Escape => Some(Find::Close),
        KeyName::Backspace => Some(Find::Erase { all: m.ctrl || m.alt }),
        KeyName::Char('v') if m.ctrl => Some(Find::Paste),
        _ => None,
    }
}
