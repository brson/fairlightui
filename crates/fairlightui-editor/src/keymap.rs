//! Which command a key is.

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
