import Fairlight.Text

/-!
# The summary of text is a monoid homomorphism

`of_append`: the summary of two runs of text side by side is the sum of
their summaries, wherever the text is split. That is what lets the rope
chunk text anywhere and still find a place by adding summaries.

`add` is associative (`add_assoc`) and has `zero` for an identity on each
side (`zero_add`, `add_zero`) on the summaries text has (`Wf`, which
`wf_of` says every `of` is and `wf_add` says sums keep). It is not on every
summary: `add_assoc_not_all` and `add_zero_not_all` are summaries no text
has where it fails.

The rest say what `of` counts, against plain definitions of it:
`of_chars`, `of_bytes`, `of_utf16`, `of_row`, `of_column`, `of_first`,
`of_last` and `of_longest`.
-/

namespace Fairlight

/-! ## Points -/

theorem Point.plus_assoc (a b c : Point) : (a.plus b).plus c = a.plus (b.plus c) := by
  unfold Point.plus
  by_cases hb : b.row = 0 <;> by_cases hc : c.row = 0 <;> simp [hb, hc] <;> omega

theorem Point.zero_plus (a : Point) : Point.zero.plus a = a := by
  unfold Point.plus Point.zero
  by_cases h : a.row = 0 <;> simp [h] <;> cases a <;> simp_all

theorem Point.plus_zero (a : Point) : a.plus Point.zero = a := by
  simp [Point.plus, Point.zero]

namespace TextSummary

/-! ## The loop, a char at a time -/

theorem byteLen_append (a b : List Char) : byteLen (a ++ b) = byteLen a + byteLen b := by
  simp [byteLen]

/-- The summary of one char. -/
theorem of_single (c : Char) : of [c] =
    if c = '\n' then ⟨1, 1, 1, ⟨1, 0⟩, 0, 0, 0⟩
    else ⟨c.utf8Size, 1, c.utf16Len, ⟨0, c.utf8Size⟩, 1, 1, 1⟩ := by
  by_cases h : c = '\n'
  · subst h; rfl
  · simp [of, step, finish, zero, Point.zero, byteLen, h]

/-- Finishing the loop one char further is adding that char's summary to
finishing it where it was, from any state of the loop. -/
theorem finish_step (text : List Char) (s : TextSummary) (line : Nat) (c : Char) :
    finish (text ++ [c]) (step (s, line) c) = add (finish text (s, line)) (of [c]) := by
  by_cases hc : c = '\n'
  · subst hc
    by_cases hr : s.lines.row = 0 <;>
      simp [finish, step, add, hr, Point.plus, byteLen, of, zero, Point.zero]
  · by_cases hr : s.lines.row = 0 <;>
      simp [finish, step, add, hc, hr, Point.plus, byteLen, of, zero, Point.zero] <;> omega

theorem of_snoc (text : List Char) (c : Char) : of (text ++ [c]) = add (of text) (of [c]) := by
  unfold of
  rw [List.foldl_append, List.foldl_cons, List.foldl_nil]
  exact finish_step text _ _ c

/-! ## Summaries of text -/

theorem wf_zero : Wf zero := by simp [Wf, zero, Point.zero]

theorem wf_single (c : Char) : Wf (of [c]) := by
  rw [of_single]; split <;> simp [Wf]

theorem wf_add {a b : TextSummary} (ha : Wf a) (hb : Wf b) : Wf (add a b) := by
  obtain ⟨ha1, ha2, ha3⟩ := ha
  obtain ⟨hb1, hb2, hb3⟩ := hb
  unfold Wf add Point.plus
  by_cases hra : a.lines.row = 0 <;> by_cases hrb : b.lines.row = 0 <;>
    simp_all <;> omega

theorem of_nil : of [] = zero := rfl

theorem wf_of_append (a b : List Char) (ha : Wf (of a)) : Wf (of (a ++ b)) := by
  induction b generalizing a with
  | nil => simpa using ha
  | cons c cs ih =>
    rw [← List.singleton_append, ← List.append_assoc]
    exact ih _ (by rw [of_snoc]; exact wf_add ha (wf_single c))

theorem wf_of (text : List Char) : Wf (of text) := wf_of_append [] text wf_zero

/-! ## The monoid -/

theorem add_assoc {a b c : TextSummary} (ha : Wf a) (hb : Wf b) (hc : Wf c) :
    add (add a b) c = add a (add b c) := by
  obtain ⟨ha1, ha2, ha3⟩ := ha
  obtain ⟨hb1, hb2, hb3⟩ := hb
  obtain ⟨hc1, hc2, hc3⟩ := hc
  unfold add Point.plus
  by_cases hra : a.lines.row = 0 <;> by_cases hrb : b.lines.row = 0 <;>
    by_cases hrc : c.lines.row = 0 <;> simp_all <;> omega

theorem zero_add {s : TextSummary} (hs : Wf s) : add zero s = s := by
  obtain ⟨h1, h2, h3⟩ := hs
  cases s with | mk bs ch u l f la lo =>
  cases l with | mk r col =>
  unfold add Point.plus
  by_cases hr : r = 0 <;> simp_all [zero, Point.zero]

theorem add_zero {s : TextSummary} (hs : Wf s) : add s zero = s := by
  obtain ⟨h1, h2, h3⟩ := hs
  cases s with | mk bs ch u l f la lo =>
  cases l with | mk r col =>
  unfold add Point.plus
  by_cases hr : r = 0 <;> simp_all [zero, Point.zero]

/-- A summary no text has, which `zero` is not a right identity of: its
last line is longer than its longest. -/
theorem add_zero_not_all :
    add ⟨0, 1, 1, ⟨0, 1⟩, 1, 1, 0⟩ zero ≠ ⟨0, 1, 1, ⟨0, 1⟩, 1, 1, 0⟩ := by decide

/-- Summaries no text has, which `add` is not associative on: with no `\n`,
the middle one's first and last lines differ. -/
theorem add_assoc_not_all :
    let a : TextSummary := ⟨0, 0, 0, ⟨0, 0⟩, 0, 0, 0⟩
    let b : TextSummary := ⟨0, 0, 0, ⟨0, 0⟩, 0, 1, 1⟩
    let c : TextSummary := ⟨0, 0, 0, ⟨0, 0⟩, 0, 0, 0⟩
    add (add a b) c ≠ add a (add b c) := by decide

/-! ## The homomorphism -/

/-- The summary of two runs of text side by side is the sum of theirs. -/
theorem of_append (a b : List Char) : of (a ++ b) = add (of a) (of b) := by
  induction b generalizing a with
  | nil => rw [List.append_nil, of_nil, add_zero (wf_of a)]
  | cons c cs ih =>
    rw [← List.singleton_append, ← List.append_assoc, ih, of_snoc,
      add_assoc (wf_of a) (wf_single c) (wf_of cs), ← ih [c]]

theorem of_cons (c : Char) (text : List Char) : of (c :: text) = add (of [c]) (of text) := by
  rw [← of_append]; rfl

/-! ## What `of` counts -/

/-- Induction from the end of a list. -/
theorem snoc_induction {P : List Char → Prop} (nil : P [])
    (snoc : ∀ xs c, P xs → P (xs ++ [c])) (l : List Char) : P l := by
  rw [← List.reverse_reverse l]
  induction l.reverse with
  | nil => exact nil
  | cons c cs ih => rw [List.reverse_cons]; exact snoc _ c ih

theorem of_bytes (text : List Char) : (of text).bytes = byteLen text := by
  simp only [of, finish]; split <;> simp

theorem of_chars (text : List Char) : (of text).chars = text.length := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [of_cons, of_single]; split <;> simp [add, ih] <;> omega

theorem of_utf16 (text : List Char) : (of text).utf16 = (text.map Char.utf16Len).sum := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [of_cons, of_single]
    split
    · subst_vars; simp [add, ih, Char.utf16Len]
    · simp [add, ih]

theorem of_row (text : List Char) : (of text).lines.row = text.count '\n' := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [of_cons, of_single, List.count_cons]
    by_cases h : c = '\n'
    · subst h; rw [← ih]; simp only [add, Point.plus]; split <;> simp <;> omega
    · simp only [h, ite_false, add, Point.plus]
      split <;> simp_all

theorem of_first (text : List Char) : (of text).firstLineChars = (firstLine text).length := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [of_cons, of_single]
    by_cases h : c = '\n'
    · subst h; simp [add, firstLine]
    · have hw := wf_of cs
      simp only [Wf] at hw
      by_cases hr : (of cs).lines.row = 0 <;>
        simp [h, hr, add, firstLine] at ih ⊢ <;> omega

theorem of_last (text : List Char) : (of text).lastLineChars = (lastLine text).length := by
  induction text using snoc_induction with
  | nil => rfl
  | snoc xs c ih =>
    rw [of_snoc, of_single]
    by_cases h : c = '\n'
    · subst h; simp [add, lastLine]
    · simp [h, add, lastLine, ih]

theorem of_column (text : List Char) : (of text).lines.column = byteLen (lastLine text) := by
  induction text using snoc_induction with
  | nil => rfl
  | snoc xs c ih =>
    rw [of_snoc, of_single]
    by_cases h : c = '\n'
    · subst h; simp [add, lastLine, Point.plus, byteLen]
    · simp only [lastLine, byteLen] at ih
      by_cases hr : (of xs).lines.row = 0 <;> simp [h, hr, add, lastLine, Point.plus, ih, byteLen] <;> omega

theorem splitLines_ne_nil (text : List Char) : splitLines text ≠ [] := by
  cases text with
  | nil => simp [splitLines]
  | cons c cs => simp only [splitLines]; split <;> simp

theorem splitLines_length (text : List Char) :
    (splitLines text).length = text.count '\n' + 1 := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [List.count_cons]
    by_cases h : c = '\n'
    · subst h; simp [splitLines, ih]
    · have := splitLines_ne_nil cs
      cases hs : splitLines cs with
      | nil => contradiction
      | cons x xs => simp_all [splitLines]

theorem splitLines_head (text : List Char) : (splitLines text).headD [] = firstLine text := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    by_cases h : c = '\n'
    · subst h; simp [splitLines, firstLine]
    · simp_all [splitLines, firstLine]

theorem of_longest (text : List Char) :
    (of text).longestLineChars = maxLength (splitLines text) := by
  induction text with
  | nil => rfl
  | cons c cs ih =>
    rw [of_cons, of_single]
    have hw := wf_of cs
    have hf := of_first cs
    rw [← splitLines_head] at hf
    simp only [Wf] at hw
    have := splitLines_ne_nil cs
    cases hs : splitLines cs with
    | nil => contradiction
    | cons x xs =>
      rw [hs] at ih hf
      by_cases h : c = '\n'
      · subst h
        simp [add, splitLines, hs, maxLength] at ih ⊢
        omega
      · simp [h, add, splitLines, hs, maxLength] at ih hf ⊢
        omega

end TextSummary

end Fairlight
