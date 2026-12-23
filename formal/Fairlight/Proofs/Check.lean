import Fairlight.Proofs.Every
import Fairlight.Check

/-!
# An expression where a want is

T1 and T2 of `checkAt`, the check pass's verdict on an expression written
where a property's want is, of which `prop_sound` and `prop_no_false_alarm`
are the case of an expression held to the want by its type alone.

- `check_sound`, T1: where the check pass says nothing of a plain
  expression where `w` is wanted, and is sure of each type it holds to a
  want (`Expr.sureAt`), every run is read, or is refused for a magnitude.
- `check_no_false_alarm`, T2: where it says something, and each type it
  holds to a want has no union (`Expr.simpleAt`), some run is refused or
  makes a value the reader refuses.

A form's arguments, a gradient's, a finish's fields and a list's elements
are each held to the want of their place, and read by it: `partReads` of a
place's want is `reads` of it (`partReads_eq`). What is said of how many
arguments a form has is what its reader refuses (`formOk`).
-/

namespace Fairlight

/-! ## Unfolding -/

/-- The expressions `check` has a rule of its own for, by how they are
written; the rest it types. -/
def Expr.formed : Expr → Bool
  | .cond _ _ _ | .var _ | .tag _ _ | .record _ | .list _ | .tuple _ => true
  | _ => false

theorem checkAt_other (env : List (String × Ty)) (w : Want) (e : Expr) (h : e.formed = false) :
    checkAt env w e = typeSays env w e := by
  cases e <;> simp [Expr.formed] at h <;> (rw [checkAt] <;> simp)

theorem any_attach_val {α} (l : List α) (p : α → Bool) : (l.attach.any fun x => p x.1) = l.any p := by
  simp

/-- `checkAt` of a form where a profile or a motion is wanted. -/
def formSays (env : List (String × Ty)) (g : String) (ws : List Want) (args : List Expr) : Bool :=
  args.isEmpty || ws.length < args.length || (g == "edge" && (args.length == 2 || args.length == 3)) ||
    (args.zip ws).any fun p => typeSays env p.2 p.1

theorem checkAt_form (env : List (String × Ty)) (w : Want) (hw : w = .profile ∨ w = .motion ∨ w = .travel) (g : String)
    (args : List Expr) :
    checkAt env w (.tag g args) = match tagWants w g with
      | none => true
      | some ws => formSays env g ws args := by
  rw [checkAt.eq_def]
  simp only
  have : (w == .profile || w == .motion || w == .travel) = true := by rcases hw with rfl | rfl | rfl <;> rfl
  simp only [this, ite_true]
  rfl

theorem checkAt_gradient (env : List (String × Ty)) (args : List Expr) :
    checkAt env .albedo (.tag "linear" args) = match args with
      | [a, f, t] => checkAt env .angle a || checkAt env .colour f || checkAt env .colour t
      | _ => true := by
  rw [checkAt.eq_def]
  simp only [show (Want.albedo == .profile || Want.albedo == .motion) = false from rfl,
    show (Want.albedo == .albedo && "linear" == "linear") = true from rfl, ite_true]
  rcases args with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | _⟩⟩⟩ <;> rfl

theorem checkAt_tag_other (env : List (String × Ty)) (w : Want) (g : String) (args : List Expr)
    (hw : ¬(w = .profile ∨ w = .motion ∨ w = .travel)) (hg : ¬(w = .albedo ∧ g = "linear")) :
    checkAt env w (.tag g args) = typeSays env w (.tag g args) := by
  rw [checkAt.eq_def]
  simp only [not_or, not_and] at hw hg
  have h1 : (w == .profile || w == .motion || w == .travel) = false := by simp [hw.1, hw.2.1, hw.2.2]
  have h2 : (w == .albedo && g == "linear") = false := by
    by_cases h : w = .albedo
    · simp [h, hg h]
    · simp [h]
  simp [h1, h2]

theorem checkAt_finish (env : List (String × Ty)) (fs : List (String × Expr)) :
    checkAt env .finish (.record fs) = ((synth env (.record fs)).1.unknownMaterial ||
      fs.any fun p => match finishWant p.1 with
        | some fw => checkAt env fw p.2
        | none => true) := by
  rw [checkAt.eq_def]
  simp only [show (Want.finish == Want.finish) = true from rfl, ite_true]
  congr 1
  exact any_attach_val fs (fun p => match finishWant p.1 with
    | some fw => checkAt env fw p.2
    | none => true)

theorem checkAt_record_other (env : List (String × Ty)) (w : Want) (fs : List (String × Expr)) (hw : w ≠ .finish) :
    checkAt env w (.record fs) = typeSays env w (.record fs) := by
  rw [checkAt.eq_def]
  simp [hw]

theorem checkAt_list (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    checkAt env w (.list xs) = if w == .list && xs.isEmpty then false
      else if w == .carve && maxCarves < xs.length then true else typeSays env w (.list xs) := by
  rw [checkAt.eq_def]

theorem checkAt_tuple (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    checkAt env w (.tuple xs) = if w.isListed then (xs.any fun x => checkAt env w.each x) || !w.counts.contains xs.length
      else if w == .outline then
        match xs with
        | [width, finish] => checkAt env .length width || checkAt env .finish finish
        | _ => true
      else typeSays env w (.tuple xs) := by
  rw [checkAt.eq_def]
  simp only
  by_cases hl : w.isListed = true
  · simp only [hl, ite_true]
    congr 1
    exact any_attach_val xs (fun x => checkAt env w.each x)
  · simp only [hl, Bool.false_eq_true, ite_false]
    by_cases ho : (w == .outline) = true
    · simp only [ho, ite_true]
      rcases xs with _ | ⟨a, _ | ⟨b, _ | _⟩⟩ <;> rfl
    · simp only [ho, Bool.false_eq_true, ite_false]

theorem checkAt_cond (env : List (String × Ty)) (w : Want) (c a b : Expr) :
    checkAt env w (.cond c a b) = (condSays env c || checkAt env w a || checkAt env w b) := by
  rw [checkAt.eq_def]

theorem checkAt_var (env : List (String × Ty)) (w : Want) (n : String) :
    checkAt env w (.var n) = match w, env.lookup n with
      | .oneOf names, none => !names.contains n
      | .motion, none => n != "none"
      | .profile, none => !(n == "flat" || n == "dome")
      | _, _ => typeSays env w (.var n) := by
  rw [checkAt.eq_def]
  rfl

/-! ## Where the check pass is sure -/

/-- Whether the check pass is sure of each type it holds to a want, where
`check` holds `e` to `w` (`Ty.sure`); and that a word where a setting, a
motion or a profile is wanted is a bare word, not a name the evaluator
binds. -/
def Expr.sureAt (env : List (String × Ty)) (w : Want) : Expr → Bool
  | .cond _ a b => a.sureAt env w && b.sureAt env w
  | .var n =>
    match w, env.lookup n with
    | .oneOf _, none | .motion, none | .profile, none => (boundTy n matches .ident _)
    | _, _ => (synth env (.var n)).1.sure w
  | .tag g args =>
    if w == .profile || w == .motion || w == .travel then
      match tagWants w g with
      | none => true
      | some ws => (args.zip ws).all fun p => (synth env p.1).1.sure p.2
    else if w == .albedo && g == "linear" then
      match _h : args with
      | [a, f, t] => a.sureAt env .angle && f.sureAt env .colour && t.sureAt env .colour
      | _ => true
    else (synth env (.tag g args)).1.sure w
  | .record fs =>
    if w == .finish then
      fs.attach.all fun ⟨p, _⟩ => match finishWant p.1 with
        | some fw => p.2.sureAt env fw
        | none => true
    else (synth env (.record fs)).1.sure w
  | .tuple xs =>
    if w.isListed then xs.attach.all fun ⟨x, _⟩ => x.sureAt env w.each
    else if w == .outline then
      match _hxs : xs with
      | [width, finish] => width.sureAt env .length && finish.sureAt env .finish
      | _ => true
    else (synth env (.tuple xs)).1.sure w
  | .list xs =>
    if w == .list && xs.isEmpty then true
    -- A list of carves written is of as many as it is written with, which
    -- `checkAt` holds to a box's most; its elements are of its element type.
    else if w == .carve then match (synth env (.list xs)).1 with
      | .list e => e.sure .carve
      | _ => false
    else (synth env (.list xs)).1.sure w
  | e => (synth env e).1.sure w
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ xs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | (subst _h; simp; omega)
    | (subst _hxs; simp; omega)

theorem sureAt_other (env : List (String × Ty)) (w : Want) (e : Expr) (h : e.formed = false) :
    e.sureAt env w = (synth env e).1.sure w := by
  cases e <;> simp [Expr.formed] at h <;> (rw [Expr.sureAt] <;> simp)

theorem sureAt_cond (env : List (String × Ty)) (w : Want) (c a b : Expr) :
    (Expr.cond c a b).sureAt env w = (a.sureAt env w && b.sureAt env w) := by
  rw [Expr.sureAt.eq_def]

theorem sureAt_var (env : List (String × Ty)) (w : Want) (n : String) :
    (Expr.var n).sureAt env w = match w, env.lookup n with
      | .oneOf _, none | .motion, none | .profile, none => (boundTy n matches .ident _)
      | _, _ => (synth env (.var n)).1.sure w := by
  rw [Expr.sureAt.eq_def]

theorem sureAt_form (env : List (String × Ty)) (w : Want) (hw : w = .profile ∨ w = .motion ∨ w = .travel) (g : String)
    (args : List Expr) :
    (Expr.tag g args).sureAt env w = match tagWants w g with
      | none => true
      | some ws => (args.zip ws).all fun p => (synth env p.1).1.sure p.2 := by
  rw [Expr.sureAt.eq_def]
  have : (w == .profile || w == .motion || w == .travel) = true := by rcases hw with rfl | rfl | rfl <;> rfl
  simp only [this, ite_true]

theorem sureAt_gradient (env : List (String × Ty)) (args : List Expr) :
    (Expr.tag "linear" args).sureAt env .albedo = match args with
      | [a, f, t] => a.sureAt env .angle && f.sureAt env .colour && t.sureAt env .colour
      | _ => true := by
  rw [Expr.sureAt.eq_def]
  simp only [show (Want.albedo == .profile || Want.albedo == .motion) = false from rfl,
    show (Want.albedo == .albedo && "linear" == "linear") = true from rfl, ite_true]
  rcases args with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | _⟩⟩⟩ <;> rfl

theorem sureAt_tag_other (env : List (String × Ty)) (w : Want) (g : String) (args : List Expr)
    (hw : ¬(w = .profile ∨ w = .motion ∨ w = .travel)) (hg : ¬(w = .albedo ∧ g = "linear")) :
    (Expr.tag g args).sureAt env w = (synth env (.tag g args)).1.sure w := by
  rw [Expr.sureAt.eq_def]
  simp only [not_or, not_and] at hw hg
  have h1 : (w == .profile || w == .motion || w == .travel) = false := by simp [hw.1, hw.2.1, hw.2.2]
  have h2 : (w == .albedo && g == "linear") = false := by
    by_cases h : w = .albedo
    · simp [h, hg h]
    · simp [h]
  simp [h1, h2]

theorem all_attach_val {α} (l : List α) (p : α → Bool) : (l.attach.all fun x => p x.1) = l.all p := by
  simp

theorem sureAt_finish (env : List (String × Ty)) (fs : List (String × Expr)) :
    (Expr.record fs).sureAt env .finish = fs.all fun p => match finishWant p.1 with
      | some fw => p.2.sureAt env fw
      | none => true := by
  rw [Expr.sureAt.eq_def]
  simp only [show (Want.finish == Want.finish) = true from rfl, ite_true]
  exact all_attach_val fs (fun p => match finishWant p.1 with
    | some fw => p.2.sureAt env fw
    | none => true)

theorem sureAt_record_other (env : List (String × Ty)) (w : Want) (fs : List (String × Expr)) (hw : w ≠ .finish) :
    (Expr.record fs).sureAt env w = (synth env (.record fs)).1.sure w := by
  rw [Expr.sureAt.eq_def]
  simp [hw]

theorem sureAt_list (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    (Expr.list xs).sureAt env w = if w == .list && xs.isEmpty then true
      else if w == .carve then (match (synth env (.list xs)).1 with
        | .list e => e.sure .carve
        | _ => false)
      else (synth env (.list xs)).1.sure w := by
  rw [Expr.sureAt.eq_def]

theorem sureAt_tuple (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    (Expr.tuple xs).sureAt env w = if w.isListed then xs.all fun x => x.sureAt env w.each
      else if w == .outline then
        match xs with
        | [width, finish] => width.sureAt env .length && finish.sureAt env .finish
        | _ => true
      else (synth env (.tuple xs)).1.sure w := by
  rw [Expr.sureAt.eq_def]
  simp only
  by_cases hl : w.isListed = true
  · simp only [hl, ite_true]
    exact all_attach_val xs (fun x => x.sureAt env w.each)
  · simp only [hl, Bool.false_eq_true, ite_false]
    by_cases ho : (w == .outline) = true
    · simp only [ho, ite_true]
      rcases xs with _ | ⟨a, _ | ⟨b, _ | _⟩⟩ <;> rfl
    · simp only [ho, Bool.false_eq_true, ite_false]

/-! ## A place's want -/

theorem typeSays_false {env : List (String × Ty)} {w : Want} {e : Expr} (h : typeSays env w e = false) :
    (synth env e).2 = false ∧ satisfies w (synth env e).1 = true := by
  unfold typeSays at h
  rcases hs : synth env e with ⟨t, r⟩
  simp_all

theorem Both.zip_right {R : β → α → Prop} {xs : List β} {as : List α} (hb : Both R xs as) :
    ∀ (ws : List γ) (q : α × γ), q ∈ as.zip ws → ∃ x, (x, q.2) ∈ xs.zip ws ∧ R x q.1 := by
  induction hb with
  | nil => intro ws q h; simp at h
  | @cons x a xs as hr _ ih =>
    intro ws q h
    cases ws with
    | nil => simp at h
    | cons w ws =>
      simp only [List.zip_cons_cons, List.mem_cons] at h
      rcases h with rfl | h
      · exact ⟨x, by simp, hr⟩
      · obtain ⟨y, hy, r⟩ := ih ws q h
        exact ⟨y, List.mem_cons_of_mem _ hy, r⟩

theorem mem_zip_left {xs : List α} {ws : List β} (hl : xs.length ≤ ws.length) {x : α} (hx : x ∈ xs) :
    ∃ w, (x, w) ∈ xs.zip ws := by
  induction xs generalizing ws with
  | nil => simp at hx
  | cons y ys ih =>
    cases ws with
    | nil => simp at hl
    | cons w ws =>
      simp only [List.mem_cons] at hx
      simp only [List.zip_cons_cons, List.mem_cons, Prod.mk.injEq]
      rcases hx with rfl | hx
      · exact ⟨w, .inl ⟨rfl, rfl⟩⟩
      · obtain ⟨v, hv⟩ := ih (by simpa using hl) hx
        exact ⟨v, .inr hv⟩

theorem bound_word {n : String} (h : (boundTy n matches .ident _) = true) : boundVal n = .name n := by
  unfold boundTy at h
  unfold boundVal
  by_cases h1 : n = "t"
  · simp [h1] at h
  by_cases h1' : n = "text_scale"
  · simp [h1'] at h
  by_cases h2 : n = "window"
  · simp [h2] at h
  by_cases h3 : (n = "pressed" ∨ n = "hovered") ∨ n = "enabled"
  · simp only [beq_iff_eq, h1, h1', h2, or_false, ite_false, Bool.or_eq_true] at h ⊢
    rw [ite_eq_left h3] at h
    simp at h
  · simp only [beq_iff_eq, h1, h1', h2, or_false, ite_false, Bool.or_eq_true]
    rw [ite_eq_right h3]

/-! ## T1 -/

/-- An expression `check` types is read where its type is. -/
theorem type_sound {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) {w : Want}
    {e : Expr} (hp : e.plain tys = true) (hc : typeSays tys w e = false) (hu : (synth tys e).1.sure w = true) :
    ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true := by
  obtain ⟨h2, hs⟩ := typeSays_false hc
  exact prop_sound tys vals henv htys e hp h2 w hu hs

/-- Of a form's arguments, each of a type its place's want is sure of and
lets through, the values a run makes read as the form's reader reads them. -/
theorem form_reads {tys : List (String × Ty)} {ws : List Want} {args : List Expr} {as : List Value}
    (hws : ∀ aw ∈ ws, aw.part = true)
    (hargs : ∀ p ∈ args.zip ws, satisfies p.2 (synth tys p.1).1 = true ∧ (synth tys p.1).1.sure p.2 = true)
    (hb : Both (fun a x => conforms x (synth tys a).1 = true) args as) :
    ∀ q ∈ as.zip ws, partReads q.2 q.1 = true := by
  rintro ⟨x, aw⟩ hm
  obtain ⟨a, ha, hc⟩ := hb.zip_right ws (x, aw) hm
  obtain ⟨hs, hu⟩ := hargs _ ha
  have := satisfies_sound aw _ hu hs x hc
  rw [accepts_part (hws aw (List.of_mem_zip ha).2)] at this
  exact this

/-- A whole with values has each part's value among the part's outcomes. -/
theorem outcomesOfList_ok (g : β → List (Outcome α)) : (xs : List β) → (as : List α) →
    .ok as ∈ outcomesOfList (xs.map g) → Both (fun x a => .ok a ∈ g x) xs as
  | [], as, h => by
    simp only [List.map_nil, outcomesOfList, List.mem_singleton, Outcome.ok.injEq] at h
    subst h; exact .nil
  | x :: xs, as, h => by
    simp only [List.map_cons, outcomesOfList, List.mem_flatMap] at h
    obtain ⟨o, ho, h⟩ := h
    cases o with
    | ok a =>
      simp only [Outcome.bind_ok, List.mem_map] at h
      obtain ⟨o', ho', he⟩ := h
      cases o' with
      | ok as' =>
        simp only [Outcome.map_ok, Outcome.ok.injEq] at he
        subst he
        exact .cons ho (outcomesOfList_ok g xs as' ho')
      | refused | past => simp at he
    | refused | past => simp at h

theorem carveMemberAll_mem : (ts : Tys) → carveMemberAll ts = true → ∀ m ∈ ts.toList, carveMembers m = true
  | .nil, _, m, hm => by simp at hm
  | .cons t ts, h, m, hm => by
    rw [carveMemberAll] at h
    simp only [Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact h.1
    · exact carveMemberAll_mem ts h.2 m hm

/-- Of a type of carves a list's element may be, sure of a carve, every
value is one carve. -/
theorem carve_member_one : (e : Ty) → carveMembers e = true → e.sure .carve = true → (v : Value) →
    conforms v e = true → carveOne v = true
  | .either ts, hm, hu, v, hc => by
    rw [conforms, anyConforms_eq, List.any_eq_true] at hc
    obtain ⟨m, hmem, hc⟩ := hc
    have := Tys.sizeOf_lt_of_mem ts hmem
    have hall := carveMemberAll_mem ts (by rw [carveMembers] at hm; exact hm)
    exact carve_member_one m (hall m hmem) (Tys.sure_of_mem ts (by simpa [Ty.sure] using hu) hmem) v hc
  | .record fs, hm, hu, v, hc => by
    have hs : satisfies .carve (.record fs) = true := by
      rw [carveMembers] at hm; simpa [satisfies] using hm
    have := satisfies_sound .carve (.record fs) hu hs v hc
    cases v with
    | record xs => simpa [accepts, reads] using this
    | _ => simp [conforms] at hc
  | .unknown, _, hu, _, _ => by simp [Ty.sure] at hu
  | .num _, hm, _, _, _ | .int, hm, _, _, _ | .str, hm, _, _, _ | .bool, hm, _, _, _ | .colour, hm, _, _, _
  | .finish, hm, _, _, _ | .list _, hm, _, _, _ | .tuple _, hm, _, _, _ | .ident _, hm, _, _, _
  | .word, hm, _, _, _ | .tagged _ _, hm, _, _, _ | .material, hm, _, _, _ | .lit _, hm, _, _, _ => by
    simp [carveMembers] at hm
termination_by e => sizeOf e
decreasing_by all_goals (subst_vars; simp <;> omega)

/-- A list of carves written, of no more than a box takes, its element type
sure of a carve and taken: every run is read. -/
theorem carves_written_sound {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) {xs : List Expr} (hp : (Expr.list xs).plain tys = true)
    (hc : typeSays tys .carve (.list xs) = false) (hmany : xs.length ≤ maxCarves)
    (hu : (match (synth tys (.list xs)).1 with
      | .list e => e.sure .carve
      | _ => false) = true) :
    ∀ o ∈ evalAll vals (.list xs), o = .past ∨ ∃ v, o = .ok v ∧ accepts .carve v = true := by
  obtain ⟨h2, hs⟩ := typeSays_false hc
  intro o ho
  have hgood := expr_sound tys vals henv htys (.list xs) hp h2 o ho
  simp only [evalAll, List.mem_map] at ho
  obtain ⟨o', ho', rfl⟩ := ho
  cases o' with
  | past => exact .inl rfl
  | refused => simp [Outcome.map, Good] at hgood
  | ok as =>
    have hlen : as.length = xs.length := by
      simpa using (outcomesOfList_ok (fun x => evalAll vals x.1) xs.attach as ho').length_eq
    refine .inr ⟨_, rfl, ?_⟩
    generalize hst : (synth tys (.list xs)).1 = st at hu hs hgood
    cases st with
    | list e =>
      simp only [Good, Outcome.map, reduceCtorEq, false_or, Outcome.ok.injEq, exists_eq_left'] at hgood
      simp only [conforms, List.all_eq_true] at hgood
      simp only [satisfies] at hs
      simp only [accepts, reads, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true]
      exact ⟨by omega, fun a ha => carve_member_one e hs hu a (hgood a ha)⟩
    | _ => simp at hu

/-- **T1 where a want is.** Where the check pass says nothing of a plain
expression written where `w` is wanted, and is sure of each type it holds
to a want, every run is read by the want's reader, or is refused for a
magnitude. -/
theorem check_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (w : Want) → (e : Expr) → e.plain tys = true → checkAt tys w e = false → e.sureAt tys w = true →
    ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true
  | w, .cond c a b, hp, hc, hu => by
    rw [checkAt_cond] at hc
    rw [sureAt_cond] at hu
    rcases hsc : synth tys c with ⟨tc, rc⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [condSays, hsc, Bool.or_eq_false_iff, Bool.not_eq_false'] at hc
    simp only [Bool.and_eq_true] at hu
    obtain ⟨⟨⟨rfl, hbool⟩, hca⟩, hcb⟩ := hc
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hab⟩ := hp
    have htc := hab.resolve_left (by simp)
    have ihc := expr_sound tys vals henv htys c hpc (by simp [hsc])
    rw [hsc] at ihc
    intro o ho
    simp only [evalAll, List.mem_flatMap] at ho
    obtain ⟨oc, hoc, ho⟩ := ho
    rcases ihc oc hoc with rfl | ⟨vc, rfl, hvc⟩
    · simp at ho; subst ho; exact .inl rfl
    · have hb : tc.boolish = true := by cases tc <;> simp_all [Ty.boolish]
      obtain ⟨-, rfl⟩ := boolish_ab htc hb (hvc)
      simp only [Outcome.bind_ok, ite_true, List.mem_append] at ho
      rcases ho with ho | ho
      · exact check_sound tys vals henv htys w a hpa hca hu.1 o ho
      · exact check_sound tys vals henv htys w b hpb hcb hu.2 o ho
  | w, .var n, hp, hc, hu => by
    rw [checkAt_var] at hc
    rw [sureAt_var] at hu
    have he := henv n
    cases hl : tys.lookup n with
    | some t =>
      simp only [hl] at hc hu
      have hc' : typeSays tys w (.var n) = false := by cases w <;> simpa using hc
      have hu' : (synth tys (.var n)).1.sure w = true := by cases w <;> simpa using hu
      exact type_sound henv htys hp hc' hu'
    | none =>
      have hv : vals.lookup n = none := by
        cases hv : vals.lookup n <;> simp_all
      have hrun : evalAll vals (.var n) = [.ok (boundVal n)] := by simp [evalAll, hv]
      simp only [hl] at hc hu
      cases w
      case oneOf names =>
        rw [hrun, bound_word hu]
        simp only [List.mem_singleton, forall_eq]
        refine .inr ⟨_, rfl, ?_⟩
        simpa [accepts, reads] using hc
      case motion =>
        rw [hrun, bound_word hu]
        simp only [List.mem_singleton, forall_eq]
        refine .inr ⟨_, rfl, ?_⟩
        simpa [accepts, reads] using hc
      case profile =>
        rw [hrun, bound_word hu]
        simp only [List.mem_singleton, forall_eq]
        refine .inr ⟨_, rfl, ?_⟩
        simp only [Bool.not_eq_false', Bool.or_eq_true, beq_iff_eq] at hc
        simp [accepts, reads, hc]
      all_goals exact type_sound henv htys hp hc hu
  | w, .tag g args, hp, hc, hu => by
    have hpa : ∀ a ∈ args, a.plain tys = true := by
      simpa [Expr.plain] using hp
    -- The runs: past, or the call of the arguments' values, each of its type.
    have hruns : (∀ a ∈ args, (synth tys a).2 = false) → ∀ o ∈ evalAll vals (.tag g args), o = .past ∨
        ∃ as, o = .ok (.call g as) ∧ Both (fun a x => conforms x (synth tys a).1 = true) args as := by
      intro h2 o ho
      simp only [evalAll, List.mem_map] at ho
      obtain ⟨o', ho', rfl⟩ := ho
      rcases outcomesOfList_good (R := fun (x : {e // e ∈ args}) a => conforms a (synth tys x.1).1 = true)
        (fun x => evalAll vals x.1) args.attach
        (fun ⟨e, he⟩ _ o ho => (expr_sound tys vals henv htys e (hpa e he) (h2 e he) o ho))
        o' ho' with rfl | ⟨as, rfl, h⟩
      · exact .inl rfl
      · have hb := h.map_left (R := fun a x => conforms x (synth tys a).1 = true) (g := Subtype.val)
        simp only [List.attach_map_subtype_val] at hb
        exact .inr ⟨as, rfl, hb⟩
    by_cases hw : w = .profile ∨ w = .motion ∨ w = .travel
    · rw [checkAt_form _ _ hw] at hc
      rw [sureAt_form _ _ hw] at hu
      cases hwg : tagWants w g with
      | none => simp [hwg] at hc
      | some ws =>
        simp only [hwg, formSays, Bool.or_eq_false_iff, List.any_eq_false, List.all_eq_true,
          List.isEmpty_eq_false_iff, decide_eq_false_iff_not, Nat.not_lt] at hc hu
        obtain ⟨⟨⟨hne, hlen⟩, hedge⟩, hargs⟩ := hc
        have hts : ∀ p ∈ args.zip ws, typeSays tys p.2 p.1 = false ∧ (synth tys p.1).1.sure p.2 = true := by
          intro p hp'
          exact ⟨by simpa using hargs p hp', hu p hp'⟩
        have h2 : ∀ a ∈ args, (synth tys a).2 = false := by
          intro a ha
          obtain ⟨aw, haw⟩ := mem_zip_left hlen ha
          exact (typeSays_false (hts _ haw).1).1
        intro o ho
        rcases hruns h2 o ho with rfl | ⟨as, rfl, hb⟩
        · exact .inl rfl
        refine .inr ⟨_, rfl, ?_⟩
        have hl : as.length = args.length := hb.length_eq
        have hread := form_reads (tagWants_part hwg)
          (fun p hp' => ⟨(typeSays_false (hts p hp').1).2, (hts p hp').2⟩) hb
        have hok : formOk g ws as = true := by
          simp only [formOk, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, ne_eq,
            decide_eq_true_eq, List.all_eq_true]
          refine ⟨⟨⟨?_, by omega⟩, ?_⟩, hread⟩
          · intro h
            subst h
            exact hne (List.length_eq_zero_iff.mp (by simpa using hl.symm))
          · simpa [hl] using hedge
        rcases hw with rfl | rfl | rfl <;> simp [accepts, reads, hwg, hok]
    by_cases hg : w = .albedo ∧ g = "linear"
    · obtain ⟨rfl, rfl⟩ := hg
      rw [checkAt_gradient] at hc
      rw [sureAt_gradient] at hu
      match hm : args, hpa, hc, hu, hruns with
      | [a, f, t], hpa, hc, hu, hruns =>
        simp only [Bool.or_eq_false_iff, Bool.and_eq_true] at hc hu
        obtain ⟨⟨hca, hcf⟩, hct⟩ := hc
        obtain ⟨⟨hua, huf⟩, hut⟩ := hu
        have hpa' := hpa a (by simp)
        have hpf := hpa f (by simp)
        have hpt := hpa t (by simp)
        intro o ho
        simp only [evalAll, List.attach_cons, List.attach_nil, List.map_cons, List.map_nil, outcomesOfList,
          List.mem_map, List.mem_flatMap] at ho
        obtain ⟨o', ⟨oa, hoa, ho'⟩, rfl⟩ := ho
        rcases check_sound tys vals henv htys .angle a hpa' hca hua oa hoa with rfl | ⟨x, rfl, hx⟩
        · simp at ho'; subst ho'; exact .inl rfl
        simp only [Outcome.bind_ok, List.mem_map, List.mem_flatMap] at ho'
        obtain ⟨o2, ⟨of, hof, ho2⟩, rfl⟩ := ho'
        rcases check_sound tys vals henv htys .colour f hpf hcf huf of hof with rfl | ⟨y, rfl, hy⟩
        · simp at ho2; subst ho2; exact .inl rfl
        simp only [Outcome.bind_ok, List.mem_map, List.mem_flatMap] at ho2
        obtain ⟨o3, ⟨ot, hot, ho3⟩, rfl⟩ := ho2
        rcases check_sound tys vals henv htys .colour t hpt hct hut ot hot with rfl | ⟨z, rfl, hz⟩
        · simp at ho3; subst ho3; exact .inl rfl
        simp only [Outcome.bind_ok, List.mem_singleton] at ho3
        subst ho3
        refine .inr ⟨_, rfl, ?_⟩
        rw [accepts_part rfl] at hx hy hz
        simp only [partReads] at hx hy hz
        simp [accepts, reads, albedoOk, albedoOk.gradientArgs, hx, hy, hz]
      | [], _, hc, _, _ | [_], _, hc, _, _ | [_, _], _, hc, _, _ | _ :: _ :: _ :: _ :: _, _, hc, _, _ =>
        simp at hc
    · rw [checkAt_tag_other _ _ _ _ hw hg] at hc
      rw [sureAt_tag_other _ _ _ _ hw hg] at hu
      exact type_sound henv htys hp hc hu
  | w, .record fs, hp, hc, hu => by
    by_cases hw : w = .finish
    · subst hw
      rw [checkAt_finish] at hc
      rw [sureAt_finish] at hu
      simp only [Bool.or_eq_false_iff, List.any_eq_false, List.all_eq_true] at hc hu
      obtain ⟨-, hfs⟩ := hc
      simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach, forall_const,
        Subtype.forall] at hp
      have hf : ∀ p ∈ fs, ∃ fw, finishWant p.1 = some fw ∧ checkAt tys fw p.2 = false ∧
          p.2.sureAt tys fw = true := by
        intro p hm
        have h1 := hfs p hm
        have h2 := hu p hm
        cases hk : finishWant p.1 with
        | none => simp [hk] at h1
        | some fw =>
          simp only [hk] at h1 h2
          exact ⟨fw, rfl, by simpa using h1, h2⟩
      intro o ho
      simp only [evalAll, List.mem_map] at ho
      obtain ⟨o', ho', rfl⟩ := ho
      rcases outcomesOfList_good
        (R := fun (x : {p // p ∈ fs}) (q : String × Value) => q.1 = x.1.1 ∧ finishField q.1 q.2 = true)
        (fun x => (evalAll vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
        (fun ⟨p, hpm⟩ _ o ho => by
          simp only [List.mem_map] at ho
          obtain ⟨o2, ho2, rfl⟩ := ho
          obtain ⟨fw, hk, hc', hu'⟩ := hf p hpm
          rcases check_sound tys vals henv htys fw p.2 (hp.2 p hpm) hc' hu' o2 ho2 with rfl | ⟨v, rfl, hv⟩
          · exact .inl rfl
          · refine .inr ⟨(p.1, v), rfl, rfl, ?_⟩
            rw [accepts_part (finishWant_part hk)] at hv
            simpa [finishField, hk] using hv)
        o' ho' with rfl | ⟨kvs, rfl, h⟩
      · exact .inl rfl
      · refine .inr ⟨_, rfl, ?_⟩
        simp only [accepts, reads, finishReads, List.all_eq_true]
        intro kv hkv
        obtain ⟨x, -, hx⟩ := h.right hkv
        exact hx.2
    · rw [checkAt_record_other _ _ _ hw] at hc
      rw [sureAt_record_other _ _ _ hw] at hu
      exact type_sound henv htys hp hc hu
  | w, .list xs, hp, hc, hu => by
    rw [checkAt_list] at hc
    rw [sureAt_list] at hu
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff] at hp'
    have hle : (w == .list && xs.isEmpty) = false := by simp [hp'.1]
    simp only [hle, Bool.false_eq_true, ite_false] at hc hu
    split at hc
    · cases hc
    · rename_i hmany
      by_cases hw : w = .carve
      · subst hw
        simp only [show (Want.carve == Want.carve) = true from rfl, ite_true] at hu
        simp only [show (Want.carve == Want.carve) = true from rfl, Bool.true_and, decide_eq_true_eq,
          Nat.not_lt] at hmany
        exact carves_written_sound henv htys hp hc hmany hu
      · simp only [show (w == Want.carve) = false from by simp [hw], Bool.false_eq_true, ite_false] at hu
        exact type_sound henv htys hp hc hu
  | w, .tuple xs, hp, hc, hu => by
    rw [checkAt_tuple] at hc
    rw [sureAt_tuple] at hu
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp'
    by_cases hl : w.isListed = true
    · simp only [hl, ite_true, Bool.or_eq_false_iff, List.any_eq_false, List.all_eq_true] at hc hu
      obtain ⟨hxs, hcount⟩ := hc
      intro o ho
      simp only [evalAll, List.mem_map] at ho
      obtain ⟨o', ho', rfl⟩ := ho
      rcases outcomesOfList_good (R := fun (_ : {e // e ∈ xs}) a => accepts w.each a = true)
        (fun x => evalAll vals x.1) xs.attach
        (fun ⟨e, he⟩ _ o ho =>
          check_sound tys vals henv htys w.each e (hp'.2 e he) (by simpa using hxs e he) (hu e he) o ho)
        o' ho' with rfl | ⟨as, rfl, h⟩
      · exact .inl rfl
      refine .inr ⟨_, rfl, ?_⟩
      have hlen : as.length = xs.length := by simpa using h.length_eq
      have hall : ∀ a ∈ as, accepts w.each a = true := fun a ha => by
        obtain ⟨x, -, hx⟩ := h.right ha
        exact hx
      exact listed_good hl hall (by rw [hlen]; simpa using hcount)
    · by_cases hwo : w = .outline
      · subst hwo
        simp only [hl, Bool.false_eq_true, ite_false, show (Want.outline == .outline) = true from rfl,
          ite_true] at hc hu
        match hm : xs, hp', hc, hu with
        | [a, b], hp', hc, hu =>
          simp only [Bool.or_eq_false_iff, Bool.and_eq_true] at hc hu
          have hpa := hp'.2 a (by simp)
          have hpb := hp'.2 b (by simp)
          intro o ho
          simp only [evalAll, List.attach_cons, List.attach_nil, List.map_cons, List.map_nil, outcomesOfList,
            List.mem_map, List.mem_flatMap] at ho
          obtain ⟨o', ⟨oa, hoa, ho'⟩, rfl⟩ := ho
          rcases check_sound tys vals henv htys .length a hpa hc.1 hu.1 oa hoa with rfl | ⟨x, rfl, hx⟩
          · simp at ho'; subst ho'; exact .inl rfl
          simp only [Outcome.bind_ok, List.mem_map, List.mem_flatMap] at ho'
          obtain ⟨o2, ⟨ob, hob, ho2⟩, rfl⟩ := ho'
          rcases check_sound tys vals henv htys .finish b hpb hc.2 hu.2 ob hob with rfl | ⟨y, rfl, hy⟩
          · simp at ho2; subst ho2; exact .inl rfl
          simp only [Outcome.bind_ok, List.mem_singleton] at ho2
          subst ho2
          refine .inr ⟨_, rfl, ?_⟩
          simp only [accepts, reads] at hx hy
          simp [accepts, reads, hx, hy]
        | [], _, hc, _ | [_], _, hc, _ | _ :: _ :: _ :: _, _, hc, _ => simp at hc
      · have hwo' : (w == .outline) = false := by simp [hwo]
        simp only [hl, hwo', Bool.false_eq_true, ite_false] at hc hu
        exact type_sound henv htys hp hc hu
  | _, .int, hp, hc, hu | _, .num _, hp, hc, hu | _, .str _, hp, hc, hu | _, .bool, hp, hc, hu
  | _, .hex, hp, hc, hu | _, .field _ _, hp, hc, hu | _, .index _ _, hp, hc, hu
  | _, .call _ _, hp, hc, hu | _, .unary _ _, hp, hc, hu | _, .binary _ _ _, hp, hc, hu
  | _, .entry _ _, hp, hc, hu | _, .slotAt _, hp, hc, hu | _, .text _, hp, hc, hu => by
    rw [checkAt_other _ _ _ rfl] at hc
    rw [sureAt_other _ _ _ rfl] at hu
    exact type_sound henv htys hp hc hu
termination_by _ e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ xs›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | (subst hm; simp; omega)

/-! ## Where each type is one -/

/-- Whether each type `check` holds to a want, where it holds `e` to `w`,
has no union in it (`Ty.simple`). -/
def Expr.simpleAt (env : List (String × Ty)) (w : Want) : Expr → Bool
  | .cond _ a b => a.simpleAt env w && b.simpleAt env w
  | .var n =>
    match w, env.lookup n with
    | .oneOf _, none | .motion, none | .profile, none => true
    | _, _ => (synth env (.var n)).1.simple
  | .tag g args =>
    if w == .profile || w == .motion || w == .travel then
      match tagWants w g with
      | none => true
      | some _ => args.all fun a => (synth env a).1.simple
    else if w == .albedo && g == "linear" then
      match _h : args with
      | [a, f, t] => a.simpleAt env .angle && f.simpleAt env .colour && t.simpleAt env .colour
      | _ => true
    else (synth env (.tag g args)).1.simple
  | .record fs =>
    if w == .finish then
      (synth env (.record fs)).1.simple && fs.attach.all fun ⟨p, _⟩ => match finishWant p.1 with
        | some fw => p.2.simpleAt env fw
        | none => true
    else (synth env (.record fs)).1.simple
  | .tuple xs =>
    if w.isListed then xs.attach.all fun ⟨x, _⟩ => x.simpleAt env w.each
    else if w == .outline then
      match _hxs : xs with
      | [width, finish] => width.simpleAt env .length && finish.simpleAt env .finish
      | _ => true
    else (synth env (.tuple xs)).1.simple
  | e => (synth env e).1.simple
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ xs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | (subst _h; simp; omega)
    | (subst _hxs; simp; omega)

theorem simpleAt_other (env : List (String × Ty)) (w : Want) (e : Expr) (h : e.formed = false) :
    e.simpleAt env w = (synth env e).1.simple := by
  cases e <;> simp [Expr.formed] at h <;> (rw [Expr.simpleAt] <;> simp)

theorem simpleAt_cond (env : List (String × Ty)) (w : Want) (c a b : Expr) :
    (Expr.cond c a b).simpleAt env w = (a.simpleAt env w && b.simpleAt env w) := by
  rw [Expr.simpleAt.eq_def]

theorem simpleAt_var (env : List (String × Ty)) (w : Want) (n : String) :
    (Expr.var n).simpleAt env w = match w, env.lookup n with
      | .oneOf _, none | .motion, none | .profile, none => true
      | _, _ => (synth env (.var n)).1.simple := by
  rw [Expr.simpleAt.eq_def]

theorem simpleAt_form (env : List (String × Ty)) (w : Want) (hw : w = .profile ∨ w = .motion ∨ w = .travel) (g : String)
    (args : List Expr) :
    (Expr.tag g args).simpleAt env w = match tagWants w g with
      | none => true
      | some _ => args.all fun a => (synth env a).1.simple := by
  rw [Expr.simpleAt.eq_def]
  have : (w == .profile || w == .motion || w == .travel) = true := by rcases hw with rfl | rfl | rfl <;> rfl
  simp only [this, ite_true]

theorem simpleAt_gradient (env : List (String × Ty)) (args : List Expr) :
    (Expr.tag "linear" args).simpleAt env .albedo = match args with
      | [a, f, t] => a.simpleAt env .angle && f.simpleAt env .colour && t.simpleAt env .colour
      | _ => true := by
  rw [Expr.simpleAt.eq_def]
  simp only [show (Want.albedo == .profile || Want.albedo == .motion) = false from rfl,
    show (Want.albedo == .albedo && "linear" == "linear") = true from rfl, ite_true]
  rcases args with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | _⟩⟩⟩ <;> rfl

theorem simpleAt_tag_other (env : List (String × Ty)) (w : Want) (g : String) (args : List Expr)
    (hw : ¬(w = .profile ∨ w = .motion ∨ w = .travel)) (hg : ¬(w = .albedo ∧ g = "linear")) :
    (Expr.tag g args).simpleAt env w = (synth env (.tag g args)).1.simple := by
  rw [Expr.simpleAt.eq_def]
  simp only [not_or, not_and] at hw hg
  have h1 : (w == .profile || w == .motion || w == .travel) = false := by simp [hw.1, hw.2.1, hw.2.2]
  have h2 : (w == .albedo && g == "linear") = false := by
    by_cases h : w = .albedo
    · simp [h, hg h]
    · simp [h]
  simp [h1, h2]

theorem simpleAt_finish (env : List (String × Ty)) (fs : List (String × Expr)) :
    (Expr.record fs).simpleAt env .finish = ((synth env (.record fs)).1.simple && fs.all fun p =>
      match finishWant p.1 with
      | some fw => p.2.simpleAt env fw
      | none => true) := by
  rw [Expr.simpleAt.eq_def]
  simp only [show (Want.finish == Want.finish) = true from rfl, ite_true]
  congr 1
  exact all_attach_val fs (fun p => match finishWant p.1 with
    | some fw => p.2.simpleAt env fw
    | none => true)

theorem simpleAt_record_other (env : List (String × Ty)) (w : Want) (fs : List (String × Expr)) (hw : w ≠ .finish) :
    (Expr.record fs).simpleAt env w = (synth env (.record fs)).1.simple := by
  rw [Expr.simpleAt.eq_def]
  simp [hw]

theorem simpleAt_list (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    (Expr.list xs).simpleAt env w = (synth env (.list xs)).1.simple := by
  rw [Expr.simpleAt.eq_def]

theorem simpleAt_tuple (env : List (String × Ty)) (w : Want) (xs : List Expr) :
    (Expr.tuple xs).simpleAt env w = if w.isListed then xs.all fun x => x.simpleAt env w.each
      else if w == .outline then
        match xs with
        | [width, finish] => width.simpleAt env .length && finish.simpleAt env .finish
        | _ => true
      else (synth env (.tuple xs)).1.simple := by
  rw [Expr.simpleAt.eq_def]
  simp only
  by_cases hl : w.isListed = true
  · simp only [hl, ite_true]
    exact all_attach_val xs (fun x => x.simpleAt env w.each)
  · simp only [hl, Bool.false_eq_true, ite_false]
    by_cases ho : (w == .outline) = true
    · simp only [ho, ite_true]
      rcases xs with _ | ⟨a, _ | ⟨b, _ | _⟩⟩ <;> rfl
    · simp only [ho, Bool.false_eq_true, ite_false]

/-! ## T2 -/

/-- What T2 says of a run: some is refused, or makes a value the reader
refuses. -/
def Bad (vals : List (String × Value)) (w : Want) (e : Expr) : Prop :=
  .refused ∈ evalAll vals e ∨ ∃ v, .ok v ∈ evalAll vals e ∧ accepts w v = false

theorem simple_members {t : Ty} (h : t.simple = true) (p : Ty → Bool) (hp : t.membersAny p = true) : p t = true := by
  cases t <;> simp_all [Ty.simple, Ty.membersAny, Ty.members, Tys.anyOf]

theorem notMaterial_value {t : Ty} {v : Value} (hn : t.simple = true) (hm : t.notMaterial = true)
    (hc : conforms v t = true) : (∃ n, v = .name n) ∨ ∃ s, v = .str s := by
  have := simple_members hn _ hm
  cases t <;> simp at this <;> cases v <;> simp_all [conforms]

theorem Fields.namesNoMaterial_mem : (fs : Fields) → fs.namesNoMaterial = true →
    ∃ m, ("material", m) ∈ fs.toList ∧ m.notMaterial = true
  | .nil, h => by simp [Fields.namesNoMaterial] at h
  | .cons k t fs, h => by
    simp only [Fields.namesNoMaterial, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at h
    rcases h with ⟨rfl, ht⟩ | h
    · exact ⟨t, by simp, ht⟩
    · obtain ⟨m, hm, hn⟩ := Fields.namesNoMaterial_mem fs h
      exact ⟨m, by simp [hm], hn⟩

/-- A record held where a finish is wanted, whose `material` is a name or a
string: the finish reader refuses it. -/
theorem finish_named {kvs : List (String × Value)} {x : Value} (hm : ("material", x) ∈ kvs)
    (hx : (∃ n, x = .name n) ∨ ∃ s, x = .str s) : accepts .finish (.record kvs) = false := by
  simp only [accepts, reads, finishReads, List.all_eq_false]
  refine ⟨_, hm, ?_⟩
  rcases hx with ⟨n, rfl⟩ | ⟨s, rfl⟩ <;> simp [finishField, finishWant, partReads]

/-- **T2 of an expression `check` types.** Where the check pass says
something of a plain expression held to a want by its type, a type with no
union, some run is refused or is refused by the reader. -/
theorem type_no_false_alarm {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) {w : Want} {e : Expr} (hp : e.plain tys = true)
    (hn : (synth tys e).1.simple = true) (hc : typeSays tys w e = true) : Bad vals w e := by
  unfold typeSays at hc
  rcases hs : synth tys e with ⟨t, r⟩
  rw [hs] at hn
  simp only [hs, Bool.or_eq_true, Bool.not_eq_true'] at hc
  exact prop_no_false_alarm tys vals henv htys hfull e hp w (by rw [hs]; exact hn) (by rw [hs]; exact hc)

theorem Both.and {R S : β → α → Prop} {xs : List β} {as : List α} (hr : Both R xs as) (hs : Both S xs as) :
    Both (fun x a => R x a ∧ S x a) xs as := by
  induction hr with
  | nil => exact .nil
  | cons r _ ih =>
    cases hs with
    | cons s hs => exact .cons ⟨r, s⟩ (ih hs)

theorem Both.zip_left {R : β → α → Prop} {xs : List β} {as : List α} (hb : Both R xs as) :
    ∀ (ws : List γ) (x : β) (w : γ), (x, w) ∈ xs.zip ws → ∃ a, (a, w) ∈ as.zip ws ∧ R x a := by
  induction hb with
  | nil => intro ws x w h; simp at h
  | @cons y a ys as hr _ ih =>
    intro ws x w h
    cases ws with
    | nil => simp at h
    | cons v ws =>
      simp only [List.zip_cons_cons, List.mem_cons, Prod.mk.injEq] at h
      rcases h with ⟨rfl, rfl⟩ | h
      · exact ⟨a, by simp, hr⟩
      · obtain ⟨b, hb, r⟩ := ih ws x w h
        exact ⟨b, List.mem_cons_of_mem _ hb, r⟩

/-- Parts each with a value or a refusal make a whole with values, as many
as the parts, or a refusal. -/
theorem parts_any (g : β → List (Outcome α)) (xs : List β)
    (hall : ∀ x ∈ xs, (∃ a, .ok a ∈ g x) ∨ .refused ∈ g x) :
    (∃ as, .ok as ∈ outcomesOfList (xs.map g) ∧ as.length = xs.length) ∨ .refused ∈ outcomesOfList (xs.map g) := by
  by_cases h : ∀ x ∈ xs, ∃ a, .ok a ∈ g x ∧ True
  · obtain ⟨as, has, hb⟩ := outcomesOfList_some g xs h
    exact .inl ⟨as, has, hb.length_eq⟩
  · have h' : ∃ x ∈ xs, ∀ a, .ok a ∉ g x := by
      refine Classical.byContradiction fun hc => h fun x hx => Classical.byContradiction fun hn => ?_
      exact hc ⟨x, hx, fun a ha => hn ⟨a, ha, trivial⟩⟩
    obtain ⟨x, hx, hn⟩ := h'
    refine .inr (outcomesOfList_refused g xs hall ⟨x, hx, ?_⟩)
    rcases hall x hx with ⟨a, ha⟩ | hr
    · exact absurd ha (hn a)
    · exact hr

/-- Parts each with a value or a refusal, one with a value of which `P`
holds or a refusal, make a whole with that one's value of which `P` holds,
or a refusal. -/
theorem parts_bad (g : β → List (Outcome α)) (xs : List β)
    (hall : ∀ x ∈ xs, (∃ a, .ok a ∈ g x) ∨ .refused ∈ g x) {x0 : β} (hx0 : x0 ∈ xs) (P : α → Prop)
    (h0 : (∃ a, .ok a ∈ g x0 ∧ P a) ∨ .refused ∈ g x0) :
    (∃ as, .ok as ∈ outcomesOfList (xs.map g) ∧ Both (fun x a => x = x0 → P a) xs as) ∨
      .refused ∈ outcomesOfList (xs.map g) := by
  rcases h0 with ⟨a0, ha0, hp0⟩ | hr
  · by_cases h : ∀ x ∈ xs, ∃ a, .ok a ∈ g x ∧ (x = x0 → P a)
    · obtain ⟨as, has, hb⟩ := outcomesOfList_some g xs h
      exact .inl ⟨as, has, hb⟩
    · have h' : ∃ x ∈ xs, ∀ a, .ok a ∈ g x → ¬(x = x0 → P a) := by
        refine Classical.byContradiction fun hc => h fun x hx => Classical.byContradiction fun hn => ?_
        exact hc ⟨x, hx, fun a ha hp => hn ⟨a, ha, hp⟩⟩
      obtain ⟨x, hx, hn⟩ := h'
      refine .inr (outcomesOfList_refused g xs hall ⟨x, hx, ?_⟩)
      rcases hall x hx with ⟨a, ha⟩ | hr
      · by_cases hxe : x = x0
        · subst hxe
          exact absurd (fun _ => hp0) (hn a0 ha0)
        · exact absurd (fun h => absurd h hxe) (hn a ha)
      · exact hr
  · exact .inr (outcomesOfList_refused g xs hall ⟨x0, hx0, hr⟩)

/-- A name no binding has, where a setting, a motion or a profile is
wanted, that is not one of its words: refused, whichever the evaluator
binds it to. -/
theorem bound_refused {w : Want} {n : String} (hw : w.isOneOf = true ∨ w = .motion ∨ w = .profile)
    (h : accepts w (.name n) = false) : accepts w (boundVal n) = false := by
  unfold boundVal
  split
  · rcases hw with hw | rfl | rfl
    · cases w <;> simp_all [Want.isOneOf, accepts, reads]
    · simp [accepts, reads]
    · simp [accepts, reads]
  · split
    · rcases hw with hw | rfl | rfl
      · cases w <;> simp_all [Want.isOneOf, accepts, reads]
      · simp [accepts, reads]
      · simp [accepts, reads]
    · split
      · rcases hw with hw | rfl | rfl
        · cases w <;> simp_all [Want.isOneOf, accepts, reads]
        · simp [accepts, reads]
        · simp [accepts, reads]
      · exact h

theorem synth_record_ty (tys : List (String × Ty)) (fs : List (String × Expr)) :
    (synth tys (.record fs)).1 = .record (Fields.ofList (fs.map fun p => (p.1, (synth tys p.2).1))) := by
  simp only [synth, List.map_map]
  congr 2
  exact List.attach_map_val (l := fs) (f := fun p => (p.1, (synth tys p.2).1))

/-- A record whose field the finish reader refuses: refused. -/
theorem finish_field_bad {kvs : List (String × Value)} {kv : String × Value} (hm : kv ∈ kvs)
    (h : finishField kv.1 kv.2 = false) : accepts .finish (.record kvs) = false := by
  simp only [accepts, reads, finishReads, List.all_eq_false]
  exact ⟨kv, hm, by simpa using h⟩

/-- **T2 where a want is.** Where the check pass says something of a plain
expression written where `w` is wanted, and each type it holds to a want
has no union, some run is refused, or makes a value the reader refuses. -/
theorem check_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (w : Want) → (e : Expr) → e.plain tys = true → e.simpleAt tys w = true → checkAt tys w e = true →
    Bad vals w e
  | w, .cond c a b, hp, hn, hc => by
    rw [checkAt_cond] at hc
    rw [simpleAt_cond] at hn
    rcases hsc : synth tys c with ⟨tc, rc⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hab⟩ := hp
    simp only [Bool.and_eq_true] at hn
    simp only [Bad, evalAll]
    cases hrc : rc
    · obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc, hrc])
      have hcv := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc, hrc]) _ hvc)
      rw [hsc] at hcv
      have htc := hab.resolve_left (by simp [hrc])
      by_cases hb : vc = .bool
      · subst hb
        have htc' : tc = .bool := by
          rcases ab_value htc hcv with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all
        subst htc'
        simp only [Bool.or_eq_true, condSays, hsc, hrc, Bool.false_or] at hc
        rcases hc with (hcc | hca) | hcb
        · simp at hcc
        · rcases check_no_false_alarm tys vals henv htys hfull w a hpa hn.1 hca with h | ⟨v, hv, hbad⟩
          · exact .inl ((flatMap_ok hvc (by simp [h])))
          · exact .inr ⟨_, (flatMap_ok hvc (by simp [hv])), hbad⟩
        · rcases check_no_false_alarm tys vals henv htys hfull w b hpb hn.2 hcb with h | ⟨v, hv, hbad⟩
          · exact .inl ((flatMap_ok hvc (by simp [h])))
          · exact .inr ⟨_, (flatMap_ok hvc (by simp [hv])), hbad⟩
      · exact .inl ((flatMap_ok hvc (by cases vc <;> simp_all)))
    · exact .inl ((refused_flatMap (expr_no_false_alarm tys vals henv htys hfull c hpc (by simp [hsc, hrc]))))
  | w, .var n, hp, hn, hc => by
    rw [checkAt_var] at hc
    rw [simpleAt_var] at hn
    have he := henv n
    cases hl : tys.lookup n with
    | some t =>
      simp only [hl] at hc hn
      have hc' : typeSays tys w (.var n) = true := by cases w <;> simpa using hc
      have hn' : (synth tys (.var n)).1.simple = true := by cases w <;> simpa using hn
      exact type_no_false_alarm henv htys hfull hp hn' hc'
    | none =>
      have hv : vals.lookup n = none := by
        cases hv : vals.lookup n <;> simp_all
      have hrun : .ok (boundVal n) ∈ evalAll vals (.var n) := by simp [evalAll, hv]
      simp only [hl] at hc hn
      cases w
      case oneOf names =>
        exact .inr ⟨_, hrun, bound_refused (by simp [Want.isOneOf]) (by simpa [accepts, reads] using hc)⟩
      case motion =>
        exact .inr ⟨_, hrun, bound_refused (by simp) (by simpa [accepts, reads] using hc)⟩
      case profile =>
        refine .inr ⟨_, hrun, bound_refused (by simp) ?_⟩
        simp only [Bool.not_eq_true', Bool.or_eq_false_iff, beq_eq_false_iff_ne, ne_eq] at hc
        simp [accepts, reads, hc.1, hc.2]
      all_goals exact type_no_false_alarm henv htys hfull hp hn hc
  | w, .tag g args, hp, hn, hc => by
    have hpa : ∀ a ∈ args, a.plain tys = true := by
      simpa [Expr.plain] using hp
    have hall : ∀ a ∈ args, (∃ v, .ok v ∈ evalAll vals a) ∨ .refused ∈ evalAll vals a := fun a ha => by
      rcases expr_either tys vals henv htys hfull a (hpa a ha) (expr_no_false_alarm tys vals henv htys hfull a (hpa a ha))
        with ⟨v, hv, -⟩ | h
      · exact .inl ⟨v, hv⟩
      · exact .inr h
    have hev : evalAll vals (.tag g args) = (outcomesOfList (args.map (evalAll vals))).map (·.map (.call g)) := by
      simp only [evalAll]
      rw [List.attach_map_val (l := args) (f := evalAll vals)]
    -- Any run of the arguments, and one with a part's bad value or refusal.
    have hany : (∃ as, .ok (.call g as) ∈ evalAll vals (.tag g args) ∧ as.length = args.length) ∨
        .refused ∈ evalAll vals (.tag g args) := by
      rw [hev]
      rcases parts_any (evalAll vals) args hall with ⟨as, has, hl⟩ | hr
      · exact .inl ⟨as, List.mem_map.2 ⟨_, has, rfl⟩, hl⟩
      · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
    have hbad : ∀ a0 ∈ args, ∀ P : Value → Prop, ((∃ v, .ok v ∈ evalAll vals a0 ∧ P v) ∨ .refused ∈ evalAll vals a0) →
        (∃ as, .ok (.call g as) ∈ evalAll vals (.tag g args) ∧ Both (fun x a => x = a0 → P a) args as) ∨
          .refused ∈ evalAll vals (.tag g args) := by
      intro a0 ha0 P h0
      rw [hev]
      rcases parts_bad (evalAll vals) args hall ha0 P h0 with ⟨as, has, hb⟩ | hr
      · exact .inl ⟨as, List.mem_map.2 ⟨_, has, rfl⟩, hb⟩
      · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
    by_cases hw : w = .profile ∨ w = .motion ∨ w = .travel
    · rw [checkAt_form _ _ hw] at hc
      rw [simpleAt_form _ _ hw] at hn
      have hread : ∀ as, accepts w (.call g as) = (tagWants w g).any (formOk g · as) := by
        intro as; rcases hw with rfl | rfl | rfl <;> simp [accepts, reads]
      cases hwg : tagWants w g with
      | none =>
        rcases hany with ⟨as, has, -⟩ | hr
        · exact .inr ⟨_, has, by simp [hread, hwg]⟩
        · exact .inl hr
      | some ws =>
        simp only [hwg, List.all_eq_true] at hc hn
        unfold formSays at hc
        simp only [Bool.or_eq_true, List.any_eq_true, decide_eq_true_eq, Bool.and_eq_true] at hc
        rcases hc with ((hempty | hlong) | hedge) | ⟨⟨a0, aw⟩, hm, hsay⟩
        all_goals first
          | (rcases hany with ⟨as, has, hl⟩ | hr
             · refine .inr ⟨_, has, ?_⟩
               simp only [hread, hwg, Option.any_some, formOk, Bool.and_eq_false_iff, Bool.not_eq_false',
                 List.isEmpty_iff, hl]
               simp_all
             · exact .inl hr)
          | skip
        -- An argument is said something of, by its type.
        have ha0 := (List.of_mem_zip hm).1
        have hs0 := hn a0 ha0
        rcases type_no_false_alarm henv htys hfull (hpa a0 ha0) hs0 hsay with hr | ⟨x, hx, hxb⟩
        · rcases hbad a0 ha0 (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
          · obtain ⟨a, -, ha⟩ := hb.left ha0
            exact absurd (ha rfl) id
          · exact .inl hr'
        · rcases hbad a0 ha0 (fun v => accepts aw v = false) (.inl ⟨x, hx, hxb⟩) with ⟨as, has, hb⟩ | hr
          · refine .inr ⟨_, has, ?_⟩
            obtain ⟨v, hv, hvb⟩ := hb.zip_left ws a0 aw hm
            have hpart := tagWants_part hwg aw (List.of_mem_zip hm).2
            rw [accepts_part hpart] at hvb
            have := hvb rfl
            simp only [hread, hwg, Option.any_some, formOk, Bool.and_eq_false_iff, List.all_eq_false]
            exact .inr ⟨(v, aw), hv, by simpa using this⟩
          · exact .inl hr
    by_cases hg : w = .albedo ∧ g = "linear"
    · obtain ⟨rfl, rfl⟩ := hg
      rw [checkAt_gradient] at hc
      rw [simpleAt_gradient] at hn
      have hread : ∀ as, accepts .albedo (.call "linear" as) = albedoOk.gradientArgs as := by
        intro as; simp [accepts, reads, albedoOk]
      match hm : args, hpa, hc, hn, hbad, hany with
      | [a, f, t], hpa, hc, hn, hbad, _ =>
        simp only [Bool.or_eq_true, Bool.and_eq_true] at hc hn
        obtain ⟨⟨hna, hnf⟩, hnt⟩ := hn
        -- One part is said something of, at its want: its refusal, or its bad value.
        have key : ∀ e ∈ [a, f, t], ∀ ew : Want, e.plain tys = true → e.simpleAt tys ew = true →
            checkAt tys ew e = true →
            (∀ as : List Value, Both (fun x v => x = e → accepts ew v = false) [a, f, t] as →
              albedoOk.gradientArgs as = false) →
            Bad vals .albedo (.tag "linear" [a, f, t]) := by
          intro e he ew hpe hne hce hga
          rcases check_no_false_alarm tys vals henv htys hfull ew e hpe hne hce with hr | ⟨x, hx, hxb⟩
          · rcases hbad e he (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
            · obtain ⟨_, -, h⟩ := hb.left he
              exact absurd (h rfl) id
            · exact .inl hr'
          · rcases hbad e he (fun v => accepts ew v = false) (.inl ⟨x, hx, hxb⟩) with ⟨as, has, hb⟩ | hr
            · exact .inr ⟨_, has, by rw [hread]; exact hga as hb⟩
            · exact .inl hr
        have hgr : ∀ (x y z : Value), (accepts .angle x = false ∨ accepts .colour y = false ∨ accepts .colour z = false) →
            albedoOk.gradientArgs [x, y, z] = false := by
          intro x y z h
          rw [accepts_part rfl, accepts_part rfl, accepts_part rfl] at h
          simp only [partReads] at h
          simp only [albedoOk.gradientArgs, Bool.and_eq_false_iff]
          rcases h with h | h | h <;> simp [h]
        rcases hc with (hca | hcf) | hct
        · refine key a (by simp) .angle (hpa a (by simp)) hna hca fun as hb => ?_
          match as, hb with
          | [x, y, z], .cons hx (.cons _ (.cons _ .nil)) => exact hgr x y z (.inl (hx rfl))
        · refine key f (by simp) .colour (hpa f (by simp)) hnf hcf fun as hb => ?_
          match as, hb with
          | [x, y, z], .cons _ (.cons hy (.cons _ .nil)) => exact hgr x y z (.inr (.inl (hy rfl)))
        · refine key t (by simp) .colour (hpa t (by simp)) hnt hct fun as hb => ?_
          match as, hb with
          | [x, y, z], .cons _ (.cons _ (.cons hz .nil)) => exact hgr x y z (.inr (.inr (hz rfl)))
      | [], _, _, _, _, hany | [_], _, _, _, _, hany | [_, _], _, _, _, _, hany
      | _ :: _ :: _ :: _ :: _, _, _, _, _, hany =>
        rcases hany with ⟨as, has, hl⟩ | hr
        · refine .inr ⟨_, has, ?_⟩
          rw [hread]
          match as, hl with
          | [], _ | [_], _ | [_, _], _ | _ :: _ :: _ :: _ :: _, _ => simp [albedoOk.gradientArgs]
        · exact .inl hr
    · rw [checkAt_tag_other _ _ _ _ hw hg] at hc
      rw [simpleAt_tag_other _ _ _ _ hw hg] at hn
      exact type_no_false_alarm henv htys hfull hp hn hc
  | w, .record fs, hp, hn, hc => by
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp'
    by_cases hw : w = .finish
    · subst hw
      rw [checkAt_finish] at hc
      rw [simpleAt_finish] at hn
      simp only [Bool.and_eq_true, List.all_eq_true] at hn
      obtain ⟨hns, hnf⟩ := hn
      let g := fun (p : String × Expr) => (evalAll vals p.2).map (·.map (p.1, ·))
      have hev : evalAll vals (.record fs) = (outcomesOfList (fs.map g)).map (·.map .record) := by
        simp only [evalAll]
        rw [List.attach_map_val (l := fs) (f := g)]
      have hall : ∀ p ∈ fs, (∃ kv, .ok kv ∈ g p) ∨ .refused ∈ g p := fun p hm => by
        rcases expr_either tys vals henv htys hfull p.2 (hp'.2 p hm) (expr_no_false_alarm tys vals henv htys hfull p.2 (hp'.2 p hm))
          with ⟨v, hv, -⟩ | h
        · exact .inl ⟨(p.1, v), List.mem_map.2 ⟨_, hv, rfl⟩⟩
        · exact .inr (List.mem_map.2 ⟨_, h, rfl⟩)
      -- A run with field `p0`'s value of which `P` holds, or a refusal.
      have hbad : ∀ p0 ∈ fs, ∀ P : Value → Prop, ((∃ v, .ok v ∈ evalAll vals p0.2 ∧ P v) ∨ .refused ∈ evalAll vals p0.2) →
          (∃ x, P x ∧ ∃ kvs, .ok (.record kvs) ∈ evalAll vals (.record fs) ∧ (p0.1, x) ∈ kvs) ∨
            .refused ∈ evalAll vals (.record fs) := by
        intro p0 hp0 P h0
        have h0' : (∃ kv, .ok kv ∈ g p0 ∧ P kv.2) ∨ .refused ∈ g p0 := by
          rcases h0 with ⟨v, hv, hpv⟩ | hr
          · exact .inl ⟨(p0.1, v), List.mem_map.2 ⟨_, hv, rfl⟩, hpv⟩
          · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
        rw [hev]
        rcases parts_bad g fs hall hp0 (fun kv => P kv.2) h0' with ⟨kvs, has, hb⟩ | hr
        · have hk := (outcomesOfList_ok g fs kvs has).and hb
          obtain ⟨kv, hkv, hgk, hpk⟩ := hk.left hp0
          simp only [g, List.mem_map] at hgk
          obtain ⟨o, -, ho⟩ := hgk
          cases o with
          | ok v =>
            simp only [Outcome.map_ok, Outcome.ok.injEq] at ho
            subst ho
            exact .inl ⟨v, hpk rfl, kvs, List.mem_map.2 ⟨_, has, rfl⟩, hkv⟩
          | refused | past => simp at ho
        · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
      simp only [Bool.or_eq_true, List.any_eq_true] at hc
      rcases hc with hum | ⟨p0, hp0, hsay⟩
      · -- The record names a material by a name or a string.
        rw [synth_record_ty] at hum hns
        simp only [Ty.unknownMaterial, Ty.membersAny, Ty.members, Tys.anyOf, Bool.or_false] at hum
        obtain ⟨m, hm, hnm⟩ := Fields.namesNoMaterial_mem _ hum
        simp only [Fields.toList_ofList, List.mem_map, Prod.mk.injEq] at hm
        obtain ⟨p0, hp0, hk, hmt⟩ := hm
        have hms : m.simple = true := by
          simp only [Ty.simple, Bool.and_eq_true] at hns
          exact Fields.simple_of_mem _ hns.2 (by
            rw [Fields.toList_ofList]
            exact List.mem_map.2 ⟨p0, hp0, by rw [hk, hmt]⟩)
        rcases expr_either tys vals henv htys hfull p0.2 (hp'.2 p0 hp0)
            (expr_no_false_alarm tys vals henv htys hfull p0.2 (hp'.2 p0 hp0)) with ⟨v, hv, hcv, -⟩ | hr
        · rw [hmt] at hcv
          rcases hbad p0 hp0 (fun x => (∃ n, x = .name n) ∨ ∃ s, x = .str s)
              (.inl ⟨v, hv, notMaterial_value hms hnm hcv⟩) with ⟨x, hx, kvs, hk', hkv⟩ | hr
          · rw [hk] at hkv
            exact .inr ⟨_, hk', finish_named hkv hx⟩
          · exact .inl hr
        · rcases hbad p0 hp0 (fun _ => False) (.inr hr) with ⟨_, h, -⟩ | hr'
          · exact h.elim
          · exact .inl hr'
      · -- A field is said something of.
        cases hk : finishWant p0.1 with
        | none =>
          rcases expr_either tys vals henv htys hfull p0.2 (hp'.2 p0 hp0)
              (expr_no_false_alarm tys vals henv htys hfull p0.2 (hp'.2 p0 hp0)) with ⟨v, hv, -⟩ | hr
          · rcases hbad p0 hp0 (fun _ => True) (.inl ⟨v, hv, trivial⟩) with ⟨x, -, kvs, hk', hkv⟩ | hr
            · exact .inr ⟨_, hk', finish_field_bad hkv (by simp [finishField, hk])⟩
            · exact .inl hr
          · rcases hbad p0 hp0 (fun _ => False) (.inr hr) with ⟨_, h, -⟩ | hr'
            · exact h.elim
            · exact .inl hr'
        | some fw =>
          simp only [hk] at hsay
          have hnp := hnf p0 hp0
          simp only [hk] at hnp
          rcases check_no_false_alarm tys vals henv htys hfull fw p0.2 (hp'.2 p0 hp0) hnp hsay with hr | ⟨x, hx, hxb⟩
          · rcases hbad p0 hp0 (fun _ => False) (.inr hr) with ⟨_, h, -⟩ | hr'
            · exact h.elim
            · exact .inl hr'
          · rcases hbad p0 hp0 (fun v => accepts fw v = false) (.inl ⟨x, hx, hxb⟩) with ⟨y, hy, kvs, hk', hkv⟩ | hr
            · refine .inr ⟨_, hk', finish_field_bad hkv ?_⟩
              rw [accepts_part (finishWant_part hk)] at hy
              simpa [finishField, hk] using hy
            · exact .inl hr
    · rw [checkAt_record_other _ _ _ hw] at hc
      rw [simpleAt_record_other _ _ _ hw] at hn
      exact type_no_false_alarm henv htys hfull hp hn hc
  | w, .list xs, hp, hn, hc => by
    rw [checkAt_list] at hc
    rw [simpleAt_list] at hn
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp'
    have hle : (w == .list && xs.isEmpty) = false := by simp [hp'.1]
    simp only [hle, Bool.false_eq_true, ite_false] at hc
    split at hc
    · -- More carves than a box takes: the run's list is refused for how many, or a part is refused.
      rename_i hmany
      simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at hmany
      obtain ⟨rfl, hmany⟩ := hmany
      have hall : ∀ x ∈ xs, (∃ v, .ok v ∈ evalAll vals x) ∨ .refused ∈ evalAll vals x := fun x hx => by
        rcases expr_either tys vals henv htys hfull x (hp'.2 x hx)
          (expr_no_false_alarm tys vals henv htys hfull x (hp'.2 x hx)) with ⟨v, hv, -⟩ | h
        · exact .inl ⟨v, hv⟩
        · exact .inr h
      have hev : evalAll vals (.list xs) =
          ((outcomesOfList (xs.map (evalAll vals))).map (·.map .list)) := by
        simp only [evalAll]
        rw [List.attach_map_val (l := xs) (f := evalAll vals)]
      rw [Bad, hev]
      rcases parts_any (evalAll vals) xs hall with ⟨as, has, hlen⟩ | hr
      · refine .inr ⟨_, (List.mem_map.2 ⟨_, has, rfl⟩), ?_⟩
        simp only [accepts, reads, hlen, Bool.and_eq_false_iff, decide_eq_false_iff_not]
        exact .inl (by omega)
      · exact .inl ((List.mem_map.2 ⟨_, hr, rfl⟩))
    · exact type_no_false_alarm henv htys hfull hp hn hc
  | w, .tuple xs, hp, hn, hc => by
    rw [checkAt_tuple] at hc
    rw [simpleAt_tuple] at hn
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp'
    have hev : evalAll vals (.tuple xs) = (outcomesOfList (xs.map (evalAll vals))).map (·.map .tuple) := by
      simp only [evalAll]
      rw [List.attach_map_val (l := xs) (f := evalAll vals)]
    have hall : ∀ x ∈ xs, (∃ v, .ok v ∈ evalAll vals x) ∨ .refused ∈ evalAll vals x := fun x hx => by
      rcases expr_either tys vals henv htys hfull x (hp'.2 x hx) (expr_no_false_alarm tys vals henv htys hfull x (hp'.2 x hx))
        with ⟨v, hv, -⟩ | h
      · exact .inl ⟨v, hv⟩
      · exact .inr h
    by_cases hl : w.isListed = true
    · simp only [hl, ite_true, Bool.or_eq_true, List.any_eq_true] at hc hn
      simp only [List.all_eq_true] at hn
      rcases hc with ⟨x0, hx0, hcx⟩ | hcount
      · rcases check_no_false_alarm tys vals henv htys hfull w.each x0 (hp'.2 x0 hx0) (hn x0 hx0) hcx with hr | ⟨v, hv, hvb⟩
        · rw [Bad, hev]
          rcases parts_bad (evalAll vals) xs hall hx0 (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
          · obtain ⟨_, -, h⟩ := hb.left hx0
            exact (h rfl).elim
          · exact .inl (List.mem_map.2 ⟨_, hr', rfl⟩)
        · rw [Bad, hev]
          rcases parts_bad (evalAll vals) xs hall hx0 (fun a => accepts w.each a = false) (.inl ⟨v, hv, hvb⟩)
            with ⟨as, has, hb⟩ | hr
          · obtain ⟨a, ha, hab⟩ := hb.left hx0
            exact .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, listed_bad hl (.inl ⟨a, ha, hab rfl⟩)⟩
          · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
      · rw [Bad, hev]
        rcases parts_any (evalAll vals) xs hall with ⟨as, has, hlen⟩ | hr
        · exact .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, listed_bad hl (.inr (by rw [hlen]; simpa using hcount))⟩
        · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
    · by_cases hwo : w = .outline
      · subst hwo
        simp only [hl, Bool.false_eq_true, ite_false, show (Want.outline == .outline) = true from rfl,
          ite_true] at hc hn
        rw [Bad, hev]
        -- A run of the list with each element's value of which `P` holds, or a refusal.
        have hrun : ∀ (x0 : Expr), x0 ∈ xs → ∀ (ew : Want), x0.simpleAt tys ew = true → checkAt tys ew x0 = true →
            (∀ as : List Value, as.length = xs.length → Both (fun x a => x = x0 → accepts ew a = false) xs as →
              accepts .outline (.tuple as) = false) →
            .refused ∈ (outcomesOfList (xs.map (evalAll vals))).map (·.map Value.tuple) ∨
              ∃ v, .ok v ∈ (outcomesOfList (xs.map (evalAll vals))).map (·.map Value.tuple) ∧
                accepts .outline v = false := by
          intro x0 hx0 ew hn0 hc0 hbad
          rcases check_no_false_alarm tys vals henv htys hfull ew x0 (hp'.2 x0 hx0) hn0 hc0 with hr | ⟨x, hx, hxb⟩
          · rcases parts_bad (evalAll vals) xs hall hx0 (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
            · obtain ⟨_, -, h⟩ := hb.left hx0
              exact (h rfl).elim
            · exact .inl (List.mem_map.2 ⟨_, hr', rfl⟩)
          · rcases parts_bad (evalAll vals) xs hall hx0 (fun a => accepts ew a = false) (.inl ⟨x, hx, hxb⟩)
              with ⟨as, has, hb⟩ | hr
            · exact .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, hbad as hb.length_eq hb⟩
            · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
        match hm : xs, hp', hc, hn, hall, hrun with
        | [a, b], hp', hc, hn, hall, hrun =>
          simp only [Bool.or_eq_true, Bool.and_eq_true] at hc hn
          rcases hc with hca | hcb
          · refine hrun a (by simp) .length hn.1 hca fun as hl hb => ?_
            match as, hb with
            | [x, y], .cons hx (.cons _ .nil) =>
              have := hx rfl
              simp only [accepts, reads] at this
              simp [accepts, reads, this]
          · refine hrun b (by simp) .finish hn.2 hcb fun as hl hb => ?_
            match as, hb with
            | [x, y], .cons _ (.cons hy .nil) =>
              have := hy rfl
              simp only [accepts, reads] at this
              simp [accepts, reads, this]
        | [], hp', _, _, _, _ => exact absurd rfl hp'.1
        | [_], _, _, _, hall, _ | _ :: _ :: _ :: _, _, _, _, hall, _ =>
          rcases parts_any (evalAll vals) _ hall with ⟨as, has, hlen⟩ | hr
          · refine .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, ?_⟩
            match as, hlen with
            | [_], _ | _ :: _ :: _ :: _, _ => simp [accepts, reads]
          · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
      · have hwo' : (w == .outline) = false := by simp [hwo]
        simp only [hl, hwo', Bool.false_eq_true, ite_false] at hc hn
        exact type_no_false_alarm henv htys hfull hp hn hc
  | _, .int, hp, hn, hc | _, .num _, hp, hn, hc | _, .str _, hp, hn, hc | _, .bool, hp, hn, hc
  | _, .hex, hp, hn, hc | _, .field _ _, hp, hn, hc | _, .index _ _, hp, hn, hc
  | _, .call _ _, hp, hn, hc | _, .unary _ _, hp, hn, hc | _, .binary _ _ _, hp, hn, hc
  | _, .entry _ _, hp, hn, hc | _, .slotAt _, hp, hn, hc | _, .text _, hp, hn, hc => by
    rw [checkAt_other _ _ _ rfl] at hc
    rw [simpleAt_other _ _ _ rfl] at hn
    exact type_no_false_alarm henv htys hfull hp hn hc
termination_by _ e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ xs›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | (subst hm; simp at *; omega)
    | (subst hm; simp at he; rcases he with rfl | rfl | rfl <;> simp <;> omega)

end Fairlight
