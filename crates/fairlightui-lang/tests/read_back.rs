//! What an explanation says a value came to, read back by a replay: the
//! value as it was, exactly, or nothing, never a value near it.
//!
//! A replay reads a part no literal fed, from the model or the host, back
//! from the text its derivation wrote of it (`fairlightui_lang::replay`),
//! so a value written approximately would replay to a value it never was.

use std::sync::Arc;

use fairlightui_core::color::Color;
use fairlightui_core::text::Str;
use fairlightui_lang::doc::described;
use fairlightui_lang::replay::read;
use fairlightui_lang::unit::Unit;
use fairlightui_lang::value::Value;

fn values() -> Vec<Value> {
    let colour = |c: Color| Value::Colour(c, None);
    let mut out = vec![
        Value::Int(3),
        Value::Int(-7),
        Value::Num(0.1234567, Unit::None),
        Value::Num(-2.5e-7, Unit::Px),
        Value::Num(1e12, Unit::Deg),
        Value::Num(0.333, Unit::Pct),
        Value::Bool(true),
        Value::Str(Str::from("plain")),
        Value::Str(Str::from("a \"quoted\" line\nand a tab\t and \\ and é")),
        colour(Color::hex(0x336699)),
        colour(Color::hex(0xffffff)),
        colour(Color::linear(0.1234, 0.5, 0.75, 1.0)),
        // A light and a colour dimmed, which no hex literal is: what
        // scaling makes, where the colour functions make a hex colour.
        colour(Color::hex(0x4fc3f7).scale(6.0)),
        colour(Color::hex(0x336699).scale(0.7)),
        colour(Color::oklch(0.66, 0.197, 23.0)),
    ];
    let lists: Vec<Value> = vec![
        Value::List(Arc::from(out[..4].to_vec())),
        Value::Tuple(Arc::from(vec![Value::Num(0.1234567, Unit::Px), Value::Num(10.0, Unit::Px)])),
        Value::List(Arc::from(vec![out[12].clone(), out[0].clone()])),
        Value::List(Arc::from(Vec::new())),
    ];
    out.extend(lists);
    out
}

#[test]
fn a_value_reads_back_as_it_was_or_not_at_all() {
    for v in values() {
        let text = described(&v);
        if let Some(back) = read(&text) {
            assert!(back.equals(&v), "{v:?} is written `{text}`, which reads back as {back:?}");
        }
    }
}

#[test]
fn every_value_but_a_tuple_of_one_reads_back() {
    for v in values() {
        let text = described(&v);
        assert!(read(&text).is_some_and(|b| b.equals(&v)), "{v:?} is written `{text}`, which does not read back");
    }
    let one = Value::Tuple(Arc::from(vec![Value::Num(0.5, Unit::None)]));
    assert_eq!(read(&described(&one)), None, "a tuple of one is not its element");
}
