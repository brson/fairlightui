/-!
# What a run of text adds up to

The code editor's rope (`crates/fairlightui-buffer`) keeps, at each node of
its sum tree, a `TextSummary` of the text below it, and finds a place by
bytes, chars, UTF-16 code units or lines by adding the summaries of the
chunks before it. The rope splits text into chunks wherever it likes, so
the sums are the text's only if the summary of two runs of text side by
side is the sum of their summaries. `Proofs/Text.lean` proves that, and
that the sum is a monoid on the summaries text has.

Text is a list of chars. `TextSummary.of` is the Rust loop as it is
written: a fold over the chars, with the same cases in the same order, and
the line so far, in chars, carried beside the summary.

| Lean | Rust |
|------|------|
| `Point` | `summary::Point` |
| `Point.plus` | `Point::plus` |
| `Char.utf16Len` | `char::len_utf16` |
| `TextSummary` | `summary::TextSummary` |
| `TextSummary.zero` | `TextSummary::default` |
| `TextSummary.of` | `TextSummary::of` |
| `TextSummary.add` | `<TextSummary as Summary>::add` |

`splitLines` and the other plain functions here are not transcriptions: they
say what each field is meant to count, and `Proofs/Text.lean` proves that
`of` counts it.
-/

namespace Fairlight

/-- A place in text as a line and a byte within it. -/
structure Point where
  row : Nat
  column : Nat
  deriving DecidableEq, Repr, Inhabited

def Point.zero : Point := ⟨0, 0⟩

/-- Where `other` ends, if it starts here. -/
def Point.plus (self other : Point) : Point :=
  if other.row = 0 then ⟨self.row, self.column + other.column⟩
  else ⟨self.row + other.row, other.column⟩

/-- The UTF-16 code units of a char: two for one past the basic plane. -/
def _root_.Char.utf16Len (c : Char) : Nat := if c.val.toNat < 0x10000 then 1 else 2

/-- What a run of text adds up to. -/
structure TextSummary where
  bytes : Nat
  chars : Nat
  utf16 : Nat
  lines : Point
  firstLineChars : Nat
  lastLineChars : Nat
  longestLineChars : Nat
  deriving DecidableEq, Repr, Inhabited

namespace TextSummary

def zero : TextSummary := ⟨0, 0, 0, Point.zero, 0, 0, 0⟩

/-- The text's length in UTF-8, which is what `str::len` reads. -/
def byteLen (text : List Char) : Nat := (text.map Char.utf8Size).sum

/-- One turn of the loop in `of`, over the summary so far and the chars of
the line so far. -/
def step (st : TextSummary × Nat) (c : Char) : TextSummary × Nat :=
  let (s, line) := st
  let s := { s with chars := s.chars + 1, utf16 := s.utf16 + c.utf16Len }
  if c = '\n' then
    let s := if s.lines.row = 0 then { s with firstLineChars := line } else s
    let s := { s with longestLineChars := max s.longestLineChars line }
    let s := { s with lines := { s.lines with row := s.lines.row + 1 } }
    let s := { s with lines := { s.lines with column := 0 } }
    (s, 0)
  else
    let s := { s with lines := { s.lines with column := s.lines.column + c.utf8Size } }
    (s, line + 1)

/-- What follows the loop in `of`. -/
def finish (text : List Char) (st : TextSummary × Nat) : TextSummary :=
  let (s, line) := st
  let s := { s with bytes := byteLen text }
  let s := if s.lines.row = 0 then { s with firstLineChars := line } else s
  let s := { s with lastLineChars := line }
  { s with longestLineChars := max s.longestLineChars line }

def of (text : List Char) : TextSummary :=
  finish text (text.foldl step (zero, 0))

def add (self other : TextSummary) : TextSummary :=
  let joined := self.lastLineChars + other.firstLineChars
  let s := { self with
    longestLineChars := max (max self.longestLineChars other.longestLineChars) joined }
  let s := if self.lines.row = 0 then { s with firstLineChars := joined } else s
  let s := { s with
    lastLineChars := if other.lines.row = 0 then joined else other.lastLineChars }
  let s := { s with bytes := s.bytes + other.bytes }
  let s := { s with chars := s.chars + other.chars }
  let s := { s with utf16 := s.utf16 + other.utf16 }
  { s with lines := s.lines.plus other.lines }

/-- What every summary of text is: one whose first and last lines are one
line when it has no `\n`, and no longer than its longest. `add` is a monoid
on these, and not on every summary. -/
def Wf (s : TextSummary) : Prop :=
  (s.lines.row = 0 → s.firstLineChars = s.lastLineChars) ∧
  s.firstLineChars ≤ s.longestLineChars ∧ s.lastLineChars ≤ s.longestLineChars

end TextSummary

/-- The lines of `text`: what lies between two `\n`s, or between either end
and the nearest. There is always one more than there are `\n`s. -/
def splitLines : List Char → List (List Char)
  | [] => [[]]
  | c :: cs =>
    let ls := splitLines cs
    if c = '\n' then [] :: ls else (c :: ls.headD []) :: ls.tail

/-- The chars before the first `\n`, or all of them if there is none. -/
def firstLine (text : List Char) : List Char := text.takeWhile (· ≠ '\n')

/-- The chars after the last `\n`, or all of them if there is none. -/
def lastLine (text : List Char) : List Char := (text.reverse.takeWhile (· ≠ '\n')).reverse

/-- The longest of some lists' lengths, or zero if there are none. -/
def maxLength (ls : List (List Char)) : Nat := (ls.map List.length).foldr max 0

end Fairlight
