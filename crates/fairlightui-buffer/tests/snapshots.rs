//! Snapshots read and dropped on other threads while the original is
//! edited.
//!
//! This is how a colouring or search thread will use the rope, and the race
//! crop 0.4.3 has: a node's last other owner dropping it on one thread while
//! an edit on another decides whether it may write to it in place. The
//! tree relies on `Arc::make_mut` for that decision, which is sound; this
//! is what says so of the tree as built, under ThreadSanitizer and Miri
//! (`just test-buffer`), and plainly in `just test`.

use std::sync::mpsc;
use std::thread;

use fairlightui_buffer::Rope;

fn sizes() -> (usize, usize) {
    // Rounds, and lines of text: Miri runs a thousand times slower.
    if cfg!(miri) { (6, 20) } else { (300, 2000) }
}

#[test]
fn snapshots_read_on_other_threads_see_their_own_text() {
    let (rounds, lines) = sizes();
    let text: String = (0..lines).map(|i| format!("line {i}\n")).collect();
    let mut rope = Rope::from(text.as_str());
    let mut expected = text;

    let (send, receive) = mpsc::channel::<(Rope, String)>();
    let reader = thread::spawn(move || {
        for (snapshot, text) in receive {
            assert_eq!(snapshot, text.as_str());
            assert_eq!(snapshot.line_count(), text.matches('\n').count() + 1);
            let mid = text.len() / 2;
            let mid = (0..=mid).rev().find(|&i| text.is_char_boundary(i)).expect("0 is a boundary");
            assert_eq!(snapshot.offset_to_point(mid).row, text[..mid].matches('\n').count());
            // Dropped here, while the writer is editing the original.
        }
    });

    for round in 0..rounds {
        send.send((rope.clone(), expected.clone())).expect("the reader is alive");
        let at = (round * 7919) % (expected.len() + 1);
        let at = (0..=at).rev().find(|&i| expected.is_char_boundary(i)).expect("0 is a boundary");
        let insert = format!("edit {round} é\n");
        rope.insert(at, &insert);
        expected.insert_str(at, &insert);
        let end = (at + 13).min(expected.len());
        let end = (0..=end).rev().find(|&i| expected.is_char_boundary(i)).expect("0 is a boundary");
        rope.delete(at..end);
        expected.replace_range(at..end, "");
    }
    drop(send);
    reader.join().expect("the reader saw what it was sent");
    assert_eq!(rope, expected.as_str());
}

#[test]
fn snapshots_dropped_on_many_threads_at_once() {
    // Several clones of one rope, dropped together on their own threads,
    // while the original is edited in place where they shared it.
    let (rounds, lines) = sizes();
    let text: String = (0..lines).map(|i| format!("{i} ")).collect();
    let mut rope = Rope::from(text.as_str());
    for round in 0..rounds / 10 + 1 {
        let clones: Vec<Rope> = (0..4).map(|_| rope.clone()).collect();
        thread::scope(|s| {
            for c in clones {
                s.spawn(move || drop(c));
            }
            rope.insert(round % (rope.len() + 1), "x");
        });
    }
    assert_eq!(rope.len(), text.len() + rounds / 10 + 1);
}
