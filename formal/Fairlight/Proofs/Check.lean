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
    (Expr.list xs).sureAt env w = if w == .list && xs.isEmpty then true else (synth env (.list xs)).1.sure w := by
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
  by_cases h2 : n = "window"
  · simp [h2] at h
  by_cases h3 : n = "pressed" ∨ n = "hovered"
  · simp only [beq_iff_eq, h1, h2, ite_false, Bool.or_eq_true] at h ⊢
    rw [ite_eq_left h3] at h
    simp at h
  · simp only [beq_iff_eq, h1, h2, ite_false, Bool.or_eq_true]
    rw [ite_eq_right h3]

/-! ## T1 -/

/-- An expression `check` types is read where its type is. -/
theorem type_sound {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) {w : Want}
    {e : Expr} (hp : e.plain tys = true) (hc : typeSays tys w e = false) (hu : (synth tys e).1.sure w = true) :
    ∀ o ∈ evalAll tys vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true := by
  obtain ⟨h2, hs⟩ := typeSays_false hc
  exact prop_sound tys vals henv htys e hp h2 w hu hs

/-- Of a form's arguments, each of a type its place's want is sure of and
lets through, the values a run makes read as the form's reader reads them. -/
theorem form_reads {tys : List (String × Ty)} {ws : List Want} {args : List Expr} {as : List Value}
    (hws : ∀ aw ∈ ws, aw.part = true)
    (hargs : ∀ p ∈ args.zip ws, satisfies p.2 (synth tys p.1).1 = true ∧ (synth tys p.1).1.sure p.2 = true)
    (hb : Both (fun a x => conforms x (synth tys a).1 = true) args as) :
    ∀ q ∈ (as.map Value.widened).zip ws, partReads q.2 q.1 = true := by
  intro q hq
  rw [List.zip_map_left, List.mem_map] at hq
  obtain ⟨⟨x, aw⟩, hm, rfl⟩ := hq
  obtain ⟨a, ha, hc⟩ := hb.zip_right ws (x, aw) hm
  obtain ⟨hs, hu⟩ := hargs _ ha
  have := satisfies_sound aw _ hu hs x hc
  rw [accepts_part (hws aw (List.of_mem_zip ha).2)] at this
  exact this

/-- A type the check pass lets through where a whole number is wanted, and
is sure of there: a whole number, or a union of such. -/
def Ty.intOk (t : Ty) : Prop := satisfies .int t = true ∧ t.sure .int = true

theorem intOk_cases {t : Ty} (h : t.intOk) : t = .int ∨ ∃ ts, t = .either ts ∧ ∀ m ∈ ts.toList, m.intOk := by
  obtain ⟨hs, hu⟩ := h
  cases t with
  | int => exact .inl rfl
  | either ts =>
    refine .inr ⟨ts, rfl, fun m hm => ⟨?_, Tys.sure_of_mem ts hu hm⟩⟩
    rw [satisfies, satisfiesAll_eq, List.all_eq_true] at hs
    exact hs m hm
  | num u => cases u <;> simp_all [satisfies, Ty.sure]
  | lit _ => simp_all [satisfies, satisfiesStr]
  | _ => simp_all [satisfies, Ty.sure]

theorem Tys.sure_of_all {w : Want} : (ts : Tys) → (∀ m ∈ ts.toList, m.sure w = true) → ts.sure w = true
  | .nil, _ => rfl
  | .cons t ts, h => by
    simp only [Tys.sure, Bool.and_eq_true]
    exact ⟨h t (by simp), Tys.sure_of_all ts fun m hm => h m (by simp [hm])⟩

theorem intOk_either {ts : Tys} (h : ∀ m ∈ ts.toList, m.intOk) : (Ty.either ts).intOk := by
  refine ⟨?_, ?_⟩
  · rw [satisfies, satisfiesAll_eq, List.all_eq_true]; exact fun m hm => (h m hm).1
  · simp only [Ty.sure]
    exact Tys.sure_of_all ts fun m hm => (h m hm).2

/-- Of a well-formed type a whole number is wanted as: no string. -/
theorem intOk_text : (t : Ty) → t.wf = true → t.intOk → t.isText = false
  | .either ts, hw, h => by
    obtain ⟨hne, hall⟩ := (Ty.wf_either ts).1 hw
    obtain ⟨m, hmem⟩ := List.exists_mem_of_ne_nil _ hne
    have hm : m.intOk := by
      rcases intOk_cases h with h' | ⟨us, he, hus⟩
      · cases h'
      · cases he; exact hus m hmem
    have := Tys.sizeOf_lt_of_mem ts hmem
    have hmt := intOk_text m (hall m hmem) hm
    simp only [Ty.isText, Tys.allText_eq, List.all_eq_false]
    exact ⟨m, hmem, by simp [hmt]⟩
  | .int, _, _ => rfl
  | .str, _, h | .lit _, _, h | .num _, _, h | .bool, _, h | .colour, _, h | .finish, _, h | .range, _, h
  | .list _, _, h | .tuple _, _, h | .record _, _, h | .ident _, _, h | .word, _, h | .tagged _ _, _, h
  | .material, _, h | .unknown, _, h => by
    rcases intOk_cases h with h' | ⟨_, h', _⟩ <;> cases h'
termination_by t => sizeOf t
decreasing_by all_goals (simp_wf; omega)

theorem intOk_members {t : Ty} (h : t.intOk) : ∀ m ∈ t.members.toList, m.intOk := by
  rcases intOk_cases h with rfl | ⟨ts, rfl, hm⟩
  · intro m hm; simp [Ty.members] at hm; subst hm; exact h
  · exact hm

/-- A join of types a whole number is wanted as, well-formed, is one too. -/
theorem intOk_join {a b : Ty} (hwa : a.wf = true) (hwb : b.wf = true) (ha : a.intOk) (hb : b.intOk) :
    (a.join b).intOk := by
  have hta := intOk_text a hwa ha
  have hu : ∀ m ∈ (a.union b).toList, m.intOk := fun m hm => by
    rcases (Tys.mem_addAll m _ _).1 hm with hm | hm
    · exact intOk_members ha m hm
    · exact intOk_members hb m hm
  have hrest : (a.joinRest b).intOk := by
    unfold Ty.joinRest
    rw [ite_eq_right (by simp [hta])]
    split
    · exact intOk_either hu
    · rename_i h
      rcases intOk_cases ha with rfl | ⟨_, rfl, _⟩ <;> rcases intOk_cases hb with rfl | ⟨_, rfl, _⟩ <;>
        simp [Ty.isAnything] at h
  rw [Ty.join.eq_def]
  split
  · exact ha
  · rcases intOk_cases ha with rfl | ⟨ts, rfl, _⟩ <;> rcases intOk_cases hb with rfl | ⟨us, rfl, _⟩
    · simp_all
    all_goals (split <;> first | exact hrest | simp_all)

/-- A whole number held as a type a whole number is wanted as is whole. -/
theorem held_int : (t : Ty) → t.intOk → heldAs .int t = .int
  | .either ts, h => by
    have hm : ∀ m ∈ ts.toList, m.intOk := by
      rcases intOk_cases h with h' | ⟨us, he, hus⟩
      · cases h'
      · cases he; exact hus
    rw [heldAs.eq_def]
    simp only [Value.holdsInt, Bool.not_true, Bool.false_eq_true, ite_false]
    split
    · rfl
    · cases hw : heldAsAny .int ts (.either ts) with
      | none => rfl
      | some w =>
        obtain ⟨m, hmem, rfl⟩ := heldAsAny_eq .int _ ts w hw
        have := Tys.sizeOf_lt_of_mem ts hmem
        simpa using held_int m (hm m hmem)
  | .int, _ => by simp [heldAs, Value.holdsInt]
  | .str, h | .lit _, h | .num _, h | .bool, h | .colour, h | .finish, h | .range, h
  | .list _, h | .tuple _, h | .record _, h | .ident _, h | .word, h | .tagged _ _, h
  | .material, h | .unknown, h => by
    rcases intOk_cases h with h' | ⟨_, h', _⟩ <;> cases h'
termination_by t => sizeOf t
decreasing_by all_goals (simp_wf; omega)

/-- An expression the check pass says nothing of where a whole number or an
id is wanted, and is sure of, is of a type `P` says of: `P` said of every
type the check pass lets through there and is sure of, and of a join of two
well-formed ones it says of. -/
theorem quiet_of (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (w : Want) (hw : w = .int ∨ w = .ident) (P : Ty → Prop)
    (hP : ∀ t, satisfies w t = true → t.sure w = true → P t)
    (hj : ∀ a b : Ty, a.wf = true → b.wf = true → P a → P b → P (a.join b)) :
    (e : Expr) → e.plain tys = true → checkAt tys w e = false → e.sureAt tys w = true → P (synth tys e).1
  | .cond c a b, hp, hc, hu => by
    rw [checkAt_cond] at hc
    rw [sureAt_cond] at hu
    simp only [Bool.or_eq_false_iff] at hc
    simp only [Bool.and_eq_true] at hu
    have hpa : a.plain tys = true := by simp only [Expr.plain, Bool.and_eq_true] at hp; exact hp.1.1.2
    have hpb : b.plain tys = true := by simp only [Expr.plain, Bool.and_eq_true] at hp; exact hp.1.2
    simp only [synth]
    exact hj _ _ (synth_wf tys htys a hpa) (synth_wf tys htys b hpb)
      (quiet_of tys htys w hw P hP hj a hpa hc.1.2 hu.1) (quiet_of tys htys w hw P hP hj b hpb hc.2 hu.2)
  | .var n, _, hc, hu => by
    rw [checkAt_var] at hc
    rw [sureAt_var] at hu
    rcases hw with rfl | rfl <;> exact hP _ (typeSays_false hc).2 hu
  | .tag g args, _, hc, hu => by
    have hw' : ¬(w = .profile ∨ w = .motion ∨ w = .travel) := by rcases hw with rfl | rfl <;> simp
    have hg : ¬(w = .albedo ∧ g = "linear") := by rcases hw with rfl | rfl <;> simp
    rw [checkAt_tag_other _ _ _ _ hw' hg] at hc
    rw [sureAt_tag_other _ _ _ _ hw' hg] at hu
    exact hP _ (typeSays_false hc).2 hu
  | .record fs, _, hc, hu => by
    rw [checkAt_record_other _ _ _ (by rcases hw with rfl | rfl <;> simp)] at hc
    rw [sureAt_record_other _ _ _ (by rcases hw with rfl | rfl <;> simp)] at hu
    exact hP _ (typeSays_false hc).2 hu
  | .tuple xs, _, hc, hu => by
    rw [checkAt_tuple] at hc
    rw [sureAt_tuple] at hu
    rcases hw with rfl | rfl
    · simp only [Want.isListed, Bool.false_eq_true, ite_false, show (Want.int == .outline) = false from rfl] at hc hu
      exact hP _ (typeSays_false hc).2 hu
    · simp only [Want.isListed, Bool.false_eq_true, ite_false, show (Want.ident == .outline) = false from rfl] at hc hu
      exact hP _ (typeSays_false hc).2 hu
  | .list xs, _, hc, hu => by
    rw [checkAt_list] at hc
    rw [sureAt_list] at hu
    rcases hw with rfl | rfl
    · simp only [show (Want.int == .list) = false from rfl, show (Want.int == .carve) = false from rfl,
        Bool.false_and, Bool.false_eq_true, ite_false] at hc hu
      exact hP _ (typeSays_false hc).2 hu
    · simp only [show (Want.ident == .list) = false from rfl, show (Want.ident == .carve) = false from rfl,
        Bool.false_and, Bool.false_eq_true, ite_false] at hc hu
      exact hP _ (typeSays_false hc).2 hu
  | .int, _, hc, hu | .num _, _, hc, hu | .str _, _, hc, hu | .bool, _, hc, hu | .hex, _, hc, hu
  | .field _ _, _, hc, hu | .index _ _, _, hc, hu | .range _ _, _, hc, hu | .call _ _, _, hc, hu
  | .unary _ _, _, hc, hu | .binary _ _ _, _, hc, hu | .entry _ _, _, hc, hu | .slotAt _, _, hc, hu
  | .text _, _, hc, hu => by
    rw [checkAt_other _ _ _ rfl] at hc
    rw [sureAt_other _ _ _ rfl] at hu
    exact hP _ (typeSays_false hc).2 hu

/-- An expression the check pass says nothing of where a whole number is
wanted, and is sure of, is of a type a whole number is wanted as. -/
theorem int_quiet (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (e : Expr) → e.plain tys = true → checkAt tys .int e = false → e.sureAt tys .int = true →
      (synth tys e).1.intOk :=
  quiet_of tys htys .int (.inl rfl) Ty.intOk (fun _ hs hu => ⟨hs, hu⟩) fun _ _ hwa hwb ha hb => intOk_join hwa hwb ha hb

/-! ### Where an id is wanted -/

/-- A type that names an id, and is sure of it: a name, a string, or a union
of such. -/
def Ty.nameQuiet (t : Ty) : Prop := t.namesOne = true ∧ t.sure .ident = true

/-- A type the check pass lets through where an id is wanted, and is sure of
there: a name, a string, a name and a whole number, or a union of such. -/
def Ty.idQuiet (t : Ty) : Prop := satisfies .ident t = true ∧ t.sure .ident = true

theorem Tys.allNameOne_of : (ts : Tys) → (∀ m ∈ ts.toList, m.namesOne = true) → Tys.allNameOne ts = true
  | .nil, _ => rfl
  | .cons t ts, h => by
    simp only [Tys.allNameOne, Bool.and_eq_true]
    exact ⟨h t (by simp), Tys.allNameOne_of ts fun m hm => h m (by simp [hm])⟩

theorem nameQuiet_cases {t : Ty} (h : t.nameQuiet) :
    (∃ n, t = .ident n) ∨ t = .str ∨ (∃ s, t = .lit s) ∨ ∃ ts, t = .either ts ∧ ∀ m ∈ ts.toList, m.nameQuiet := by
  obtain ⟨hn, hu⟩ := h
  cases t with
  | ident n => exact .inl ⟨n, rfl⟩
  | str => exact .inr (.inl rfl)
  | lit s => exact .inr (.inr (.inl ⟨s, rfl⟩))
  | either ts =>
    exact .inr (.inr (.inr ⟨ts, rfl, fun m hm =>
      ⟨Tys.allNameOne_mem ts (by simpa [Ty.namesOne] using hn) hm, Tys.sure_of_mem ts hu hm⟩⟩))
  | num u => cases u <;> simp_all [Ty.namesOne]
  | _ => simp_all [Ty.namesOne, Ty.sure]

theorem nameQuiet_members {t : Ty} (h : t.nameQuiet) : ∀ m ∈ t.members.toList, m.nameQuiet := by
  rcases nameQuiet_cases h with ⟨n, rfl⟩ | rfl | ⟨s, rfl⟩ | ⟨ts, rfl, hm⟩
  all_goals first | exact hm | (intro m hm; simp [Ty.members] at hm; subst hm; exact h)

theorem nameQuiet_either {ts : Tys} (h : ∀ m ∈ ts.toList, m.nameQuiet) : (Ty.either ts).nameQuiet :=
  ⟨by simpa [Ty.namesOne] using Tys.allNameOne_of ts fun m hm => (h m hm).1,
    by simpa [Ty.sure] using Tys.sure_of_all ts fun m hm => (h m hm).2⟩

/-- A join of types that name an id surely names one surely. -/
theorem nameQuiet_join {a b : Ty} (ha : a.nameQuiet) (hb : b.nameQuiet) : (a.join b).nameQuiet := by
  have hu : ∀ m ∈ (a.union b).toList, m.nameQuiet := fun m hm => by
    rcases (Tys.mem_addAll m _ _).1 hm with hm | hm
    · exact nameQuiet_members ha m hm
    · exact nameQuiet_members hb m hm
  have hany : ∀ t : Ty, t.nameQuiet → t.isAnything = false := fun t h => by
    rcases nameQuiet_cases h with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;> rfl
  have hrest : (a.joinRest b).nameQuiet := by
    unfold Ty.joinRest
    split
    · exact ⟨rfl, rfl⟩
    · split
      · exact nameQuiet_either hu
      · rename_i h; simp [hany a ha, hany b hb] at h
  rw [Ty.join.eq_def]
  split
  · exact ha
  · rcases nameQuiet_cases ha with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;>
      rcases nameQuiet_cases hb with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;> exact hrest

theorem idQuiet_cases {t : Ty} (h : t.idQuiet) :
    t.nameQuiet ∨ (∃ n i, t = .tuple (.cons n (.cons i .nil)) ∧ n.nameQuiet ∧ i.intOk) ∨
      ∃ ts, t = .either ts ∧ ∀ m ∈ ts.toList, m.idQuiet := by
  obtain ⟨hs, hu⟩ := h
  cases t with
  | ident _ | str | lit _ => exact .inl ⟨rfl, hu⟩
  | either ts =>
    refine .inr (.inr ⟨ts, rfl, fun m hm => ⟨?_, Tys.sure_of_mem ts hu hm⟩⟩)
    rw [satisfies, satisfiesAll_eq, List.all_eq_true] at hs
    exact hs m hm
  | tuple ts =>
    match ts, hs, hu with
    | .cons n (.cons i .nil), hs, hu =>
      simp only [satisfies, Bool.and_eq_true] at hs
      simp [Ty.sure, Want.isListed, Tys.sureWith] at hu
      exact .inr (.inl ⟨n, i, rfl, ⟨hs.1, hu.1⟩, ⟨hs.2, hu.2⟩⟩)
    | .nil, hs, _ | .cons _ .nil, hs, _ | .cons _ (.cons _ (.cons _ _)), hs, _ => simp [satisfies] at hs
  | num u => cases u <;> simp_all [satisfies]
  | word | unknown => simp [Ty.sure] at hu
  | _ => simp_all [satisfies]

/-- The shapes a type an id is wanted as takes. -/
theorem idQuiet_shape {t : Ty} (h : t.idQuiet) : (t matches .ident _ | .str | .lit _ | .tuple _ | .either _) = true := by
  rcases idQuiet_cases h with hn | ⟨_, _, rfl, -, -⟩ | ⟨_, rfl, _⟩
  · rcases nameQuiet_cases hn with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;> rfl
  all_goals rfl

theorem idQuiet_of_name : (t : Ty) → t.nameQuiet → t.idQuiet
  | .either ts, h => by
    have hm : ∀ m ∈ ts.toList, m.nameQuiet := by simpa [Ty.members] using nameQuiet_members h
    refine ⟨?_, h.2⟩
    rw [satisfies, satisfiesAll_eq, List.all_eq_true]
    intro m hm'
    have := Tys.sizeOf_lt_of_mem ts hm'
    exact (idQuiet_of_name m (hm m hm')).1
  | .ident _, h => ⟨by simp [satisfies], h.2⟩
  | .str, h => ⟨by simp [satisfies], h.2⟩
  | .lit _, h => ⟨by simp [satisfies, satisfiesStr], h.2⟩
  | .num _, h | .int, h | .bool, h | .colour, h | .finish, h | .range, h | .list _, h | .tuple _, h
  | .record _, h | .word, h | .tagged _ _, h | .material, h | .unknown, h => by
    rcases nameQuiet_cases h with ⟨_, he⟩ | he | ⟨_, he⟩ | ⟨_, he, _⟩ <;> cases he
termination_by t => sizeOf t
decreasing_by simp_wf; omega

theorem idQuiet_members {t : Ty} (h : t.idQuiet) : ∀ m ∈ t.members.toList, m.idQuiet := by
  rcases idQuiet_cases h with hn | ⟨n, i, rfl, -, -⟩ | ⟨ts, rfl, hm⟩
  · exact fun m hm => idQuiet_of_name _ (nameQuiet_members hn m hm)
  · intro m hm; simp [Ty.members] at hm; subst hm; exact h
  · exact hm

theorem idQuiet_either {ts : Tys} (h : ∀ m ∈ ts.toList, m.idQuiet) : (Ty.either ts).idQuiet := by
  refine ⟨?_, ?_⟩
  · rw [satisfies, satisfiesAll_eq, List.all_eq_true]; exact fun m hm => (h m hm).1
  · simp only [Ty.sure]
    exact Tys.sure_of_all ts fun m hm => (h m hm).2

/-- A join of well-formed types an id is wanted as is one too. -/
theorem idQuiet_join {a b : Ty} (hwa : a.wf = true) (hwb : b.wf = true) (ha : a.idQuiet) (hb : b.idQuiet) :
    (a.join b).idQuiet := by
  have hu : ∀ m ∈ (a.union b).toList, m.idQuiet := fun m hm => by
    rcases (Tys.mem_addAll m _ _).1 hm with hm | hm
    · exact idQuiet_members ha m hm
    · exact idQuiet_members hb m hm
  have hany : ∀ t : Ty, t.idQuiet → t.isAnything = false := fun t h => by
    rcases idQuiet_cases h with hn | ⟨_, _, rfl, -, -⟩ | ⟨_, rfl, _⟩
    · rcases nameQuiet_cases hn with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;> rfl
    all_goals rfl
  have hrest : (a.joinRest b).idQuiet := by
    unfold Ty.joinRest
    split
    · exact ⟨by simp [satisfies], rfl⟩
    · split
      · exact idQuiet_either hu
      · rename_i h; simp [hany a ha, hany b hb] at h
  rw [Ty.join.eq_def]
  split
  · exact ha
  · rcases idQuiet_cases ha with hna | ⟨n, i, rfl, hn, hi⟩ | ⟨_, rfl, _⟩
    · rcases nameQuiet_cases hna with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;>
        rcases idQuiet_cases hb with hnb | ⟨_, _, rfl, -, -⟩ | ⟨_, rfl, _⟩ <;>
        (try rcases nameQuiet_cases hnb with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩) <;> exact hrest
    · rcases idQuiet_cases hb with hnb | ⟨n', i', rfl, hn', hi'⟩ | ⟨_, rfl, _⟩
      · rcases nameQuiet_cases hnb with ⟨_, rfl⟩ | rfl | ⟨_, rfl⟩ | ⟨_, rfl, _⟩ <;> exact hrest
      · simp only [Tys.length, beq_self_eq_true, ite_true, Tys.zipJoin]
        have hw1 := (Ty.wf_tuple_iff _).1 hwa
        have hw2 := (Ty.wf_tuple_iff _).1 hwb
        have hnq := nameQuiet_join hn hn'
        have hiq := intOk_join (hw1.2 i (by simp)) (hw2.2 i' (by simp)) hi hi'
        refine ⟨?_, ?_⟩
        · simp only [satisfies, Bool.and_eq_true]; exact ⟨hnq.1, hiq.1⟩
        · simp [Ty.sure, Want.isListed, Tys.sureWith, hnq.2, hiq.2]
      · exact hrest
    · exact hrest

theorem idOk_int {v : Value} (h : idOk v = true) (hi : v.holdsInt = true) :
    ∃ a, v = .tuple [a, .int] ∧ a.holdsInt = false := by
  unfold idOk at h
  split at h
  · simp [Value.holdsInt] at hi
  · simp [Value.holdsInt] at hi
  · exact ⟨_, rfl, by simp [Value.holdsInt]⟩
  · exact ⟨_, rfl, by simp [Value.holdsInt]⟩
  · simp at h

theorem heldAs_noInt {v : Value} (t : Ty) (h : v.holdsInt = false) : heldAs v t = v := by
  rw [heldAs.eq_def]; simp [h]

/-- An id held as a union an id is wanted as, of members each of which
holds it as an id, is an id. -/
theorem held_id_either {ts : Tys} {a : Value} (hv : idOk (.tuple [a, .int]) = true)
    (hm : ∀ m ∈ ts.toList, idOk (heldAs (.tuple [a, .int]) m) = true) :
    idOk (heldAs (.tuple [a, .int]) (.either ts)) = true := by
  have hi : (Value.tuple [a, .int]).holdsInt = true := by simp [Value.holdsInt]
  rw [heldAs.eq_def]
  simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false]
  split
  · exact hv
  · cases hw : heldAsAny (.tuple [a, .int]) ts (.either ts) with
    | none => simpa using hv
    | some w =>
      obtain ⟨m, hmem, rfl⟩ := heldAsAny_eq _ _ ts w hw
      simpa using hm m hmem

/-- An id held as a type an id is wanted as is an id: its name is held as it
is, and a whole number where a whole number is wanted is whole. -/
theorem held_id : (t : Ty) → t.idQuiet → (v : Value) → idOk v = true → idOk (heldAs v t) = true
  | .either ts, h, v, hv => by
    have hm : ∀ m ∈ ts.toList, m.idQuiet := by simpa [Ty.members] using idQuiet_members h
    cases hi : v.holdsInt
    · rw [heldAs_noInt _ hi]; exact hv
    obtain ⟨a, rfl, -⟩ := idOk_int hv hi
    exact held_id_either hv fun m hmem => by
      have := Tys.sizeOf_lt_of_mem ts hmem
      exact held_id m (hm m hmem) _ hv
  | .tuple ts, h, v, hv => by
    cases hi : v.holdsInt
    · rw [heldAs_noInt _ hi]; exact hv
    obtain ⟨a, rfl, ha⟩ := idOk_int hv hi
    rcases idQuiet_cases h with hn | ⟨n, i, he, -, hiq⟩ | ⟨_, he, _⟩
    · rcases nameQuiet_cases hn with ⟨_, he⟩ | he | ⟨_, he⟩ | ⟨_, he, _⟩ <;> cases he
    · cases he
      rw [heldAs.eq_def]
      simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false, List.length_cons, List.length_nil,
        Tys.length, beq_self_eq_true, ite_true, heldAsArgs, heldAs_noInt n ha, held_int i hiq]
      exact hv
    · cases he
  | .ident _, _, v, hv | .str, _, v, hv | .lit _, _, v, hv => by
    cases hi : v.holdsInt
    · rw [heldAs_noInt _ hi]; exact hv
    obtain ⟨a, rfl, -⟩ := idOk_int hv hi
    rw [heldAs.eq_def]; simpa [hi] using hv
  | .num _, h, _, _ | .int, h, _, _ | .bool, h, _, _ | .colour, h, _, _ | .finish, h, _, _ | .range, h, _, _
  | .list _, h, _, _ | .record _, h, _, _ | .word, h, _, _ | .tagged _ _, h, _, _ | .material, h, _, _
  | .unknown, h, _, _ => by simpa using idQuiet_shape h
termination_by t => sizeOf t
decreasing_by simp_wf; omega

/-- The check pass is sure of no type it lets through where a carve is
wanted: of a record, a list or an unknown it is never sure. -/
theorem carve_unsure : (t : Ty) → t.wf = true → satisfies .carve t = true → t.sure .carve = true → False
  | .either ts, hw, hs, hu => by
    obtain ⟨hne, hall⟩ := (Ty.wf_either ts).1 hw
    obtain ⟨m, hm⟩ := List.exists_mem_of_ne_nil _ hne
    have := Tys.sizeOf_lt_of_mem ts hm
    rw [satisfies, satisfiesAll_eq, List.all_eq_true] at hs
    exact carve_unsure m (hall m hm) (hs m hm) (Tys.sure_of_mem ts (by simpa [Ty.sure] using hu) hm)
  | .num u, _, hs, _ => by cases u <;> simp [satisfies] at hs
  | .int, _, hs, _ | .str, _, hs, _ | .bool, _, hs, _ | .colour, _, hs, _ | .finish, _, hs, _
  | .range, _, hs, _ | .tuple _, _, hs, _ | .ident _, _, hs, _ | .tagged _ _, _, hs, _
  | .material, _, hs, _ | .lit _, _, hs, _ => by simp [satisfies, satisfiesStr] at hs
  | .word, _, hs, _ => by simp [satisfies, Want.takesWord] at hs
  | .list _, _, _, hu | .record _, _, _, hu | .unknown, _, _, hu => by simp [Ty.sure] at hu
termination_by t => sizeOf t
decreasing_by simp_wf; omega

/-- Nor of an expression. -/
theorem carve_never (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (e : Expr) → e.plain tys = true → checkAt tys .carve e = false → e.sureAt tys .carve = true → False
  | .cond c a b, hp, hc, hu => by
    rw [checkAt_cond] at hc
    rw [sureAt_cond] at hu
    simp only [Bool.or_eq_false_iff] at hc
    simp only [Bool.and_eq_true] at hu
    have hpa : a.plain tys = true := by simp only [Expr.plain, Bool.and_eq_true] at hp; exact hp.1.1.2
    exact carve_never tys htys a hpa hc.1.2 hu.1
  | .var n, hp, hc, hu => by
    rw [checkAt_var] at hc
    rw [sureAt_var] at hu
    exact carve_unsure _ (synth_wf tys htys _ hp) (typeSays_false hc).2 hu
  | .tag g args, hp, hc, hu => by
    have hw' : ¬(Want.carve = .profile ∨ Want.carve = .motion ∨ Want.carve = .travel) := by simp
    have hg : ¬(Want.carve = .albedo ∧ g = "linear") := by simp
    rw [checkAt_tag_other _ _ _ _ hw' hg] at hc
    rw [sureAt_tag_other _ _ _ _ hw' hg] at hu
    exact carve_unsure _ (synth_wf tys htys _ hp) (typeSays_false hc).2 hu
  | .record fs, hp, hc, hu => by
    rw [sureAt_record_other _ _ _ (by simp)] at hu
    simp [synth, Ty.sure] at hu
  | .tuple xs, hp, hc, hu => by
    rw [sureAt_tuple] at hu
    simp [Want.isListed, synth, Ty.sure] at hu
  | .list xs, hp, hc, hu => by
    rw [sureAt_list] at hu
    simp [synth, Ty.sure] at hu
  | .int, hp, hc, hu | .num _, hp, hc, hu | .str _, hp, hc, hu | .bool, hp, hc, hu | .hex, hp, hc, hu
  | .field _ _, hp, hc, hu | .index _ _, hp, hc, hu | .range _ _, hp, hc, hu | .call _ _, hp, hc, hu
  | .unary _ _, hp, hc, hu | .binary _ _ _, hp, hc, hu | .entry _ _, hp, hc, hu | .slotAt _, hp, hc, hu
  | .text _, hp, hc, hu => by
    rw [checkAt_other _ _ _ rfl] at hc
    rw [sureAt_other _ _ _ rfl] at hu
    exact carve_unsure _ (synth_wf tys htys _ hp) (typeSays_false hc).2 hu

/-- Where a whole number, an id or a carve is not what is wanted, the
reader takes a value held as a type as it takes the value: widened, they
are one. -/
theorem accepts_heldAs {w : Want} (hw : ¬(w = .int ∨ w = .ident ∨ w = .carve)) (v : Value) (t : Ty) :
    accepts w (heldAs v t) = accepts w v := by
  cases w <;> simp_all [accepts, heldAs_widened]

/-- **T1 where a want is.** Where the check pass says nothing of a plain
expression written where `w` is wanted, and is sure of each type it holds
to a want, every run is read by the want's reader, or is refused for a
magnitude. -/
theorem check_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (w : Want) → (e : Expr) → e.plain tys = true → checkAt tys w e = false → e.sureAt tys w = true →
    ∀ o ∈ evalAll tys vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true
  | w, .cond c a b, hp, hc, hu => by
    -- What an arm makes is held as the `if`'s type, which the reader takes
    -- as it takes the arm's: widened alike, and where a whole number is
    -- wanted, the arms', and so the `if`'s, are whole.
    have hheld : ∀ v, accepts w v = true → accepts w (heldAs v (synth tys (.cond c a b)).1) = true := by
      intro v hv
      by_cases hw : w = .int ∨ w = .ident ∨ w = .carve
      · rcases hw with rfl | rfl | rfl
        · have : v = .int := by cases v <;> simp_all [accepts, reads]
          subst this
          rw [held_int _ (int_quiet tys htys _ hp hc hu)]
          exact hv
        · simp only [accepts, reads] at hv ⊢
          exact held_id _ (quiet_of tys htys .ident (.inr rfl) Ty.idQuiet (fun _ hs hu => ⟨hs, hu⟩)
            (fun _ _ hwa hwb ha hb => idQuiet_join hwa hwb ha hb) _ hp hc hu) v hv
        · exact (carve_never tys htys _ hp hc hu).elim
      · rwa [accepts_heldAs hw]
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
    simp only [evalAll, heldAll, List.mem_map] at ho
    obtain ⟨o0, ho0, rfl⟩ := ho
    simp only [List.mem_flatMap] at ho0
    obtain ⟨oc, hoc, ho⟩ := ho0
    rcases ihc oc hoc with rfl | ⟨vc, rfl, hvc⟩
    · simp at ho; subst ho; exact .inl rfl
    · have hb : tc.boolish = true := by cases tc <;> simp_all [Ty.boolish]
      obtain ⟨-, rfl⟩ := boolish_ab htc hb (holds_conforms _ _ hvc)
      simp only [Outcome.bind_ok, ite_true, List.mem_append] at ho
      have hd : ∀ o : Outcome Value, (o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true) →
          (o.map (heldAs · (synth tys (.cond c a b)).1) = .past ∨
            ∃ v, o.map (heldAs · (synth tys (.cond c a b)).1) = .ok v ∧ accepts w v = true) := by
        rintro o (rfl | ⟨v, rfl, hv⟩)
        · exact .inl rfl
        · exact .inr ⟨_, rfl, hheld v hv⟩
      rcases ho with ho | ho
      · exact hd _ (check_sound tys vals henv htys w a hpa hca hu.1 o0 ho)
      · exact hd _ (check_sound tys vals henv htys w b hpb hcb hu.2 o0 ho)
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
      have hrun : evalAll tys vals (.var n) = [.ok (boundVal n)] := by simp [evalAll, hv]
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
    have hruns : (∀ a ∈ args, (synth tys a).2 = false) → ∀ o ∈ evalAll tys vals (.tag g args), o = .past ∨
        ∃ as, o = .ok (.call g as) ∧ Both (fun a x => conforms x (synth tys a).1 = true) args as := by
      intro h2 o ho
      simp only [evalAll, List.mem_map] at ho
      obtain ⟨o', ho', rfl⟩ := ho
      rcases outcomesOfList_good (R := fun (x : {e // e ∈ args}) a => conforms a (synth tys x.1).1 = true)
        (fun x => evalAll tys vals x.1) args.attach
        (fun ⟨e, he⟩ _ o ho => (expr_sound tys vals henv htys e (hpa e he) (h2 e he) o ho).loose)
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
        have hok : formOk g ws (as.map Value.widened) = true := by
          simp only [formOk, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, ne_eq,
            List.map_eq_nil_iff, List.length_map, decide_eq_true_eq, List.all_eq_true]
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
        (R := fun (x : {p // p ∈ fs}) (q : String × Value) => q.1 = x.1.1 ∧ finishField q.1 q.2.widened = true)
        (fun x => (evalAll tys vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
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
        simp only [accepts, Value.widened_record, reads, finishReads, List.all_eq_true, List.mem_map]
        rintro _ ⟨kv, hkv, rfl⟩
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
    · exact type_sound henv htys hp hc hu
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
        (fun x => evalAll tys vals x.1) xs.attach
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
  | _, .hex, hp, hc, hu | _, .field _ _, hp, hc, hu | _, .index _ _, hp, hc, hu | _, .range _ _, hp, hc, hu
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
def Bad (tys : List (String × Ty)) (vals : List (String × Value)) (w : Want) (e : Expr) : Prop :=
  .refused ∈ evalAll tys vals e ∨ ∃ v, .ok v ∈ evalAll tys vals e ∧ accepts w v = false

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
  simp only [accepts, Value.widened_record, reads, finishReads, List.all_eq_false, List.mem_map]
  refine ⟨_, ⟨_, hm, rfl⟩, ?_⟩
  rcases hx with ⟨n, rfl⟩ | ⟨s, rfl⟩ <;> simp [finishField, finishWant, partReads]

/-- **T2 of an expression `check` types.** Where the check pass says
something of a plain expression held to a want by its type, a type with no
union, some run is refused or is refused by the reader. -/
theorem type_no_false_alarm {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) {w : Want} {e : Expr} (hp : e.plain tys = true)
    (hn : (synth tys e).1.simple = true) (hc : typeSays tys w e = true) : Bad tys vals w e := by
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

theorem synth_record_ty (tys : List (String × Ty)) (fs : List (String × Expr)) :
    (synth tys (.record fs)).1 = .record (Fields.ofList (fs.map fun p => (p.1, (synth tys p.2).1))) := by
  simp only [synth, List.map_map]
  congr 2
  exact List.attach_map_val (l := fs) (f := fun p => (p.1, (synth tys p.2).1))

/-- A record whose field the finish reader refuses: refused. -/
theorem finish_field_bad {kvs : List (String × Value)} {kv : String × Value} (hm : kv ∈ kvs)
    (h : finishField kv.1 kv.2.widened = false) : accepts .finish (.record kvs) = false := by
  simp only [accepts, Value.widened_record, reads, finishReads, List.all_eq_false, List.mem_map]
  exact ⟨_, ⟨kv, hm, rfl⟩, by simpa using h⟩

/-- **T2 where a want is.** Where the check pass says something of a plain
expression written where `w` is wanted, and each type it holds to a want
has no union, some run is refused, or makes a value the reader refuses. -/
theorem check_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (w : Want) → (e : Expr) → e.plain tys = true → e.simpleAt tys w = true → checkAt tys w e = true →
    Bad tys vals w e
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
          · exact .inl (refused_heldAll _ (flatMap_ok hvc (by simp [h])))
          · exact .inr ⟨_, ok_heldAll _ (flatMap_ok hvc (by simp [hv])), accepts_widens (widens_heldAs v _) hbad⟩
        · rcases check_no_false_alarm tys vals henv htys hfull w b hpb hn.2 hcb with h | ⟨v, hv, hbad⟩
          · exact .inl (refused_heldAll _ (flatMap_ok hvc (by simp [h])))
          · exact .inr ⟨_, ok_heldAll _ (flatMap_ok hvc (by simp [hv])), accepts_widens (widens_heldAs v _) hbad⟩
      · exact .inl (refused_heldAll _ (flatMap_ok hvc (by cases vc <;> simp_all)))
    · exact .inl (refused_heldAll _ (refused_flatMap (expr_no_false_alarm tys vals henv htys hfull c hpc (by simp [hsc, hrc]))))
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
      have hrun : .ok (boundVal n) ∈ evalAll tys vals (.var n) := by simp [evalAll, hv]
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
    have hall : ∀ a ∈ args, (∃ v, .ok v ∈ evalAll tys vals a) ∨ .refused ∈ evalAll tys vals a := fun a ha => by
      rcases expr_either tys vals henv htys hfull a (hpa a ha) (expr_no_false_alarm tys vals henv htys hfull a (hpa a ha))
        with ⟨v, hv, -⟩ | h
      · exact .inl ⟨v, hv⟩
      · exact .inr h
    have hev : evalAll tys vals (.tag g args) = (outcomesOfList (args.map (evalAll tys vals))).map (·.map (.call g)) := by
      simp only [evalAll]
      rw [List.attach_map_val (l := args) (f := evalAll tys vals)]
    -- Any run of the arguments, and one with a part's bad value or refusal.
    have hany : (∃ as, .ok (.call g as) ∈ evalAll tys vals (.tag g args) ∧ as.length = args.length) ∨
        .refused ∈ evalAll tys vals (.tag g args) := by
      rw [hev]
      rcases parts_any (evalAll tys vals) args hall with ⟨as, has, hl⟩ | hr
      · exact .inl ⟨as, List.mem_map.2 ⟨_, has, rfl⟩, hl⟩
      · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
    have hbad : ∀ a0 ∈ args, ∀ P : Value → Prop, ((∃ v, .ok v ∈ evalAll tys vals a0 ∧ P v) ∨ .refused ∈ evalAll tys vals a0) →
        (∃ as, .ok (.call g as) ∈ evalAll tys vals (.tag g args) ∧ Both (fun x a => x = a0 → P a) args as) ∨
          .refused ∈ evalAll tys vals (.tag g args) := by
      intro a0 ha0 P h0
      rw [hev]
      rcases parts_bad (evalAll tys vals) args hall ha0 P h0 with ⟨as, has, hb⟩ | hr
      · exact .inl ⟨as, List.mem_map.2 ⟨_, has, rfl⟩, hb⟩
      · exact .inr (List.mem_map.2 ⟨_, hr, rfl⟩)
    by_cases hw : w = .profile ∨ w = .motion ∨ w = .travel
    · rw [checkAt_form _ _ hw] at hc
      rw [simpleAt_form _ _ hw] at hn
      have hread : ∀ as, accepts w (.call g as) = (tagWants w g).any (formOk g · (as.map Value.widened)) := by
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
                 List.isEmpty_iff, List.length_map, hl]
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
            refine .inr ⟨(v.widened, aw), ?_, by simpa using this⟩
            rw [List.zip_map_left]
            exact List.mem_map.2 ⟨_, hv, rfl⟩
          · exact .inl hr
    by_cases hg : w = .albedo ∧ g = "linear"
    · obtain ⟨rfl, rfl⟩ := hg
      rw [checkAt_gradient] at hc
      rw [simpleAt_gradient] at hn
      have hread : ∀ as, accepts .albedo (.call "linear" as) = albedoOk.gradientArgs (as.map Value.widened) := by
        intro as; simp [accepts, reads, albedoOk]
      match hm : args, hpa, hc, hn, hbad, hany with
      | [a, f, t], hpa, hc, hn, hbad, _ =>
        simp only [Bool.or_eq_true, Bool.and_eq_true] at hc hn
        obtain ⟨⟨hna, hnf⟩, hnt⟩ := hn
        -- One part is said something of, at its want: its refusal, or its bad value.
        have key : ∀ e ∈ [a, f, t], ∀ ew : Want, e.plain tys = true → e.simpleAt tys ew = true →
            checkAt tys ew e = true →
            (∀ as : List Value, Both (fun x v => x = e → accepts ew v = false) [a, f, t] as →
              albedoOk.gradientArgs (as.map Value.widened) = false) →
            Bad tys vals .albedo (.tag "linear" [a, f, t]) := by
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
            albedoOk.gradientArgs ([x, y, z].map Value.widened) = false := by
          intro x y z h
          rw [accepts_part rfl, accepts_part rfl, accepts_part rfl] at h
          simp only [partReads] at h
          simp only [List.map_cons, List.map_nil, albedoOk.gradientArgs, Bool.and_eq_false_iff]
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
      let g := fun (p : String × Expr) => (evalAll tys vals p.2).map (·.map (p.1, ·))
      have hev : evalAll tys vals (.record fs) = (outcomesOfList (fs.map g)).map (·.map .record) := by
        simp only [evalAll]
        rw [List.attach_map_val (l := fs) (f := g)]
      have hall : ∀ p ∈ fs, (∃ kv, .ok kv ∈ g p) ∨ .refused ∈ g p := fun p hm => by
        rcases expr_either tys vals henv htys hfull p.2 (hp'.2 p hm) (expr_no_false_alarm tys vals henv htys hfull p.2 (hp'.2 p hm))
          with ⟨v, hv, -⟩ | h
        · exact .inl ⟨(p.1, v), List.mem_map.2 ⟨_, hv, rfl⟩⟩
        · exact .inr (List.mem_map.2 ⟨_, h, rfl⟩)
      -- A run with field `p0`'s value of which `P` holds, or a refusal.
      have hbad : ∀ p0 ∈ fs, ∀ P : Value → Prop, ((∃ v, .ok v ∈ evalAll tys vals p0.2 ∧ P v) ∨ .refused ∈ evalAll tys vals p0.2) →
          (∃ x, P x ∧ ∃ kvs, .ok (.record kvs) ∈ evalAll tys vals (.record fs) ∧ (p0.1, x) ∈ kvs) ∨
            .refused ∈ evalAll tys vals (.record fs) := by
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
      have hall : ∀ x ∈ xs, (∃ v, .ok v ∈ evalAll tys vals x) ∨ .refused ∈ evalAll tys vals x := fun x hx => by
        rcases expr_either tys vals henv htys hfull x (hp'.2 x hx)
          (expr_no_false_alarm tys vals henv htys hfull x (hp'.2 x hx)) with ⟨v, hv, -⟩ | h
        · exact .inl ⟨v, hv⟩
        · exact .inr h
      have hev : evalAll tys vals (.list xs) =
          heldAll (synth tys (.list xs)).1 ((outcomesOfList (xs.map (evalAll tys vals))).map (·.map .list)) := by
        simp only [evalAll]
        rw [List.attach_map_val (l := xs) (f := evalAll tys vals)]
      rw [Bad, hev]
      rcases parts_any (evalAll tys vals) xs hall with ⟨as, has, hlen⟩ | hr
      · refine .inr ⟨_, ok_heldAll _ (List.mem_map.2 ⟨_, has, rfl⟩), accepts_widens (widens_heldAs _ _) ?_⟩
        simp only [accepts, reads, hlen, Bool.and_eq_false_iff, decide_eq_false_iff_not]
        exact .inl (by omega)
      · exact .inl (refused_heldAll _ (List.mem_map.2 ⟨_, hr, rfl⟩))
    · exact type_no_false_alarm henv htys hfull hp hn hc
  | w, .tuple xs, hp, hn, hc => by
    rw [checkAt_tuple] at hc
    rw [simpleAt_tuple] at hn
    have hp' := hp
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp'
    have hev : evalAll tys vals (.tuple xs) = (outcomesOfList (xs.map (evalAll tys vals))).map (·.map .tuple) := by
      simp only [evalAll]
      rw [List.attach_map_val (l := xs) (f := evalAll tys vals)]
    have hall : ∀ x ∈ xs, (∃ v, .ok v ∈ evalAll tys vals x) ∨ .refused ∈ evalAll tys vals x := fun x hx => by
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
          rcases parts_bad (evalAll tys vals) xs hall hx0 (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
          · obtain ⟨_, -, h⟩ := hb.left hx0
            exact (h rfl).elim
          · exact .inl (List.mem_map.2 ⟨_, hr', rfl⟩)
        · rw [Bad, hev]
          rcases parts_bad (evalAll tys vals) xs hall hx0 (fun a => accepts w.each a = false) (.inl ⟨v, hv, hvb⟩)
            with ⟨as, has, hb⟩ | hr
          · obtain ⟨a, ha, hab⟩ := hb.left hx0
            exact .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, listed_bad hl (.inl ⟨a, ha, hab rfl⟩)⟩
          · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
      · rw [Bad, hev]
        rcases parts_any (evalAll tys vals) xs hall with ⟨as, has, hlen⟩ | hr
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
            .refused ∈ (outcomesOfList (xs.map (evalAll tys vals))).map (·.map Value.tuple) ∨
              ∃ v, .ok v ∈ (outcomesOfList (xs.map (evalAll tys vals))).map (·.map Value.tuple) ∧
                accepts .outline v = false := by
          intro x0 hx0 ew hn0 hc0 hbad
          rcases check_no_false_alarm tys vals henv htys hfull ew x0 (hp'.2 x0 hx0) hn0 hc0 with hr | ⟨x, hx, hxb⟩
          · rcases parts_bad (evalAll tys vals) xs hall hx0 (fun _ => False) (.inr hr) with ⟨as, -, hb⟩ | hr'
            · obtain ⟨_, -, h⟩ := hb.left hx0
              exact (h rfl).elim
            · exact .inl (List.mem_map.2 ⟨_, hr', rfl⟩)
          · rcases parts_bad (evalAll tys vals) xs hall hx0 (fun a => accepts ew a = false) (.inl ⟨x, hx, hxb⟩)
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
          rcases parts_any (evalAll tys vals) _ hall with ⟨as, has, hlen⟩ | hr
          · refine .inr ⟨_, List.mem_map.2 ⟨_, has, rfl⟩, ?_⟩
            match as, hlen with
            | [_], _ | _ :: _ :: _ :: _, _ => simp [accepts, reads]
          · exact .inl (List.mem_map.2 ⟨_, hr, rfl⟩)
      · have hwo' : (w == .outline) = false := by simp [hwo]
        simp only [hl, hwo', Bool.false_eq_true, ite_false] at hc hn
        exact type_no_false_alarm henv htys hfull hp hn hc
  | _, .int, hp, hn, hc | _, .num _, hp, hn, hc | _, .str _, hp, hn, hc | _, .bool, hp, hn, hc
  | _, .hex, hp, hn, hc | _, .field _ _, hp, hn, hc | _, .index _ _, hp, hn, hc | _, .range _ _, hp, hn, hc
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
