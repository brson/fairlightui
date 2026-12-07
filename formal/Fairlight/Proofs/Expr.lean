import Fairlight.Expr
import Fairlight.Proofs.Binary
import Fairlight.Proofs.Held
import Fairlight.Proofs.Wf

/-!
# An expression the check pass types, the evaluator evaluates to its type

T1 and T2 of an expression, its names holding values as bindings of their
types do (`Holds`, by `holds`), so that none typed a bare number holds a
whole number:

- where the check pass says nothing, every run of the evaluator gives a
  value of the type the check pass gave the whole, as a binding of it holds
  it, or is refused for a magnitude, which no type says: an index past the
  end, a whole number past an `i64` (`expr_sound`). What an `if`, an index,
  a field and a call make is of their type once held as it (`held_good`),
  which the types' being well-formed lets it be (`synth_wf`);
- where it says something, some run is refused for what a value is
  (`expr_no_false_alarm`, in `Proofs/ExprAlarm.lean`), every list the names
  hold having an element.

"Every run": the model does not know whether a boolean is true or how big
a number is, so `evalAll` has both arms of every `if`, both ways of every
`and` and `or`, and every element of a list indexed.

The expressions are the plain ones (`Expr.plain`): where the parts of a
construct are said nothing of, they are of the types its rule is sure of. An
operand is a number of a known unit, a whole number or true or false; what
is indexed, what an index is, what a field is asked of and a range's ends
are neither unknown nor one of several; a record names each field
once, as the parser holds it to; and a list has an element, the empty one
being unknown elements. A function's arguments, but `format`'s, are
settled. A slot is named by a string of one known text, or by what is no
string; and no hole of a string is a word no binding has, which the check
pass says as a likely misspelling though it runs. Where a part
is said something of, the construct around it may be anything: the part's
refusal is the whole's.

A function's rules are the most of any construct's: which arguments are
numbers, which one quantity, which a bare fraction, which whole, how many,
and when the answer is whole. `mixed_eq` is what they come to: of values of
their types, the evaluator's units disagree just when the check pass's do,
since a unit of a quantity is bare just when the quantity is.

What it leaves out is the lenient: a part unknown, of a number of unknown
unit, or one of several types, of which the check pass lets through what
could be right, by design.
-/

namespace Fairlight

/-! ## Outcomes -/

namespace Outcome

@[simp] theorem bind_ok (a : α) (f : α → List (Outcome β)) : (Outcome.ok a).bind f = f a := rfl
@[simp] theorem bind_refused (f : α → List (Outcome β)) : (Outcome.refused).bind f = [.refused] := rfl
@[simp] theorem bind_past (f : α → List (Outcome β)) : (Outcome.past).bind f = [.past] := rfl
@[simp] theorem map_ok (f : α → β) (a : α) : (Outcome.ok a).map f = .ok (f a) := rfl
@[simp] theorem map_refused (f : α → β) : (Outcome.refused).map f = .refused := rfl
@[simp] theorem map_past (f : α → β) : (Outcome.past).map f = .past := rfl
@[simp] theorem ofOption_some (a : α) : Outcome.ofOption (some a) = .ok a := rfl
@[simp] theorem ofOption_none : Outcome.ofOption (none : Option α) = .refused := rfl

theorem map_eq_refused {f : α → β} : {o : Outcome α} → o.map f = .refused → o = .refused
  | .refused, _ => rfl

end Outcome

/-- Each of one list related to the one of another in its place. -/
inductive Both (R : β → α → Prop) : List β → List α → Prop
  | nil : Both R [] []
  | cons {x a xs as} : R x a → Both R xs as → Both R (x :: xs) (a :: as)

theorem Both.length_eq {R : β → α → Prop} : Both R xs as → as.length = xs.length
  | .nil => rfl
  | .cons _ h => by simp [h.length_eq]

theorem Both.right {R : β → α → Prop} : Both R xs as → a ∈ as → ∃ x ∈ xs, R x a
  | .cons hr h, ha => by
    simp only [List.mem_cons] at ha
    rcases ha with rfl | ha
    · exact ⟨_, List.mem_cons_self, hr⟩
    · obtain ⟨x, hx, r⟩ := h.right ha
      exact ⟨x, List.mem_cons_of_mem _ hx, r⟩

theorem Both.left {R : β → α → Prop} : Both R xs as → x ∈ xs → ∃ a ∈ as, R x a
  | .cons hr h, hx => by
    simp only [List.mem_cons] at hx
    rcases hx with rfl | hx
    · exact ⟨_, List.mem_cons_self, hr⟩
    · obtain ⟨a, ha, r⟩ := h.left hx
      exact ⟨a, List.mem_cons_of_mem _ ha, r⟩

theorem Both.get? {R : β → α → Prop} : Both R xs as → ∀ {i : Nat} {x : β}, xs[i]? = some x →
    ∃ a, as[i]? = some a ∧ R x a
  | .nil, _, _, h => by simp at h
  | .cons r _, 0, _, h => by simp only [List.getElem?_cons_zero, Option.some.injEq] at h; subst h; exact ⟨_, rfl, r⟩
  | .cons _ b, _ + 1, _, h => by simpa using b.get? (by simpa using h)

theorem Both.map_eq {R : β → α → Prop} {f : α → γ} {g : β → γ} (hfg : ∀ x a, R x a → f a = g x) :
    Both R xs as → as.map f = xs.map g
  | .nil => rfl
  | .cons hr h => by simp [hfg _ _ hr, h.map_eq hfg]

/-- An outcome made of parts, each a value related to its part or past, is
past or the values, each related to its part. -/
theorem outcomesOfList_good {R : β → α → Prop} (g : β → List (Outcome α)) : (xs : List β) →
    (∀ x ∈ xs, ∀ o ∈ g x, o = .past ∨ ∃ a, o = .ok a ∧ R x a) →
    ∀ o ∈ outcomesOfList (xs.map g), o = .past ∨ ∃ as, o = .ok as ∧ Both R xs as
  | [], _, o, ho => by
    simp only [List.map_nil, outcomesOfList, List.mem_singleton] at ho
    exact .inr ⟨[], ho, .nil⟩
  | x :: xs, h, o, ho => by
    simp only [List.map_cons, outcomesOfList, List.mem_flatMap] at ho
    obtain ⟨o1, h1, ho⟩ := ho
    rcases h x List.mem_cons_self o1 h1 with rfl | ⟨a, rfl, ha⟩
    · simp only [Outcome.bind_past, List.mem_singleton] at ho
      exact .inl ho
    · simp only [Outcome.bind_ok, List.mem_map] at ho
      obtain ⟨o2, h2, rfl⟩ := ho
      rcases outcomesOfList_good g xs (fun y hy => h y (List.mem_cons_of_mem _ hy)) o2 h2 with
        rfl | ⟨as, rfl, has⟩
      · exact .inl rfl
      · exact .inr ⟨a :: as, rfl, .cons ha has⟩

/-- Parts each with a value make a whole with the values. -/
theorem outcomesOfList_some {R : β → α → Prop} (g : β → List (Outcome α)) : (xs : List β) →
    (∀ x ∈ xs, ∃ a, .ok a ∈ g x ∧ R x a) → ∃ as, .ok as ∈ outcomesOfList (xs.map g) ∧ Both R xs as
  | [], _ => ⟨[], by simp [outcomesOfList], .nil⟩
  | x :: xs, h => by
    obtain ⟨a, ha, r⟩ := h x List.mem_cons_self
    obtain ⟨as, has, b⟩ := outcomesOfList_some g xs fun y hy => h y (List.mem_cons_of_mem _ hy)
    refine ⟨a :: as, ?_, .cons r b⟩
    simp only [List.map_cons, outcomesOfList, List.mem_flatMap]
    exact ⟨.ok a, ha, by simpa using ⟨.ok as, has, rfl⟩⟩

/-- Parts each with a value or a refusal, one with a refusal, make a whole
refused. -/
theorem outcomesOfList_refused (g : β → List (Outcome α)) : (xs : List β) →
    (∀ x ∈ xs, (∃ a, .ok a ∈ g x) ∨ .refused ∈ g x) → (∃ x ∈ xs, .refused ∈ g x) →
    .refused ∈ outcomesOfList (xs.map g)
  | [], _, ⟨_, hx, _⟩ => by simp at hx
  | x :: xs, h, ⟨y, hy, hr⟩ => by
    simp only [List.map_cons, outcomesOfList, List.mem_flatMap]
    by_cases hx : .refused ∈ g x
    · exact ⟨.refused, hx, by simp⟩
    · obtain ⟨a, ha⟩ := (h x List.mem_cons_self).resolve_right hx
      simp only [List.mem_cons] at hy
      rcases hy with rfl | hy
      · exact absurd hr hx
      · have := outcomesOfList_refused g xs (fun z hz => h z (List.mem_cons_of_mem _ hz)) ⟨y, hy, hr⟩
        exact ⟨.ok a, ha, by simpa using ⟨.refused, this, rfl⟩⟩

/-! ## The fragment -/

/-- A number of a known unit, a whole number, or true or false. -/
def Ty.ab (t : Ty) : Bool := t.arith || t == .bool

/-- Neither unknown, nor one of several, nor a number of unknown unit: a
type of whose values the rules the check pass is sure of answer alike. -/
def Ty.settled : Ty → Bool
  | .unknown | .either _ | .num .unknown => false
  | _ => true

/-- A record type naming each field once, or no record type. -/
def Ty.distinct : Ty → Bool
  | .record fs => decide (fs.toList.map Prod.fst).Nodup
  | _ => true

/-- What the theorems ask of a call's arguments: of `format`, anything; of
the rest, settled, and no count a bare number. -/
def callOk (f : String) (tys : List Ty) : Bool :=
  f == "format" || tys.all Ty.settled

/-- The expressions the theorems are of: see the module's doc. -/
def Expr.plain (env : List (String × Ty)) : Expr → Bool
  | .int | .num _ | .str _ | .bool | .hex | .var _ => true
  | .list es | .tuple es => !es.isEmpty && es.attach.all fun ⟨e, _⟩ => e.plain env
  | .record fs => decide (fs.map Prod.fst).Nodup && fs.attach.all fun ⟨p, _⟩ => p.2.plain env
  | .field e _ =>
    let (t, r) := synth env e
    e.plain env && (r || t.settled && t.distinct)
  | .index e i =>
    let (te, re) := synth env e
    let (ti, ri) := synth env i
    e.plain env && i.plain env && (re || ri || te.settled && ti.settled)
  | .range a b =>
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    a.plain env && b.plain env && (ra || rb || ta.settled && tb.settled)
  | .tag _ args => args.attach.all fun ⟨e, _⟩ => e.plain env
  | .call f args =>
    let rs := args.attach.map fun ⟨e, _⟩ => synth env e
    (args.attach.all fun ⟨e, _⟩ => e.plain env) && (rs.any (·.2) || callOk f (rs.map (·.1)))
  | .unary _ e =>
    let (t, r) := synth env e
    e.plain env && (r || t.ab)
  | .binary op a b =>
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    a.plain env && b.plain env &&
      (ra || rb || (arithOps.contains op || op == "and" || op == "or") && ta.ab && tb.ab)
  | .cond c a b =>
    let (tc, rc) := synth env c
    c.plain env && a.plain env && b.plain env && (rc || tc.ab)
  | .entry _ _ => true
  | .slotAt i =>
    let (ti, ri) := synth env i
    i.plain env && (ri || (ti matches .lit _) || ti.settled && !ti.isText)
  | .text hs => (hs.attach.all fun ⟨e, _⟩ => e.plain env) && !hs.any (·.stray env)
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | omega

/-- **The check pass gives a plain expression a well-formed type**, of names
of well-formed types. -/
theorem synth_wf (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (e : Expr) → e.plain tys = true → (synth tys e).1.wf = true
  | .int, _ | .num _, _ | .str _, _ | .bool, _ | .hex, _ => by simp [synth, Ty.wf]
  | .var n, _ => by
    simp only [synth]
    cases ht : tys.lookup n with
    | none => exact boundTy_wf n
    | some t => exact htys n t ht
  | .list es, hp => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, Ty.wf]
    refine Ty.joinAll_wf fun t ht => ?_
    simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists, Function.comp_apply] at ht
    obtain ⟨e, he, rfl⟩ := ht
    exact synth_wf tys htys e (hp.2 e he)
  | .tuple es, hp => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth]
    rw [Ty.wf_tuple_iff, Tys.toList_ofList]
    refine ⟨by simpa using hp.1, ?_⟩
    simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists, Function.comp_apply,
      forall_exists_index]
    rintro _ e he rfl
    exact synth_wf tys htys e (hp.2 e he)
  | .record fs, hp => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, Ty.wf]
    rw [Fields.wf_ofList]
    simp only [List.map_map, Function.comp_def]
    refine ⟨?_, ?_⟩
    · rw [List.attach_map_val (f := Prod.fst)] at *
      simpa [List.map_attach_eq_pmap] using hp.1
    · simp only [List.mem_map, List.mem_attach, true_and, Subtype.exists, forall_exists_index]
      rintro _ p hpm rfl
      exact synth_wf tys htys p.2 (hp.2 p hpm)
  | .field e k, hp => by
    simp only [Expr.plain, Bool.and_eq_true] at hp
    simp only [synth]
    exact fieldTy_wf (synth_wf tys htys e hp.1)
  | .index e i, hp => by
    simp only [Expr.plain, Bool.and_eq_true] at hp
    simp only [synth]
    exact indexTy_wf (synth_wf tys htys e hp.1.1)
  | .range _ _, _ => by simp [synth, Ty.wf]
  | .tag n args, hp => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, Ty.wf, Tys.wf_iff, Tys.toList_ofList, List.map_map, List.mem_map, List.mem_attach, true_and,
      Subtype.exists, Function.comp_apply, forall_exists_index, forall_apply_eq_imp_iff₂]
    exact fun e he => synth_wf tys htys e (hp e he)
  | .call f args, hp => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth]
    refine funTy_wf fun t ht => ?_
    simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists, Function.comp_apply] at ht
    obtain ⟨e, he, rfl⟩ := ht
    exact synth_wf tys htys e (hp.1 e he)
  | .unary op e, _ => by simp only [synth]; exact unaryTy_wf _ _
  | .binary op a b, _ => by simp only [synth]; exact binTy_wf
  | .cond c a b, hp => by
    simp only [Expr.plain, Bool.and_eq_true] at hp
    simp only [synth]
    exact Ty.join_wf _ _ (synth_wf tys htys a hp.1.1.2) (synth_wf tys htys b hp.1.2)
  | .entry root k, _ => by
    simp only [synth]
    split
    · rename_i t ht; exact htys _ t ht
    · rfl
  | .slotAt i, _ => by
    simp only [synth]
    repeat' split
    all_goals first | rfl | skip
    all_goals
      rename_i h
      have hall := mapM_lookup_wf tys htys (entryName "model") _ _ h
      exact Ty.foldl_join_wf _ _ (hall _ List.mem_cons_self) (fun u hu => hall u (List.mem_cons_of_mem _ hu))
  | .text _, _ => by simp [synth, Ty.wf]
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)


/-- The names typed in `tys` are those holding values in `vals`, each as a
binding of its type holds it: so no name typed a bare number holds a whole
number. -/
def Holds (tys : List (String × Ty)) (vals : List (String × Value)) : Prop :=
  ∀ n, match tys.lookup n, vals.lookup n with
    | some t, some v => holds v t = true
    | none, none => True
    | _, _ => False

/-- Every list in a value has an element. -/
inductive Value.Full : Value → Prop
  | list {xs : List Value} : xs ≠ [] → (∀ x ∈ xs, Full x) → Full (.list xs)
  | tuple {xs : List Value} : (∀ x ∈ xs, Full x) → Full (.tuple xs)
  | record {fs : List (String × Value)} : (∀ p ∈ fs, Full p.2) → Full (.record fs)
  | call {n : String} {xs : List Value} : (∀ x ∈ xs, Full x) → Full (.call n xs)
  | other {v : Value} : v.isCompound = false → Full v

/-- A value of a type that is a bare number where the type says one: what
the run T2 takes of a part is, so that a count or an index the check pass
refuses for being a bare number is one. -/
def Faith (t : Ty) (v : Value) : Prop := conforms v t = true ∧ (t = .num (.known .none) → v = .num .none)

/-- A value a bare number's type holds is a bare number. -/
theorem holds_bare {v : Value} (h : holds v (.num (.known .none)) = true) : v = .num .none := by
  cases v with
  | num u => cases u <;> simp_all [holds, Unit.sameQuantity, Unit.quantity]
  | _ => simp [holds] at h

theorem holds_faith {v : Value} {t : Ty} (hv : holds v t = true) : Faith t v :=
  ⟨holds_conforms _ _ hv, fun hb => by subst hb; exact holds_bare hv⟩

/-- An outcome of the type: a value of it, as a binding of it holds it, or
a refusal for a magnitude. -/
def Good (t : Ty) (o : Outcome Value) : Prop := o = .past ∨ ∃ v, o = .ok v ∧ holds v t = true

/-- An outcome of the type before it is held as it: what a run of a part
makes of a join, a whole number where the join says a bare one. -/
def Loose (t : Ty) (o : Outcome Value) : Prop := o = .past ∨ ∃ v, o = .ok v ∧ conforms v t = true

theorem Good.loose {t : Ty} {o : Outcome Value} : Good t o → Loose t o
  | .inl h => .inl h
  | .inr ⟨v, h, hv⟩ => .inr ⟨v, h, holds_conforms v t hv⟩

/-- What is held as a well-formed type is of it. -/
theorem held_good {t : Ty} (hw : t.wf = true) {os : List (Outcome Value)} (h : ∀ o ∈ os, Loose t o) :
    ∀ o ∈ heldAll t os, Good t o := by
  intro o ho
  simp only [heldAll, List.mem_map] at ho
  obtain ⟨o', ho', rfl⟩ := ho
  rcases h o' ho' with rfl | ⟨v, rfl, hv⟩
  · exact .inl rfl
  · exact .inr ⟨_, rfl, heldAs_holds v t hw hv⟩

theorem good_bind {t u : Ty} {os : List (Outcome Value)} {f : Value → List (Outcome Value)}
    (ho : ∀ o ∈ os, Good t o) (hf : ∀ v, holds v t = true → ∀ o ∈ f v, Good u o) :
    ∀ o ∈ os.flatMap (·.bind f), Good u o := by
  intro o h
  simp only [List.mem_flatMap] at h
  obtain ⟨o', hmem, h⟩ := h
  rcases ho o' hmem with rfl | ⟨v, rfl, hv⟩
  · simp only [Outcome.bind_past, List.mem_singleton] at h
    exact .inl h
  · exact hf v hv o h

theorem loose_flatMap {t u : Ty} {os : List (Outcome Value)} {f : Value → List (Outcome Value)}
    (ho : ∀ o ∈ os, Loose t o) (hf : ∀ v, conforms v t = true → ∀ o ∈ f v, Loose u o) :
    ∀ o ∈ os.flatMap (·.bind f), Loose u o := by
  intro o h
  simp only [List.mem_flatMap] at h
  obtain ⟨o', hmem, h⟩ := h
  rcases ho o' hmem with rfl | ⟨v, rfl, hv⟩
  · simp only [Outcome.bind_past, List.mem_singleton] at h
    exact .inl h
  · exact hf v hv o h

/-! ## Fields -/

/-- A record exactly of a type naming each field once has no field the type
does not name. -/
theorem lookup_none_of_exact {kvs : List (String × Value)} {fs : Fields} {k : String}
    (hn : (fs.toList.map Prod.fst).Nodup) (hl : kvs.length = fs.length) (ha : allConform kvs fs = true)
    (hk : fs.lookup k = none) : kvs.lookup k = none := by
  cases hx : kvs.lookup k with
  | none => rfl
  | some x =>
    exfalso
    have hin := key_of_lookup hx
    have hsub : fs.toList.map Prod.fst ⊆ (kvs.map Prod.fst).erase k := by
      intro j hj
      obtain ⟨⟨j', t⟩, hp, rfl⟩ := List.mem_map.1 hj
      have hne : j' ≠ k := by
        rintro rfl
        rw [Fields.lookup_eq, List.lookup_eq_none_iff] at hk
        simpa using hk _ hp
      rw [allConform_eq, List.all_eq_true] at ha
      obtain ⟨y, hy, _⟩ := (Option.any_eq_true _ _).1 (ha _ hp)
      exact (List.mem_erase_of_ne hne).2 (key_of_lookup hy)
    have := hn.length_le_of_subset hsub
    rw [List.length_erase_of_mem hin, List.length_map, List.length_map, ← Fields.length_eq] at this
    have : 0 < kvs.length := List.length_pos_of_mem (mem_of_lookup hx)
    omega

/-- A field the check pass types, of a value of the type it is asked of, is
of the type. -/
theorem field_sound {t u : Ty} {k : String} {v : Value} (hs : t.settled = true)
    (hft : fieldTy t k = (u, false)) (hv : conforms v t = true) : ∀ o ∈ fieldVal v k, Loose u o := by
  cases t with
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    rename_i kvs
    simp only [Bool.and_eq_true] at hv
    cases hl : fs.lookup k with
    | none => simp [fieldTy, hl] at hft
    | some u' =>
      simp only [fieldTy, hl, Prod.mk.injEq, and_true] at hft
      subst hft
      obtain ⟨x, hx, hc⟩ := (Option.any_eq_true _ _).1 (allConform_lookup kvs k u' fs hv.2 hl)
      simp only [fieldVal, hx, Outcome.ofOption_some, List.mem_singleton]
      rintro o rfl
      exact .inr ⟨x, rfl, hc⟩
  | material =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> cases hft <;> simp_all [fieldVal, Loose, conforms]
  | range =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> cases hft <;> simp_all [fieldVal, Loose, conforms, Unit.sameQuantity]
  | finish =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    repeat' split at hft
    all_goals cases hft
    all_goals simp_all [fieldVal, Loose, conforms, Ty.albedo, Ty.gradient, anyConforms, argsConform,
      Unit.sameQuantity]
  | num u => cases u <;> simp_all [fieldTy, Ty.settled]
  | either ts => simp [Ty.settled] at hs
  | unknown => simp [Ty.settled] at hs
  | _ => simp [fieldTy] at hft

/-- A field the check pass refuses, of a value of the type it is asked of,
is refused. -/
theorem field_refuses {t : Ty} {k : String} {v : Value} (hs : t.settled = true)
    (hd : t.distinct = true) (hft : (fieldTy t k).2 = true) (hv : conforms v t = true) :
    .refused ∈ fieldVal v k := by
  cases t with
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    rename_i kvs
    simp only [Bool.and_eq_true, beq_iff_eq] at hv
    simp only [fieldTy] at hft
    split at hft
    · cases hft
    · next hl =>
      simp only [Ty.distinct, decide_eq_true_eq] at hd
      simp [fieldVal, lookup_none_of_exact hd hv.1 hv.2 hl]
  | material =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> simp_all [fieldVal]
  | range =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> simp_all [fieldVal]
  | finish =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    repeat' split at hft
    all_goals simp_all [fieldVal]
  | num u => cases u <;> cases v <;> simp_all [fieldTy, Ty.settled, conforms, fieldVal]
  | either ts => simp [Ty.settled] at hs
  | unknown => simp [Ty.settled] at hs
  | _ => cases v <;> simp_all [conforms, fieldVal]

/-! ## Indexes and ranges -/

/-- What may be indexed without a complaint. -/
def Ty.indexable (t : Ty) : Bool :=
  t.elem.isSome || (t matches .unknown | .either _)

theorem indexTy_snd (t i : Ty) : (indexTy t i).2 = ((!i.numberish || i.measured) || !t.indexable) := by
  unfold indexTy Ty.indexable
  cases h : t.elem with
  | some u => simp
  | none => cases t <;> simp_all [Ty.elem]

/-- An index the check pass lets through, of a settled type and no bare
number, is a whole number, and only that. -/
theorem index_whole {ti : Ty} {vi : Value} (hs : ti.settled = true) (hn : ti ≠ .num (.known .none))
    (hv : conforms vi ti = true) : (!ti.numberish || ti.measured) = false ↔ vi = .int := by
  cases ti with
  | num u =>
    cases u with
    | unknown => simp [Ty.settled] at hs
    | known w =>
      cases vi <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;>
        simp_all [Ty.measured]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ =>
    cases vi <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;>
      simp_all [Ty.numberish, Ty.numeric, Ty.quantity, Ty.measured]

/-- An index the check pass says nothing of, of a settled type, is a whole
number. -/
theorem index_int {ti : Ty} {vi : Value} (hs : ti.settled = true) (h : (!ti.numberish || ti.measured) = false)
    (hv : conforms vi ti = true) : vi = .int := by
  cases ti with
  | num u =>
    cases u with
    | unknown => simp [Ty.settled] at hs
    | known w => simp [Ty.measured] at h
  | either _ | unknown => simp [Ty.settled] at hs
  | _ =>
    cases vi <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;>
      simp_all [Ty.numberish, Ty.numeric, Ty.quantity, Ty.measured]

/-- What the check pass lets be indexed, of a value of its type, gives an
element of the type it says, or is past the end. -/
theorem index_sound {t i : Ty} {v : Value} (hs : t.settled = true)
    (hb : t.indexable = true) (hv : conforms v t = true) : ∀ o ∈ indexVal v, Loose (indexTy t i).1 o := by
  cases t with
  | list u =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [List.all_eq_true] at hv
    intro o ho
    simp only [indexVal, List.mem_append, List.mem_map, List.mem_singleton] at ho
    rcases ho with ⟨x, hx, rfl⟩ | rfl
    · exact .inr ⟨x, rfl, by simpa [indexTy, Ty.elem] using hv x hx⟩
    · exact .inl rfl
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.indexable, Ty.elem] at hb

/-- What the check pass refuses to index, of a value of its type, is
refused. -/
theorem index_refuses {t : Ty} {v : Value} (hb : t.indexable = false) (hv : conforms v t = true) :
    .refused ∈ indexVal v := by
  cases t with
  | num u => cases u <;> cases v <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;> simp_all [indexVal]
  | _ =>
    simp [Ty.indexable, Ty.elem] at hb <;> cases v <;>
      (try simp only [conforms, Bool.false_eq_true] at hv) <;> simp_all [indexVal]

/-- Of a settled type, a value is a number just when the type is. -/
theorem quantity_numberish {t : Ty} {v : Value} (hs : t.settled = true) (hv : conforms v t = true) :
    v.quantity.isSome = t.numberish := by
  cases t with
  | num u =>
    cases u <;> cases v <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;>
      simp_all [Ty.settled, Value.quantity, Ty.numberish, Ty.numeric, Ty.quantity]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ =>
    cases v <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;>
      simp_all [Value.quantity, Ty.numberish, Ty.numeric, Ty.quantity]

/-! ## Lists, records and tagged values of their parts -/

theorem tuple_holds {xs : List β} {as : List Value} {f : β → Ty}
    (h : Both (fun x a => holds a (f x) = true) xs as) :
    holds (.tuple as) (.tuple (Tys.ofList (xs.map f))) = true := by
  simp only [holds]
  induction h with
  | nil => simp [argsHold, Tys.ofList]
  | cons hr _ ih => simp [Tys.ofList, argsHold, hr, ih]

theorem tag_holds {xs : List β} {as : List Value} {f : β → Ty} {n : String}
    (h : Both (fun x a => holds a (f x) = true) xs as) :
    holds (.call n as) (.tagged n (Tys.ofList (xs.map f))) = true := by
  simp only [holds, beq_self_eq_true, Bool.true_and]
  induction h with
  | nil => simp [argsHold, Tys.ofList]
  | cons hr _ ih => simp [Tys.ofList, argsHold, hr, ih]

theorem record_holds {xs : List β} {kvs : List (String × Value)} {key : β → String} {f : β → Ty}
    (hn : (xs.map key).Nodup) (h : Both (fun x p => p.1 = key x ∧ holds p.2 (f x) = true) xs kvs) :
    holds (.record kvs) (.record (Fields.ofList (xs.map fun x => (key x, f x)))) = true := by
  have hk : kvs.map Prod.fst = xs.map key := h.map_eq fun _ _ r => r.1
  simp only [holds, allHold_eq, Fields.toList_ofList, Fields.ofList_length, List.length_map,
    h.length_eq, beq_self_eq_true, Bool.true_and, List.all_eq_true, List.mem_map]
  rintro _ ⟨x, hx, rfl⟩
  obtain ⟨p, hp, hpk, hc⟩ := h.left hx
  rw [← hpk, lookup_of_mem kvs (hk ▸ hn) p hp]
  simpa using hc

/-! ## The operators, of numbers and booleans -/

/-- A value of an `ab` type: a number of its quantity, whole, or a boolean. -/
theorem ab_value {x : Ty} {a : Value} (hx : x.ab = true) (ha : conforms a x = true) :
    (∃ p u, x = .num (.known p) ∧ a = .num u ∧ u.sameQuantity p = true) ∨
    (∃ p, x = .num (.known p) ∧ a = .int ∧ p = .none) ∨ (x = .int ∧ a = .int) ∨
    (x = .bool ∧ a = .bool) := by
  cases x with
  | num ux =>
    cases ux with
    | unknown => simp [Ty.ab, Ty.arith] at hx
    | known p => cases a <;> simp_all [conforms]
  | int => cases a <;> simp_all [conforms]
  | bool => cases a <;> simp_all [conforms]
  | _ => simp [Ty.ab, Ty.arith] at hx

/-- Soundness of one case, computed, and the answer no list, record or call. -/
def abAt (op : String) (x y : Ty) (a b : Value) : Bool :=
  soundAt op x y a b && (evalBin op a b).all (!·.isCompound)

/-- The operators' soundness, of numbers and booleans. -/
theorem ab_binary_sound (op : String) (hop : op ∈ arithOps) (x y t : Ty) (a b : Value)
    (hx : x.ab = true) (hy : y.ab = true) (hb : binTy op x y = (t, false))
    (ha : conforms a x = true) (hb' : conforms b y = true) :
    ∃ r, evalBin op a b = some r ∧ conforms r t = true ∧ r.isCompound = false := by
  have h : abAt op x y a b = true := by
    simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
    rcases ab_value hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
    rcases ab_value hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨q, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
    rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    decide +kernel
  simp only [abAt, Bool.and_eq_true] at h
  obtain ⟨r, hr, hc⟩ := soundAt_spec h.1 hb
  refine ⟨r, hr, hc, ?_⟩
  simpa [hr] using h.2

/-- A value of an `ab` type, as a binding holds it: a number of its
quantity, whole where the type says whole, or a boolean. -/
theorem ab_held {x : Ty} {a : Value} (hx : x.ab = true) (ha : holds a x = true) :
    (∃ p u, x = .num (.known p) ∧ a = .num u ∧ u.sameQuantity p = true) ∨ (x = .int ∧ a = .int) ∨
    (x = .bool ∧ a = .bool) := by
  cases x with
  | num ux =>
    cases ux with
    | unknown => simp [Ty.ab, Ty.arith] at hx
    | known p => cases a <;> simp_all [holds]
  | int => cases a <;> simp_all [holds]
  | bool => cases a <;> simp_all [holds]
  | _ => simp [Ty.ab, Ty.arith] at hx

/-- Whether what an operator makes of two values is held by its type,
computed. -/
def heldAt (op : String) (x y : Ty) (a b : Value) : Bool :=
  match evalBin op a b with
  | some r => holds r (binTy op x y).1
  | none => true

/-- The operators, of numbers and booleans, make what their type holds. -/
theorem ab_binary_holds (op : String) (hop : op ∈ arithOps) (x y t : Ty) (a b : Value)
    (hx : x.ab = true) (hy : y.ab = true) (hb : binTy op x y = (t, false))
    (ha : holds a x = true) (hb' : holds b y = true) :
    ∃ r, evalBin op a b = some r ∧ holds r t = true ∧ r.isCompound = false := by
  obtain ⟨r, hr, -, hc⟩ := ab_binary_sound op hop x y t a b hx hy hb (holds_conforms a x ha) (holds_conforms b y hb')
  have h : heldAt op x y a b = true := by
    simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
    rcases ab_held hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
    rcases ab_held hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
    rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    decide +kernel
  simp only [heldAt, hr, hb] at h
  exact ⟨r, hr, h, hc⟩

/-- `-` and `not` of a number or a boolean the check pass says nothing of
make what their type holds. -/
theorem unary_holds {op : String} {x u : Ty} {a : Value} (hx : x.ab = true) (ha : holds a x = true)
    (hu : unaryTy op x = (u, false)) : ∃ r, unaryVal op a = some r ∧ holds r u = true := by
  by_cases h1 : op = "-"
  · subst h1
    rcases ab_held hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
      simp_all [unaryTy, unaryVal] <;> subst_vars <;> simp_all [holds]
  · by_cases h2 : op = "not"
    · subst h2
      rcases ab_held hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
        simp_all [unaryTy, unaryVal] <;> subst_vars <;> simp_all [holds]
    · rcases ab_held hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
        simp_all [unaryTy]

/-- `-` and `not` of a number or a boolean the check pass says nothing of
evaluate, to the type it gives. -/
theorem unary_sound {op : String} {x u : Ty} {a : Value} (hx : x.ab = true) (ha : conforms a x = true)
    (hu : unaryTy op x = (u, false)) : ∃ r, unaryVal op a = some r ∧ conforms r u = true := by
  by_cases h1 : op = "-"
  · subst h1
    rcases ab_value hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
      simp_all [unaryTy, unaryVal] <;> subst_vars <;> simp_all [conforms]
  · by_cases h2 : op = "not"
    · subst h2
      rcases ab_value hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
        simp_all [unaryTy, unaryVal] <;> subst_vars <;> simp_all [conforms]
    · rcases ab_value hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
        simp_all [unaryTy]

theorem unary_refuses {op : String} {x : Ty} {a : Value} (hx : x.ab = true) (ha : conforms a x = true)
    (hu : (unaryTy op x).2 = true) : unaryVal op a = none := by
  rcases ab_value hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    by_cases h1 : op = "-" <;> by_cases h2 : op = "not" <;> simp_all [unaryTy, unaryVal]

/-- A value of `bool` is the boolean. -/
theorem bool_value {v : Value} (h : conforms v .bool = true) : v = .bool := by
  cases v <;> simp_all [conforms]

/-- Of `and` and `or`, an `ab` operand the check pass says nothing of is a
boolean. -/
theorem boolish_ab {t : Ty} {v : Value} (hab : t.ab = true) (hb : t.boolish = true) (hv : conforms v t = true) :
    t = .bool ∧ v = .bool := by
  rcases ab_value hab hv with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, rfl⟩ <;> simp_all [Ty.boolish]

theorem op_of_plain {op : String} (hop : (arithOps.contains op = true ∨ (op == "and") = true) ∨ (op == "or") = true)
    (hl : ¬(op == "and" || op == "or") = true) : op ∈ arithOps := by
  simp only [Bool.or_eq_true, beq_iff_eq, List.contains_iff_mem] at hop hl
  rcases hop with (hop | hop) | hop
  · exact hop
  all_goals simp_all

/-! ## Functions -/

theorem Unit.mixedWith_eq (u p : Unit) : u.mixedWith p = !u.sameQuantity p := by
  cases u <;> cases p <;> decide

theorem Unit.same_none {u p : Unit} (h : u.sameQuantity p = true) : (u == .none) = (p == .none) := by
  cases u <;> cases p <;> simp_all [Unit.sameQuantity, Unit.quantity] <;> decide

theorem Unit.same_symm {u p : Unit} (h : u.sameQuantity p = true) : p.sameQuantity u = true := by
  cases u <;> cases p <;> simp_all [Unit.sameQuantity, Unit.quantity]

/-- Two units each of the quantity of another two are of one quantity just
when those are. -/
theorem Unit.same_iff {u p q v : Unit} (hu : u.sameQuantity p = true) (hq : q.sameQuantity v = true) :
    u.sameQuantity q = p.sameQuantity v := by
  cases u <;> cases p <;> cases q <;> cases v <;> simp_all [Unit.sameQuantity, Unit.quantity]

theorem Both.map_left {R : γ → α → Prop} {g : β → γ} :
    {xs : List β} → {as : List α} → Both (fun x a => R (g x) a) xs as → Both R (xs.map g) as
  | _, _, .nil => .nil
  | _, _, .cons r h => .cons r h.map_left

theorem Both.imp {R S : β → α → Prop} (h : ∀ x a, R x a → S x a) :
    {xs : List β} → {as : List α} → Both R xs as → Both S xs as
  | _, _, .nil => .nil
  | _, _, .cons r b => .cons (h _ _ r) (b.imp h)

theorem Both.mem {R : β → α → Prop} {S : β → α → Prop} (hs : ∀ x ∈ xs, ∀ a, R x a → S x a) :
    Both R xs as → Both S xs as
  | .nil => .nil
  | .cons r b => .cons (hs _ List.mem_cons_self _ r) (b.mem fun x hx => hs x (List.mem_cons_of_mem _ hx))

/-- A number's argument, of a settled type: its unit, and what it is whole. -/
def NumArg (t : Ty) (v : Value) : Prop :=
  ∃ p q, t.asNum = .num (.known p) ∧ v.quantity = some q ∧ q.sameQuantity p = true ∧
    (t = .int → v = .int) ∧ (v = .int → p = .none)

theorem numArg {t : Ty} {v : Value} (hs : t.settled = true) (hn : t.numberish = true) (hv : conforms v t = true) :
    NumArg t v := by
  cases t with
  | num u =>
    cases u with
    | unknown => simp [Ty.settled] at hs
    | known p =>
      cases v <;> simp only [conforms, Bool.false_eq_true, beq_iff_eq] at hv
      · exact ⟨p, _, rfl, rfl, hv, by simp, by simp⟩
      · exact ⟨p, .none, rfl, rfl, by simp [hv, Unit.sameQuantity], by simp, fun _ => hv⟩
  | int =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    exact ⟨.none, .none, rfl, rfl, by decide, fun _ => rfl, fun _ => rfl⟩
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.numberish, Ty.numeric, Ty.quantity] at hn

theorem argsWrong_numeric {f : String} (hn : ∀ i, numericArg f i = true) :
    (i : Nat) → (tys : List Ty) → argsWrong f i tys = false → ∀ t ∈ tys, t.numberish = true
  | _, [], _ => by simp
  | i, t :: ts, h => by
    simp only [argsWrong, Bool.or_eq_false_iff, hn, Bool.true_and, Bool.not_eq_false'] at h
    intro u hu
    simp only [List.mem_cons] at hu
    rcases hu with rfl | hu
    · exact h.1.1
    · exact argsWrong_numeric hn (i + 1) ts h.2 u hu

/-- A measured argument of the evaluator's is one of the check pass's. -/
theorem mixed_eq {f : String} {p0 : Unit} {q0 : Unit} (h0 : q0.sameQuantity p0 = true) :
    {tys : List Ty} → {vs : List Value} → Both NumArg tys vs → (i : Nat) →
    mixedVals f q0 i vs = mixedTys f (some p0) i (tys.map Ty.asNum)
  | _, _, .nil, _ => by simp [mixedVals, mixedTys]
  | _, _, .cons ⟨p, q, hp, hq, hs, _⟩ b, i => by
    simp only [mixedVals, mixedTys, List.map_cons, hp, hq, Option.any_some, Unit.mixedWith_eq,
      mixed_eq h0 b (i + 1), Unit.same_iff hs h0, bne, Unit.same_none hs]

theorem wholes_ok : (vs : List Value) → (∀ v ∈ vs, v = .int) → ∀ o ∈ wholes vs, o = .past ∨ o = .ok true
  | [], _ => by simp [wholes]
  | v :: vs, h => by
    rw [h v List.mem_cons_self]
    simp only [wholes, List.mem_cons]
    rintro o (rfl | ho)
    · exact .inl rfl
    · exact wholes_ok vs (fun w hw => h w (List.mem_cons_of_mem _ hw)) o ho

theorem wholes_some : (vs : List Value) → (∀ v ∈ vs, v = .int) → .ok true ∈ wholes vs
  | [], _ => by simp [wholes]
  | v :: vs, h => by
    rw [h v List.mem_cons_self]
    simp only [wholes, List.mem_cons, reduceCtorEq, false_or]
    exact wholes_some vs fun w hw => h w (List.mem_cons_of_mem _ hw)

theorem wholes_refused : (vs : List Value) → (∃ v ∈ vs, v ≠ .int) → .refused ∈ wholes vs
  | [], ⟨_, hv, _⟩ => by simp at hv
  | v :: vs, ⟨w, hw, hne⟩ => by
    by_cases hv : v = .int
    · subst hv
      simp only [wholes, List.mem_cons, reduceCtorEq, false_or]
      simp only [List.mem_cons] at hw
      rcases hw with rfl | hw
      · exact absurd rfl hne
      · exact wholes_refused vs ⟨w, hw, hne⟩
    · cases v <;> simp_all [wholes]


/-- A count the check pass lets through, of a settled type and no bare
number, is whole, and only that. -/
theorem count_int {t : Ty} {v : Value} (hs : t.settled = true) (hn : t.numberish = true)
    (hm : t.measured = false) (hv : conforms v t = true) : t = .int ∧ v = .int := by
  cases t with
  | num u =>
    cases u with
    | unknown => simp [Ty.settled] at hs
    | known p => simp [Ty.measured] at hm
  | int => cases v <;> simp_all [conforms]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.numberish, Ty.numeric, Ty.quantity] at hn

/-- The arguments from `i`, every one a count, the check pass lets through
are whole. -/
theorem counts_int {f : String} : (i : Nat) → {tys : List Ty} → {vs : List Value} →
    (∀ j < tys.length, wholeArg f (i + j) = true ∧ numericArg f (i + j) = true) →
    argsWrong f i tys = false → (∀ t ∈ tys, t.settled = true) →
    Both (fun t v => conforms v t = true) tys vs → ∀ v ∈ vs, v = .int
  | _, _, _, _, _, _, .nil => by simp
  | i, t :: ts, v :: vs, hw, ha, hs, .cons hc b => by
    have h0 := hw 0 (by simp)
    simp only [Nat.add_zero] at h0
    simp only [argsWrong, h0, Bool.true_and, Bool.or_eq_false_iff, Bool.not_eq_false'] at ha
    have hv := (count_int (hs t List.mem_cons_self) ha.1.1 ha.1.2 hc).2
    intro w hw'
    simp only [List.mem_cons] at hw'
    rcases hw' with rfl | hw'
    · exact hv
    · refine counts_int (i + 1) (fun j hj => ?_) ha.2 (fun u hu => hs u (List.mem_cons_of_mem _ hu)) b w hw'
      have := hw (j + 1) (by simp; omega)
      rwa [show i + (j + 1) = i + 1 + j by omega] at this

/-- An angle's argument, of a settled type the check pass lets through, is
an angle. -/
theorem angle_value {t : Ty} {v : Value} (hs : t.settled = true) (ha : satisfies .angle t = true)
    (hv : conforms v t = true) : ∃ u, v = .num u ∧ u.isAngle = true := by
  cases t with
  | num u =>
    cases u with
    | unknown => simp [Ty.settled] at hs
    | known p =>
      cases v <;> simp only [conforms, Bool.false_eq_true, beq_iff_eq] at hv
      · refine ⟨_, rfl, ?_⟩
        simp [satisfies, numberIn] at ha
        rcases ha with rfl | rfl <;> rename_i w <;> cases w <;> simp_all [Unit.sameQuantity, Unit.quantity, Unit.isAngle]
      · subst hv; simp [satisfies, numberIn] at ha
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [satisfies, numberIn, satisfiesStr, Want.takesWord] at ha

/-- What an angle's argument the check pass refuses, of a settled type, is
no angle. -/
theorem angle_refused {t : Ty} {v : Value} (hs : t.settled = true) (ha : satisfies .angle t = false)
    (hv : conforms v t = true) : ∀ u, v = .num u → u.isAngle = false := by
  rintro u rfl
  cases t with
  | num w =>
    cases w with
    | unknown => simp [Ty.settled] at hs
    | known p =>
      simp only [conforms] at hv
      simp [satisfies, numberIn] at ha
      cases u <;> cases p <;> simp_all [Unit.sameQuantity, Unit.quantity, Unit.isAngle]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [conforms] at hv


/-- The functions with no case of their own: those of numbers. -/
def generic (f : String) : Bool := !(["format", "fixed", "signed", "fill", "sin", "cos"].contains f)

theorem funTy_said {f : String} {tys : List Ty} (h : (funTy f tys).2 = false) :
    argsWrong f 0 tys = false ∧ arityWrong f tys.length = false := by
  simp only [funTy] at h
  repeat' split at h
  all_goals simp_all

theorem mixedTys_unmeasured {f : String} (h : measuredArgs f = (0, none)) :
    (i : Nat) → (tys : List Ty) → mixedTys f first i tys = false
  | _, [] => rfl
  | i, t :: ts => by
    simp only [mixedTys, h, mixedTys_unmeasured h (i + 1) ts, Bool.or_false]
    split <;> simp

theorem mixedTys_bare {f : String} (h : (measuredArgs f).2 = none) :
    (i : Nat) → (tys : List Ty) → (∀ t ∈ tys, t = .num (.known .none)) → mixedTys f (some .none) i tys = false
  | _, [], _ => rfl
  | i, t :: ts, ht => by
    rw [ht t List.mem_cons_self]
    simp only [mixedTys, h, mixedTys_bare h (i + 1) ts (fun u hu => ht u (List.mem_cons_of_mem _ hu))]
    simp [Unit.mixedWith]

theorem asNum_quantity {t : Ty} {p : Unit} (h : t.asNum = .num (.known p)) : t.quantity = some (.known p) := by
  cases t <;> simp_all [Ty.asNum, Ty.quantity]

theorem Both.length_eq' {R : β → α → Prop} (h : Both R xs as) : xs.length = as.length := h.length_eq.symm

@[simp] theorem Value.isInt_int : Value.int.isInt = true := rfl

/-- **A function of numbers** the check pass says nothing of, of arguments
of settled types holding values of them, gives a value of the type it says,
or is past a whole number's bound. -/
theorem generic_sound {f : String} {tys : List Ty} {vs : List Value} (hg : generic f = true)
    (hs : ∀ t ∈ tys, t.settled = true) (hn : (funTy f tys).2 = false)
    (hb : Both (fun t v => conforms v t = true) tys vs) : ∀ o ∈ funVal f vs, Loose (funTy f tys).1 o := by
  simp only [generic, List.contains_cons, List.contains_nil, Bool.or_false, Bool.not_or, Bool.and_eq_true,
    Bool.not_eq_true'] at hg
  obtain ⟨e1', e2', e3', e4', e5', e6'⟩ := hg
  obtain ⟨hw, ha⟩ := funTy_said hn
  have hnum := argsWrong_numeric (fun i => by simp [numericArg, e1', e4', e5', e6']) 0 tys hw
  have hna : Both NumArg tys vs := hb.mem fun t ht v hv => numArg (hs t ht) (hnum t ht) hv
  have hlen : vs.length = arity f := by
    rw [← hb.length_eq']
    simp only [arityWrong, e1', e2', e3', e4', Bool.false_or] at ha
    unfold arity
    by_cases h1 : f = "lerp" ∨ f = "clamp" <;> by_cases h2 : f = "min" ∨ f = "max" <;> simp_all
  have hpos : 0 < arity f := by unfold arity; split <;> (try split) <;> simp
  cases hna with
  | nil => simp at hlen; omega
  | @cons t0 v0 ts vs' h0 hna' =>
  obtain ⟨p0, q0, hp0, hq0, hs0, hti, hvi⟩ := h0
  have hmix := mixed_eq (f := f) hs0 (.cons ⟨p0, q0, hp0, hq0, hs0, hti, hvi⟩ hna') 0
  obtain ⟨ps, hps⟩ : ∃ ps : List Unit, ts.map Ty.asNum = ps.map fun p => .num (.known p) := by
    clear hmix hb hs hnum hn hw ha hlen
    induction hna' with
    | nil => exact ⟨[], rfl⟩
    | cons h _ ih =>
      obtain ⟨p, _, hp, _⟩ := h
      obtain ⟨ps, hps⟩ := ih
      exact ⟨p :: ps, by simp [hp, hps]⟩
  have hq : ∀ v ∈ vs', ∃ q, v.quantity = some q := by
    intro v hv
    obtain ⟨_, _, ⟨_, q, _, hq, _⟩⟩ := hna'.right hv
    exact ⟨q, hq⟩
  have hnone : vs'.any (·.quantity.isNone) = false := by
    simp only [List.any_eq_false, Option.isNone_iff_eq_none]
    intro v hv
    obtain ⟨q, hq⟩ := hq v hv
    simp [hq]
  have hq0p0 : (q0 == .none) = (p0 == .none) := Unit.same_none hs0
  have ht0q : t0.quantity = some (.known p0) := asNum_quantity hp0
  simp only [List.map_cons, hp0, hps] at hmix
  have hlen' := hlen
  simp only [List.length_cons] at hlen'
  have hnone' : (v0 :: vs').any (·.quantity.isNone) = false := by simp [hq0, hnone]
  have hnex : ¬∃ x, x ∈ vs' ∧ x.quantity = none := by
    rintro ⟨x, hx, hn⟩
    obtain ⟨q, hq'⟩ := hq x hx
    simp [hn] at hq'
  -- Where the check pass's default rule types the call, it says nothing of
  -- its units.
  have hmF : f ≠ "sqrt" → ¬((f = "floor" ∨ f = "round") ∧ p0 = .none) →
      ¬((f = "min" ∨ f = "max" ∨ f = "abs" ∨ f = "clamp") ∧ t0 = .int ∧ ∀ t ∈ ts, t = .int) →
      mixedTys f (some p0) 0 (.num (.known p0) :: ps.map fun p => .num (.known p)) = false ∧
        funTy f (t0 :: ts) = (.num (.known p0), false) := by
    intro h1 h2 h3
    revert hn
    simp only [funTy, e1', e2', e3', e4', e5', e6', Bool.false_or, Bool.or_false, List.map_cons, hp0, hps,
      List.head?_cons, Option.bind_some, ht0q, hw, ha]
    repeat' split
    all_goals first
      | (exfalso; rename_i hc; apply h3; simp [or_assoc] at hc; exact hc)
      | simp_all [Ty.isNum, or_assoc]
  by_cases hsq : f = "sqrt"
  · subst hsq
    have hm : mixedVals "sqrt" q0 0 (v0 :: vs') = false := by
      rw [hmix]; exact mixedTys_unmeasured (by decide) 0 _
    have hl : vs'.length = 0 := by simpa [arity] using hlen'
    simp [funVal, funTy, hm, hnone', hq0, hl, arity, Loose, conforms, Unit.sameQuantity]
  by_cases hfr : f = "floor" ∨ f = "round"
  · have hm : mixedVals f q0 0 (v0 :: vs') = false := by
      rw [hmix]; exact mixedTys_unmeasured (by rcases hfr with rfl | rfl <;> decide) 0 _
    have hl : vs'.length = 0 := by rcases hfr with rfl | rfl <;> simpa [arity] using hlen'
    by_cases hp : p0 = .none
    · subst hp
      have : q0 = .none := by simpa using hq0p0
      subst this
      rcases hfr with rfl | rfl <;>
        simp [funVal, funTy, hm, hnone', hq0, hl, ht0q, Loose, conforms]
    · have hq : q0 ≠ .none := by intro h; subst h; simp_all
      obtain ⟨_, hty⟩ := hmF hsq (by simp [hp]) (by rcases hfr with rfl | rfl <;> simp)
      rw [hty]
      rcases hfr with rfl | rfl <;>
        simp [funVal, hm, hnone', hq0, hl, hq, arity, Loose, conforms, hs0]
  by_cases hmn : f = "min" ∨ f = "max" ∨ f = "abs" ∨ f = "clamp"
  · by_cases hall : t0 = .int ∧ ∀ t ∈ ts, t = .int
    · obtain ⟨rfl, hall⟩ := hall
      have hv0 := hti rfl
      subst hv0
      have : p0 = .none := hvi rfl
      subst this
      have : q0 = .none := (Option.some.inj (hq0 : some Unit.none = some q0)).symm
      subst this
      have hvall : ∀ v ∈ vs', v = .int := by
        intro v hv
        obtain ⟨t, ht, ⟨_, _, _, _, _, hti', _⟩⟩ := hna'.right hv
        exact hti' (hall t ht)
      have hpsn : ∀ t ∈ (Ty.num (.known .none) :: ps.map fun p => .num (.known p)), t = .num (.known .none) := by
        rw [← hps]
        simp only [List.mem_cons, List.mem_map]
        rintro _ (rfl | ⟨t, ht, rfl⟩)
        · rfl
        · simp [hall t ht, Ty.asNum, Ty.quantity]
      have hm : mixedVals f .none 0 (.int :: vs') = false := by
        rw [hmix]; exact mixedTys_bare (by rcases hmn with rfl | rfl | rfl | rfl <;> rfl) 0 _ hpsn
      have hva : ∀ v ∈ vs', v.isInt = true := by
        intro v hv; rw [hvall v hv]; rfl
      have hta : ts.all (· == .int) = true := by
        simp only [List.all_eq_true]; intro t ht; simp [hall t ht]
      have hty : funTy f (.int :: ts) = (.int, false) := by
        simp only [List.length_cons] at ha
        rcases hmn with rfl | rfl | rfl | rfl <;> simp [funTy, hta, hw, ha]
      rw [hty]
      rcases hmn with rfl | rfl | rfl | rfl <;>
        simp [funVal, hm, hnone', hq0, eq_true hva, hlen', arity, Loose, conforms, Value.isInt_int]
    · obtain ⟨hm, hty⟩ := hmF hsq (by rcases hmn with rfl | rfl | rfl | rfl <;> simp) (by simp [hmn, hall])
      rw [← hmix] at hm
      rw [hty]
      by_cases hva : (v0 :: vs').all Value.isInt = true
      · have hv0 : v0 = .int := by
          have := List.all_eq_true.1 hva v0 List.mem_cons_self
          cases v0 <;> simp_all [Value.isInt]
        have : p0 = .none := hvi hv0
        subst this
        subst hv0
        have hva' : ∀ v ∈ vs', v.isInt = true := fun v hv => List.all_eq_true.1 hva v (List.mem_cons_of_mem _ hv)
        rcases hmn with rfl | rfl | rfl | rfl <;>
          simp [funVal, hm, hnone', hq0, eq_true hva', hlen', arity, Loose, conforms]
      · rcases hmn with rfl | rfl | rfl | rfl <;>
          simp [funVal, hm, hnone', hq0, hva, hlen', arity, Loose, conforms, hs0]
  · obtain ⟨hm, hty⟩ := hmF hsq (by simp [hfr]) (by simp [hmn])
    rw [← hmix] at hm
    rw [hty]
    have hfl : (f == "floor") = false := by simpa using fun h => hfr (.inl h)
    have hro : (f == "round") = false := by simpa using fun h => hfr (.inr h)
    have hmi : (f == "min") = false := by simpa using fun h => hmn (.inl h)
    have hma : (f == "max") = false := by simpa using fun h => hmn (.inr (.inl h))
    have hab : (f == "abs") = false := by simpa using fun h => hmn (.inr (.inr (.inl h)))
    have hcl : (f == "clamp") = false := by simpa using fun h => hmn (.inr (.inr (.inr h)))
    have hsq' : (f == "sqrt") = false := by simpa using hsq
    simp [funVal, e1', e2', e3', e4', e5', e6', hfl, hro, hmi, hma, hab, hcl, hsq', hm, hnone', hq0,
      hlen, Loose, conforms, hs0]

/-- **A function** the check pass says nothing of, of arguments it is sure
of holding values of their types, gives a value of the type it says, or is
past a bound. -/
theorem fun_sound {f : String} {tys : List Ty} {vs : List Value} (hok : callOk f tys = true)
    (hn : (funTy f tys).2 = false) (hb : Both (fun t v => conforms v t = true) tys vs) :
    ∀ o ∈ funVal f vs, Loose (funTy f tys).1 o := by
  by_cases hfo : f = "format"
  · subst hfo; simp [funVal, funTy, Loose, conforms]
  simp only [callOk, Bool.or_eq_true, beq_iff_eq, hfo, false_or, List.all_eq_true] at hok
  have hs := hok
  obtain ⟨hw, ha⟩ := funTy_said hn
  by_cases hfx : f = "fixed" ∨ f = "signed"
  · have hty : (funTy f tys).1 = .str := by rcases hfx with rfl | rfl <;> simp [funTy]
    rw [hty]
    cases hb with
    | nil => rcases hfx with rfl | rfl <;> simp [arityWrong] at ha
    | @cons t0 v0 ts vs' h0 b =>
      have hnum : t0.numberish = true := by
        rcases hfx with rfl | rfl <;> simp_all [argsWrong, numericArg]
      have hq := quantity_numberish (hs t0 List.mem_cons_self) h0
      rw [hnum] at hq
      have hlen : ts.length ≤ 2 := by rcases hfx with rfl | rfl <;> simp [arityWrong] at ha <;> omega
      have hints := counts_int (f := f) 1 (fun j hj => by
          rcases hfx with rfl | rfl <;> simp [wholeArg, numericArg] <;> omega)
        (by rcases hfx with rfl | rfl <;> simp_all [argsWrong])
        (fun t ht => hs t (List.mem_cons_of_mem _ ht)) b
      intro o ho
      have hfx' : (f == "fixed" || f == "signed") = true := by rcases hfx with rfl | rfl <;> rfl
      have hfo' : (f == "format") = false := by simpa using hfo
      simp only [funVal, hfo', hfx', hq, Bool.false_eq_true, ite_false, ite_true, List.mem_map] at ho
      obtain ⟨o', ho', rfl⟩ := ho
      rcases wholes_ok vs' hints o' ho' with rfl | rfl
      · exact .inl rfl
      · exact .inr ⟨_, rfl, by simp [conforms]⟩
  by_cases hfi : f = "fill"
  · subst hfi
    simp only [arityWrong] at ha
    match tys, vs, hb with
    | [t0, t1], [v0, v1], .cons h0 (.cons h1 .nil) =>
      have hv1 := (count_int (hs t1 (by simp)) (by simp_all [argsWrong, numericArg])
        (by simp_all [argsWrong, numericArg, wholeArg]) h1).2
      subst hv1
      simp only [funVal, funTy]
      simp [Loose, conforms, h0]
    | [], _, _ | [_], _, _ | _ :: _ :: _ :: _, _, _ => simp at ha
  by_cases hsc : f = "sin" ∨ f = "cos"
  · have hsat : ∀ t0, tys.head? = some t0 → satisfies .angle t0 = true := by
      intro t0 h
      rcases hsc with rfl | rfl <;> simp_all [funTy]
    have hty : (funTy f tys).1 = .num (.known .none) := by rcases hsc with rfl | rfl <;> simp [funTy]
    rw [hty]
    match tys, vs, hb with
    | [t0], [v0], .cons h0 .nil =>
      obtain ⟨u, rfl, hu⟩ := angle_value (hs t0 (by simp)) (hsat t0 rfl) h0
      rcases hsc with rfl | rfl <;> simp [funVal, hu, Loose, conforms, Unit.sameQuantity]
    | [], _, _ | _ :: _ :: _, _, _ => rcases hsc with rfl | rfl <;> simp [arityWrong] at ha
  exact generic_sound (by simp_all [generic]) hs hn hb

theorem argsWrong_free {f : String} (hn : ∀ i, numericArg f i = false) (hw : ∀ i, wholeArg f i = false) :
    (i : Nat) → (tys : List Ty) → argsWrong f i tys = false
  | _, [] => rfl
  | i, _ :: ts => by simp [argsWrong, hn, hw, argsWrong_free hn hw (i + 1) ts]

/-- A count the check pass refuses, of a settled type, of a value faithful
to it, is no whole number. -/
theorem counts_refused {f : String} : (i : Nat) → {tys : List Ty} → {vs : List Value} →
    (∀ j < tys.length, wholeArg f (i + j) = true ∧ numericArg f (i + j) = true) →
    argsWrong f i tys = true → (∀ t ∈ tys, t.settled = true) →
    Both Faith tys vs → ∃ v ∈ vs, v ≠ .int
  | _, _, _, _, ha, _, .nil => by simp [argsWrong] at ha
  | i, t :: ts, v :: vs, hw, ha, hs, .cons ⟨hc, hf⟩ b => by
    have h0 := hw 0 (by simp)
    simp only [Nat.add_zero] at h0
    simp only [argsWrong, h0, Bool.true_and, Bool.or_eq_true, Bool.not_eq_true'] at ha
    rcases ha with ha | ha
    · refine ⟨v, List.mem_cons_self, ?_⟩
      rintro rfl
      have hs0 := hs t List.mem_cons_self
      rcases ha with ha | ha
      · have := quantity_numberish hs0 hc
        rw [ha] at this
        simp [Value.quantity] at this
      · cases t with
        | num w =>
          cases w with
          | known u =>
            simp only [conforms, beq_iff_eq] at hc
            subst hc
            cases hf rfl
          | unknown => simp [Ty.measured] at ha
        | _ => simp [Ty.measured] at ha
    · obtain ⟨w, hw', hne⟩ := counts_refused (i + 1) (fun j hj => by
          have := hw (j + 1) (by simp; omega)
          rwa [show i + (j + 1) = i + 1 + j by omega] at this) ha
        (fun u hu => hs u (List.mem_cons_of_mem _ hu)) b
      exact ⟨w, List.mem_cons_of_mem _ hw', hne⟩

theorem argsWrong_numbers {f : String} (hn : ∀ i, numericArg f i = true) (hw : ∀ i, wholeArg f i = false) :
    (i : Nat) → (tys : List Ty) → (∀ t ∈ tys, t.numberish = true) → argsWrong f i tys = false
  | _, [], _ => rfl
  | i, t :: ts, h => by
    simp [argsWrong, hn, hw, h t List.mem_cons_self,
      argsWrong_numbers hn hw (i + 1) ts fun u hu => h u (List.mem_cons_of_mem _ hu)]

/-- **A function of numbers the check pass refuses**, of arguments of
settled types holding values of them, is refused. -/
theorem generic_refuses {f : String} {tys : List Ty} {vs : List Value} (hg : generic f = true)
    (hs : ∀ t ∈ tys, t.settled = true) (hr : (funTy f tys).2 = true)
    (hb : Both (fun t v => conforms v t = true) tys vs) : .refused ∈ funVal f vs := by
  simp only [generic, List.contains_cons, List.contains_nil, Bool.or_false, Bool.not_or, Bool.and_eq_true,
    Bool.not_eq_true'] at hg
  obtain ⟨e1', e2', e3', e4', e5', e6'⟩ := hg
  -- Refused for a value no number, or for the number of them, before it
  -- reaches the rest.
  have hbase : mixedVals f ((vs.head?.bind Value.quantity).getD .none) 0 vs = true ∨
      vs.any (·.quantity.isNone) = true ∨ vs.length ≠ arity f → .refused ∈ funVal f vs := by
    intro h
    simp only [funVal, e1', e2', e3', e4', e5', e6', Bool.false_or, Bool.false_eq_true, ite_false]
    rcases h with h | h | h
    · simp [h]
    · simp [h]
    · by_cases hfr : f = "floor" ∨ f = "round"
      · rcases hfr with rfl | rfl <;> (repeat' split) <;> simp_all [arity]
      · repeat' split
        all_goals simp_all [arity]
  by_cases hnq : vs.any (·.quantity.isNone) = true
  · exact hbase (.inr (.inl hnq))
  have hnum : ∀ t ∈ tys, t.numberish = true := by
    intro t ht
    obtain ⟨v, hv, hc⟩ := hb.left ht
    rw [← quantity_numberish (hs t ht) hc]
    simp only [List.any_eq_true, not_exists, not_and, Option.isNone_iff_eq_none] at hnq
    cases h : v.quantity <;> simp_all
  have hw : argsWrong f 0 tys = false :=
    argsWrong_numbers (fun i => by simp [numericArg, e1', e4', e5', e6'])
      (fun i => by simp [wholeArg, e2', e3', e4']) 0 tys hnum
  have hlen := hb.length_eq'
  by_cases har : arityWrong f tys.length = true
  · refine hbase (.inr (.inr ?_))
    rw [← hlen]
    simp only [arityWrong, e1', e2', e3', e4', Bool.false_or, Bool.false_eq_true, ite_false] at har
    unfold arity
    by_cases h1 : f = "lerp" ∨ f = "clamp" <;> by_cases h2 : f = "min" ∨ f = "max" <;> simp_all
  have hna : Both NumArg tys vs := hb.mem fun t ht v hv => numArg (hs t ht) (hnum t ht) hv
  cases hna with
  | nil =>
    exfalso; apply har
    simp only [arityWrong, e1', e2', e3', e4', Bool.false_or, Bool.false_eq_true, ite_false, List.length_nil]
    repeat' split
    all_goals simp
  | @cons t0 v0 ts vs' h0 hna' =>
  obtain ⟨p0, q0, hp0, hq0, hs0, hti, hvi⟩ := h0
  have hmix := mixed_eq (f := f) hs0 (.cons ⟨p0, q0, hp0, hq0, hs0, hti, hvi⟩ hna') 0
  obtain ⟨ps, hps⟩ : ∃ ps : List Unit, ts.map Ty.asNum = ps.map fun p => .num (.known p) := by
    clear hmix hb hs hnum hr hw har hlen hbase hnq
    induction hna' with
    | nil => exact ⟨[], rfl⟩
    | cons h _ ih =>
      obtain ⟨p, _, hp, _⟩ := h
      obtain ⟨ps, hps⟩ := ih
      exact ⟨p :: ps, by simp [hp, hps]⟩
  have ht0q : t0.quantity = some (.known p0) := asNum_quantity hp0
  simp only [List.map_cons, hp0, hps] at hmix
  have hmT : mixedTys f (some p0) 0 (.num (.known p0) :: ps.map fun p => .num (.known p)) = true := by
    revert hr
    simp only [Bool.not_eq_true] at har
    simp only [funTy, e1', e2', e3', e4', e5', e6', Bool.false_or, Bool.or_false, List.map_cons, hp0, hps,
      List.head?_cons, Option.bind_some, ht0q, hw, har]
    repeat' split
    all_goals simp_all [Ty.isNum]
  exact hbase (.inl (by simpa [hq0, hmix] using hmT))

/-- **A function the check pass refuses**, of arguments it is sure of
holding values of their types, is refused. -/
theorem fun_refuses {f : String} {tys : List Ty} {vs : List Value} (hok : callOk f tys = true)
    (hr : (funTy f tys).2 = true) (hf : Both Faith tys vs)
    (hu : refusedUnseen f vs.length = false) : .refused ∈ funVal f vs := by
  by_cases hfo : f = "format"
  · subst hfo
    simp [funTy, arityWrong, argsWrong_free (f := "format") (fun i => by simp [numericArg])
      (fun i => by simp [wholeArg])] at hr
  simp only [callOk, Bool.or_eq_true, beq_iff_eq, hfo, false_or, List.all_eq_true] at hok
  have hs := hok
  have hfo' : (f == "format") = false := by simpa using hfo
  have hb : Both (fun t v => conforms v t = true) tys vs := hf.imp fun _ _ h => h.1
  have hlen := hb.length_eq'
  by_cases hfx : f = "fixed" ∨ f = "signed"
  · have hfx' : (f == "fixed" || f == "signed") = true := by rcases hfx with rfl | rfl <;> rfl
    have hn : vs.length = 2 ∨ vs.length = 3 := by
      rcases hfx with rfl | rfl <;> simp [refusedUnseen] at hu <;> omega
    cases hf with
    | nil => simp at hn
    | @cons t0 v0 ts vs' h0 b =>
      have h0 := h0.1
      simp only [funVal, hfo', hfx', Bool.false_eq_true, ite_false, ite_true]
      cases hq : v0.quantity.isSome
      · simp
      simp only [ite_true, List.mem_map]
      have hnum : t0.numberish = true := by
        rw [← quantity_numberish (hs t0 List.mem_cons_self) h0, hq]
      have htl : ts.length = vs'.length := by simpa using hlen
      have hn' : vs'.length = 1 ∨ vs'.length = 2 := by simp at hn; omega
      have har : arityWrong f (ts.length + 1) = false := by
        rcases hfx with rfl | rfl <;> simp [arityWrong] <;> omega
      have hr' : (argsWrong f 0 (t0 :: ts) || arityWrong f (ts.length + 1)) = true := by
        rcases hfx with rfl | rfl <;> simpa [funTy] using hr
      have hw : argsWrong f 1 ts = true := by
        rcases hfx with rfl | rfl <;> simpa [har, argsWrong, hnum, numericArg, wholeArg, Ty.measured] using hr'
      obtain ⟨w, hw', hne⟩ := counts_refused (f := f) 1 (fun j hj => by
          rcases hfx with rfl | rfl <;> simp [wholeArg, numericArg] <;> omega)
        hw (fun t ht => hs t (List.mem_cons_of_mem _ ht)) b
      exact ⟨.refused, wholes_refused vs' ⟨w, hw', hne⟩, rfl⟩
  have hfx' : (f == "fixed" || f == "signed") = false := by simp_all
  by_cases hfi : f = "fill"
  · subst hfi
    have hn : vs.length = 2 := by simpa [refusedUnseen] using hu
    cases hf with
    | nil => simp at hn
    | @cons t0 v0 _ _ h0 b =>
    cases b with
    | nil => simp at hn
    | @cons t1 v1 _ _ h1 b =>
    obtain ⟨h1, hf1⟩ := h1
    cases b with
    | cons _ _ => simp at hn
    | nil =>
      simp only [funVal]
      have hw : (!t1.numberish || t1.measured) = true := by
        simpa [funTy, arityWrong, argsWrong, numericArg, wholeArg] using hr
      have hs1 := hs t1 (by simp)
      have hv1 : v1 ≠ .int := by
        rintro rfl
        cases t1 with
        | int => simp [Ty.numberish, Ty.numeric, Ty.quantity, Ty.measured] at hw
        | num w =>
          cases w with
          | known u =>
            simp only [conforms, beq_iff_eq] at h1
            subst h1
            cases hf1 rfl
          | unknown => simp [Ty.settled] at hs1
        | either _ | unknown => simp [Ty.settled] at hs1
        | _ => simp [conforms] at h1
      cases v1 <;> simp_all
  have hfi' : (f == "fill") = false := by simpa using hfi
  by_cases hsc : f = "sin" ∨ f = "cos"
  · have hsc' : (f == "sin" || f == "cos") = true := by rcases hsc with rfl | rfl <;> rfl
    simp only [funVal, hfo', hfx', hfi', hsc', Bool.false_eq_true, ite_false, ite_true]
    cases hb with
    | nil => simp
    | @cons t0 v0 _ _ h0 b =>
    cases b with
    | cons _ _ => simp
    | nil =>
      have hsat : satisfies .angle t0 = false := by
        rcases hsc with rfl | rfl <;> simpa [funTy, arityWrong, argsWrong_free (f := "sin")
          (fun i => by simp [numericArg]) (fun i => by simp [wholeArg]),
          argsWrong_free (f := "cos") (fun i => by simp [numericArg]) (fun i => by simp [wholeArg])] using hr
      have := angle_refused (hs t0 (by simp)) hsat h0
      cases v0 <;> simp_all
  exact generic_refuses (by simp_all [generic]) hs hr hb

theorem wholes_some_or : (vs : List Value) → .ok true ∈ wholes vs ∨ .refused ∈ wholes vs
  | [] => by simp [wholes]
  | v :: vs => by
    cases v
    case int =>
      rcases wholes_some_or vs with h | h <;> simp [wholes, h]
    all_goals simp [wholes]

/-- A function's outcomes have a value, or a refusal. -/
theorem funVal_some_or (f : String) (vs : List Value) (hfull : ∀ v ∈ vs, v.Full) :
    (∃ v, .ok v ∈ funVal f vs ∧ v.Full) ∨ .refused ∈ funVal f vs := by
  unfold funVal
  split
  · refine .inl ⟨_, List.mem_singleton_self _, ?_⟩; exact .other rfl
  split
  · split
    · rename_i v rest
      split
      · rcases wholes_some_or rest with h | h
        · exact .inl ⟨.str "", List.mem_map.2 ⟨_, h, rfl⟩, .other rfl⟩
        · exact .inr (List.mem_map.2 ⟨_, h, rfl⟩)
      · simp
    · simp
  split
  · split
    · rename_i v
      refine .inl ⟨.list [v], by simp, .list (by simp) ?_⟩
      intro x hx
      simp only [List.mem_singleton] at hx
      subst hx
      exact hfull _ (by simp)
    · simp
  split
  · split
    · split
      · refine .inl ⟨_, List.mem_singleton_self _, ?_⟩; exact .other rfl
      · simp
    · simp
  dsimp only
  repeat' split
  all_goals first
    | exact .inr (List.mem_singleton_self _)
    | (refine .inl ⟨_, List.mem_cons_self, ?_⟩; exact .other rfl)

/-- A function the check pass says nothing of, of arguments it is sure of
holding values of their types with an element in every list, has a value,
with the same. -/
theorem fun_some {f : String} {tys : List Ty} {vs : List Value} (hok : callOk f tys = true)
    (hn : (funTy f tys).2 = false) (hb : Both (fun t v => conforms v t = true) tys vs)
    (hfull : ∀ v ∈ vs, v.Full) : ∃ v, .ok v ∈ funVal f vs ∧ v.Full := by
  rcases funVal_some_or f vs hfull with h | h
  · exact h
  · rcases fun_sound hok hn hb _ h with h' | ⟨_, h', _⟩ <;> cases h'

theorem synth_call (env : List (String × Ty)) (f : String) (args : List Expr) :
    synth env (.call f args) = ((funTy f (args.map fun e => (synth env e).1)).1,
      args.any (fun e => (synth env e).2) || (funTy f (args.map fun e => (synth env e).1)).2) := by
  rw [synth]
  simp [Function.comp_def]

theorem plain_call (env : List (String × Ty)) (f : String) (args : List Expr) :
    (Expr.call f args).plain env = (args.all (Expr.plain env) &&
      (args.any (fun e => (synth env e).2) || callOk f (args.map fun e => (synth env e).1))) := by
  rw [Expr.plain]
  simp [Function.comp_def]

theorem evalAll_call (tys : List (String × Ty)) (vals : List (String × Value)) (f : String) (args : List Expr) :
    evalAll tys vals (.call f args) = heldAll (synth tys (.call f args)).1 (if refusedUnseen f args.length then [.refused]
      else (outcomesOfList (args.map (evalAll tys vals))).flatMap (·.bind (funVal f))) := by
  rw [evalAll]
  simp

theorem unseen_of_arity {f : String} {n : Nat} (h : arityWrong f n = false) : refusedUnseen f n = false := by
  unfold arityWrong at h
  unfold refusedUnseen
  by_cases h1 : f = "format" <;> by_cases h2 : f = "fixed" <;> by_cases h3 : f = "signed" <;>
    by_cases h4 : f = "fill" <;> simp_all <;> omega

/-! ## Names the evaluator resolves -/

theorem bound_holds (n : String) : holds (boundVal n) (boundTy n) = true := by
  unfold boundVal boundTy
  split
  · simp [holds, Unit.sameQuantity]
  · split
    · decide +kernel
    · split <;> simp [holds]

theorem bound_full (n : String) : (boundVal n).Full := by
  unfold boundVal
  split
  · exact .other rfl
  · split
    · refine .record fun p hp => ?_
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
      rcases hp with rfl | rfl | rfl
      · exact .other rfl
      · exact .other rfl
      · refine .record fun p hp => ?_
        simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
        rcases hp with rfl | rfl | rfl | rfl <;> exact .other rfl
    · split <;> exact .other rfl

/-- A settled type a string is of is one of strings. -/
theorem str_text {t : Ty} {s : String} (hs : t.settled = true) (h : conforms (.str s) t = true) :
    t.isText = true := by
  cases t with
  | num u => cases u <;> simp_all [Ty.settled, conforms]
  | _ => simp_all [Ty.settled, conforms, Ty.isText]

theorem lit_value {s : String} {v : Value} (h : conforms v (.lit s) = true) : v = .str s := by
  cases v <;> simp_all [conforms]

theorem slotAt_plain {env : List (String × Ty)} {i : Expr} (hp : (Expr.slotAt i).plain env = true) :
    i.plain env = true ∧ ((synth env i).2 = true ∨ (∃ s, (synth env i).1 = .lit s) ∨
      ((synth env i).1.settled = true ∧ (synth env i).1.isText = false)) := by
  rcases hsi : synth env i with ⟨ti, ri⟩
  simp only [Expr.plain, hsi, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at hp
  refine ⟨hp.1, ?_⟩
  rcases hp.2 with (h | h) | h
  · exact .inl h
  · cases ti <;> simp_all
  · exact .inr (.inr h)

/-- A slot named by a string of known text: the slot's type. -/
theorem synth_slotAt_lit {env : List (String × Ty)} {i : Expr} {s : String} {r : Bool}
    (h : synth env i = (.lit s, r)) :
    synth env (.slotAt i) = match env.lookup (entryName "model" s) with
      | some t => (t, r)
      | none => (.unknown, true) := by
  rw [synth.eq_def]
  simp only [h]
  cases hl : env.lookup (entryName "model" s) <;> simp [Ty.isText, Ty.lits, hl]

/-- A slot named by what is no string: refused. -/
theorem synth_slotAt_unnamed {env : List (String × Ty)} {i : Expr} {t : Ty} {r : Bool}
    (h : synth env i = (t, r)) (hs : t.settled = true) (ht : t.isText = false) :
    synth env (.slotAt i) = (.unknown, true) := by
  rw [synth.eq_def]
  simp only [h]
  cases t <;> simp_all [Ty.settled]

theorem slotAt_snd {env : List (String × Ty)} {i : Expr} (h : (synth env i).2 = true) :
    (synth env (.slotAt i)).2 = true := by
  rcases hsi : synth env i with ⟨ti, ri⟩
  rw [hsi] at h
  simp only at h
  subst h
  rw [synth.eq_def]
  simp only [hsi]
  repeat' split
  all_goals simp

/-- What `synth` says of a string with holes, none a stray word. -/
theorem synth_text {env : List (String × Ty)} {hs : List Expr} (h : hs.any (·.stray env) = false) :
    synth env (.text hs) = (.str, hs.attach.any fun x => (synth env x.1).2) := by
  rw [synth.eq_def]
  simp [h, List.any_map, Function.comp_def]

/-- A slot the check pass says nothing of, in a plain expression, is named
by a string of known text, which names a slot. -/
theorem slotAt_quiet {env : List (String × Ty)} {i : Expr} (hp : (Expr.slotAt i).plain env = true)
    (hr : (synth env (.slotAt i)).2 = false) :
    ∃ s t, synth env i = (.lit s, false) ∧ env.lookup (entryName "model" s) = some t ∧
      synth env (.slotAt i) = (t, false) := by
  obtain ⟨-, hc⟩ := slotAt_plain hp
  rcases hsi : synth env i with ⟨ti, ri⟩
  rw [hsi] at hc
  cases ri with
  | true =>
    have := slotAt_snd (env := env) (i := i) (by simp [hsi])
    simp [hr] at this
  | false =>
    rcases hc with h | ⟨s, h⟩ | ⟨h1, h2⟩
    · simp at h
    · simp only at h
      subst h
      rw [synth_slotAt_lit hsi] at hr ⊢
      cases ht : env.lookup (entryName "model" s) with
      | none => simp [ht] at hr
      | some t => exact ⟨s, t, rfl, ht, by simp⟩
    · rw [synth_slotAt_unnamed hsi h1 h2] at hr
      simp at hr

/-! ## T1 -/

/-- **T1 of an expression.** Every run of a plain expression the check pass
says nothing of, its names holding values of their types, gives a value of
the type the check pass gave it, or is refused for a magnitude. -/
theorem expr_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false →
    ∀ o ∈ evalAll tys vals e, Good (synth tys e).1 o
  | .int, _, _ => by simp [evalAll, synth, Good, holds]
  | .num u, _, _ => by simp [evalAll, synth, Good, holds, Unit.sameQuantity]
  | .str _, _, _ => by simp [evalAll, synth, Good, holds]
  | .bool, _, _ => by simp [evalAll, synth, Good, holds]
  | .hex, _, _ => by simp [evalAll, synth, Good, holds]
  | .var n, _, _ => by
    have h := henv n
    simp only [evalAll, synth, List.mem_singleton, forall_eq]
    cases ht : tys.lookup n <;> cases hv : vals.lookup n <;> simp only [ht, hv] at h <;>
      first | (simp [Good, h]; done) | simp [Good, bound_holds n]
  | .list es, hp, hr => by
    have hw := synth_wf tys htys _ hp
    simp only [evalAll]
    refine held_good hw ?_
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (x : {e // e ∈ es}) a => holds a (synth tys x.1).1 = true)
      (fun x => evalAll tys vals x.1) es.attach
      (fun ⟨e, he⟩ _ o ho => expr_sound tys vals henv htys e (hp.2 e he) (by simpa using hr e he) o ho)
      o' ho' with rfl | ⟨as, rfl, h⟩
    · exact .inl rfl
    · refine .inr ⟨_, rfl, ?_⟩
      simp only [conforms, List.all_eq_true]
      intro a ha
      obtain ⟨⟨e, he⟩, hem, hea⟩ := h.right ha
      refine conforms_joinAll (t := (synth tys e).1) ?_ (holds_conforms _ _ hea)
      simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists, Function.comp_apply]
      exact ⟨e, he, rfl⟩
  | .tuple es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (x : {e // e ∈ es}) a => holds a (synth tys x.1).1 = true)
      (fun x => evalAll tys vals x.1) es.attach
      (fun ⟨e, he⟩ _ o ho => expr_sound tys vals henv htys e (hp.2 e he) (by simpa using hr e he) o ho)
      o' ho' with rfl | ⟨as, rfl, h⟩
    · exact .inl rfl
    · exact .inr ⟨_, rfl, by simpa [Function.comp_def] using tuple_holds h⟩
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good
      (R := fun (x : {p // p ∈ fs}) (q : String × Value) => q.1 = x.1.1 ∧ holds q.2 (synth tys x.1.2).1 = true)
      (fun x => (evalAll tys vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
      (fun ⟨p, hpm⟩ _ o ho => by
        simp only [List.mem_map] at ho
        obtain ⟨o2, ho2, rfl⟩ := ho
        rcases expr_sound tys vals henv htys p.2 (hp.2 p hpm) (by simpa using hr p hpm) o2 ho2 with
          rfl | ⟨v, rfl, hv⟩
        · exact .inl rfl
        · exact .inr ⟨(p.1, v), rfl, rfl, hv⟩)
      o' ho' with rfl | ⟨kvs, rfl, h⟩
    · exact .inl rfl
    · refine .inr ⟨_, rfl, ?_⟩
      have hn : (fs.attach.map fun x => x.1.1).Nodup := by
        rw [List.attach_map_val (f := Prod.fst)]; exact hp.1
      have := record_holds (key := fun x : {p // p ∈ fs} => x.1.1) (f := fun x => (synth tys x.1.2).1) hn h
      simpa [Function.comp_def] using this
  | .field e k, hp, hr => by
    have hw := synth_wf tys htys _ hp
    simp only [evalAll]
    refine held_good hw ?_
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hft : fieldTy te k with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hft, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨rfl, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have ih := fun o ho => (expr_sound tys vals henv htys e hp.1 (by simp [hse]) o ho).loose
    rw [hse] at ih
    exact loose_flatMap ih fun v hv => field_sound hc.1 hft hv
  | .index e i, hp, hr => by
    have hw := synth_wf tys htys _ hp
    simp only [evalAll]
    refine held_good hw ?_
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rcases hit : indexTy te ti with ⟨u, r⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, hit, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have hsnd := indexTy_snd te ti
    rw [hit] at hsnd
    simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hsnd
    have ihe := fun o ho => (expr_sound tys vals henv htys e hp.1.1 (by simp [hse]) o ho).loose
    have ihi := fun o ho => (expr_sound tys vals henv htys i hp.1.2 (by simp [hsi]) o ho).loose
    rw [hse] at ihe
    rw [hsi] at ihi
    apply loose_flatMap ihi
    intro vi hvi
    rw [index_int hc.2 (by simpa using hsnd.1) hvi]
    intro o ho
    simp only [List.mem_cons] at ho
    rcases ho with rfl | ho
    · exact .inl rfl
    · refine loose_flatMap ihe (fun v hv => ?_) o ho
      have := index_sound (i := ti) hc.1 hsnd.2 hv
      rwa [hit] at this
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr ⊢
    obtain ⟨⟨⟨rfl, rfl⟩, hna⟩, hnb⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have iha := expr_sound tys vals henv htys a hp.1.1 (by simp [hsa])
    have ihb := expr_sound tys vals henv htys b hp.1.2 (by simp [hsb])
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll]
    refine good_bind iha fun va hva => ?_
    rw [quantity_numberish hc.1 (holds_conforms _ _ hva), hna, ite_eq_left rfl]
    refine good_bind ihb fun vb hvb => ?_
    rw [quantity_numberish hc.2 (holds_conforms _ _ hvb), hnb, ite_eq_left rfl]
    simp [Good, holds]
  | .tag n args, hp, hr => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (x : {e // e ∈ args}) a => holds a (synth tys x.1).1 = true)
      (fun x => evalAll tys vals x.1) args.attach
      (fun ⟨e, he⟩ _ o ho => expr_sound tys vals henv htys e (hp e he) (by simpa using hr e he) o ho)
      o' ho' with rfl | ⟨as, rfl, h⟩
    · exact .inl rfl
    · exact .inr ⟨_, rfl, by simpa [Function.comp_def] using tag_holds (n := n) h⟩
  | .call f args, hp, hr => by
    have hw := synth_wf tys htys _ hp
    rw [evalAll_call]
    refine held_good hw ?_
    rw [plain_call] at hp
    rw [synth_call] at hr
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.all_eq_true, List.any_eq_true, Bool.or_eq_false_iff,
      List.any_eq_false] at hp hr
    have hok := hp.2.resolve_left (by simpa using hr.1)
    have hlen : (args.map fun e => (synth tys e).1).length = args.length := by simp
    rw [synth_call, ite_eq_right (by simp [unseen_of_arity (hlen ▸ (funTy_said hr.2).2)])]
    intro o ho
    simp only [List.mem_flatMap] at ho
    obtain ⟨o', ho', ho⟩ := ho
    rcases outcomesOfList_good (R := fun e a => conforms a (synth tys e).1 = true) (evalAll tys vals) args
      (fun e he o ho => (expr_sound tys vals henv htys e (hp.1 e he) (by simpa using hr.1 e he) o ho).loose) o' ho' with
      rfl | ⟨vs, rfl, hb⟩
    · simp only [Outcome.bind_past, List.mem_singleton] at ho
      exact .inl ho
    · exact fun_sound hok hr.2 (Both.map_left (g := fun e => (synth tys e).1) hb) o ho
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨rfl, rfl⟩ := hr
    have hab := hp.2.resolve_left (by simp)
    have ih := expr_sound tys vals henv htys e hp.1 (by simp [hse])
    rw [hse] at ih
    simp only [evalAll]
    refine good_bind ih fun v hv o ho => ?_
    obtain ⟨r, hr', hc⟩ := unary_holds hab hv hut
    simp only [hr', Outcome.ofOption_some, List.mem_cons] at ho
    rcases ho with rfl | ho
    · exact .inr ⟨r, rfl, hc⟩
    · split at ho <;> simp_all [Good]
  | .binary op a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rcases hbt : binTy op ta tb with ⟨t, rt⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, hbt, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    obtain ⟨⟨hop, hta⟩, htb⟩ := hc.resolve_left (by simp)
    have iha := expr_sound tys vals henv htys a hpa (by simp [hsa])
    have ihb := expr_sound tys vals henv htys b hpb (by simp [hsb])
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll]
    refine good_bind iha fun va hva => ?_
    by_cases hl : (op == "and" || op == "or") = true
    · -- Both sides are booleans, and so is the answer.
      have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, hbb⟩ := hb'
      simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hbb
      obtain ⟨rfl, rfl⟩ := boolish_ab hta hbb.1 (holds_conforms _ _ hva)
      simp only [hl, ite_true]
      intro o ho
      simp only [List.mem_cons] at ho
      rcases ho with rfl | ho
      · exact .inr ⟨.bool, rfl, by simp [holds]⟩
      · refine good_bind ihb (fun vb hvb => ?_) o ho
        obtain ⟨rfl, rfl⟩ := boolish_ab htb hbb.2 (holds_conforms _ _ hvb)
        simp [Good, holds]
    · rw [ite_eq_right hl]
      refine good_bind ihb fun vb hvb o ho => ?_
      obtain ⟨r, hr', hc, _⟩ := ab_binary_holds op (op_of_plain hop hl) ta tb t va vb hta htb hbt hva hvb
      simp only [hr', Outcome.ofOption_some, List.mem_cons] at ho
      rcases ho with rfl | ho
      · exact .inr ⟨r, rfl, hc⟩
      · split at ho <;> simp_all [Good]
  | .cond c a b, hp, hr => by
    have hw := synth_wf tys htys _ hp
    simp only [evalAll]
    refine held_good hw ?_
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr ⊢
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, hbool⟩ := hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    have htc := hc.resolve_left (by simp)
    have ihc := fun o ho => (expr_sound tys vals henv htys c hpc (by simp [hsc]) o ho).loose
    have iha := expr_sound tys vals henv htys a hpa (by simp [hsa])
    have ihb := expr_sound tys vals henv htys b hpb (by simp [hsb])
    rw [hsc] at ihc
    rw [hsa] at iha
    rw [hsb] at ihb
    refine loose_flatMap ihc fun vc hvc => ?_
    obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hvc
    intro o ho
    simp only [ite_true, List.mem_append] at ho
    rcases ho with ho | ho
    · rcases iha o ho with rfl | ⟨v, rfl, hv⟩
      · exact .inl rfl
      · exact .inr ⟨v, rfl, conforms_join_left v ta tb (holds_conforms _ _ hv)⟩
    · rcases ihb o ho with rfl | ⟨v, rfl, hv⟩
      · exact .inl rfl
      · exact .inr ⟨v, rfl, conforms_join_right v ta tb (holds_conforms _ _ hv)⟩
  | .entry root k, _, hr => by
    have h := henv (entryName root k)
    simp only [evalAll, synth, List.mem_singleton, forall_eq] at hr ⊢
    cases ht : tys.lookup (entryName root k) <;> cases hv : vals.lookup (entryName root k) <;>
      simp only [ht, hv] at h hr ⊢
    · simp at hr
    · simp [Good, h]
  | .slotAt i, hp, hr => by
    have hw := synth_wf tys htys _ hp
    simp only [evalAll]
    refine held_good hw ?_
    obtain ⟨s, t, hsi, ht, hst⟩ := slotAt_quiet hp hr
    have ih := fun o ho => (expr_sound tys vals henv htys i (slotAt_plain hp).1 (by simp [hsi]) o ho).loose
    rw [hsi] at ih
    rw [hst]
    refine loose_flatMap ih fun v hv => ?_
    obtain rfl := lit_value hv
    have h := henv (entryName "model" s)
    rw [ht] at h
    cases hw : vals.lookup (entryName "model" s) with
    | none => simp [hw] at h
    | some w =>
      simp only [hw] at h
      simp [hw, Loose, holds_conforms _ _ h]
  | .text hs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall,
      Bool.not_eq_true'] at hp
    rw [synth_text hp.2] at hr ⊢
    simp only [List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (_ : {e // e ∈ hs}) (_ : Value) => True)
      (fun x => evalAll tys vals x.1) hs.attach
      (fun ⟨e, he⟩ _ o ho => by
        rcases expr_sound tys vals henv htys e (hp.1 e he) (by simpa using hr e he) o ho with rfl | ⟨v, rfl, _⟩
        · exact .inl rfl
        · exact .inr ⟨v, rfl, trivial⟩)
      o' ho' with rfl | ⟨as, rfl, _⟩
    · exact .inl rfl
    · exact .inr ⟨_, rfl, by simp [holds]⟩
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)

/-! ## No false alarm -/

theorem good_holds {t : Ty} {v : Value} (h : Good t (.ok v)) : holds v t = true := by
  rcases h with h | ⟨w, h, hc⟩
  · cases h
  · cases h; exact hc

theorem good_ok {t : Ty} {v : Value} (h : Good t (.ok v)) : conforms v t = true :=
  holds_conforms v t (good_holds h)

theorem full_scalar {v : Value} (h : v.isCompound = false) : v.Full := .other h

theorem unaryVal_scalar {op : String} {v r : Value} (h : unaryVal op v = some r) : r.isCompound = false := by
  cases v <;> simp only [unaryVal, reduceCtorEq] at h <;> split at h <;> cases h <;> rfl

/-- A field the check pass types, of a value of the type it is asked of
with an element in every list, is a value of the same. -/
theorem field_some {t u : Ty} {k : String} {v : Value} (hs : t.settled = true)
    (hft : fieldTy t k = (u, false)) (hv : conforms v t = true) (hfull : v.Full) :
    ∃ w, .ok w ∈ fieldVal v k ∧ w.Full := by
  cases t with
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    rename_i kvs
    simp only [Bool.and_eq_true] at hv
    cases hl : fs.lookup k with
    | none => simp [fieldTy, hl] at hft
    | some u' =>
      obtain ⟨x, hx, _⟩ := (Option.any_eq_true _ _).1 (allConform_lookup kvs k u' fs hv.2 hl)
      refine ⟨x, by simp [fieldVal, hx], ?_⟩
      cases hfull with
      | record h => exact h _ (mem_of_lookup hx)
      | other h => simp [Value.isCompound] at h
  | material =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> cases hft
    exact ⟨.str "", by simp_all [fieldVal], .other rfl⟩
  | range =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> cases hft
    exact ⟨.num .none, by simp_all [fieldVal], .other rfl⟩
  | finish =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    repeat' split at hft
    all_goals cases hft
    all_goals first
      | (refine ⟨.colour, ?_, .other rfl⟩; simp_all [fieldVal]; done)
      | (refine ⟨.material, ?_, .other rfl⟩; simp_all [fieldVal])
  | num u => cases u <;> simp_all [fieldTy]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [fieldTy] at hft

/-- What may be indexed, of a value with an element in every list, has an
element. -/
theorem index_some {t : Ty} {v : Value} (hs : t.settled = true) (hb : t.indexable = true)
    (hv : conforms v t = true) (hfull : v.Full) : ∃ w, .ok w ∈ indexVal v ∧ w.Full := by
  cases t with
  | list u =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    cases hfull with
    | list hne h =>
      obtain ⟨x, hx⟩ := List.exists_mem_of_ne_nil _ hne
      exact ⟨x, by simp [indexVal, hx], h x hx⟩
    | other h => simp [Value.isCompound] at h
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.indexable, Ty.elem] at hb

theorem widened_list_inv {v : Value} {ys : List Value} (h : v.widened = .list ys) :
    ∃ xs, v = .list xs ∧ ys = xs.map Value.widened := by
  cases v <;> simp at h <;> (try simp [Value.widened] at h)
  exact ⟨_, rfl, h.symm⟩

theorem widened_tuple_inv {v : Value} {ys : List Value} (h : v.widened = .tuple ys) :
    ∃ xs, v = .tuple xs ∧ ys = xs.map Value.widened := by
  cases v <;> simp at h <;> (try simp [Value.widened] at h)
  exact ⟨_, rfl, h.symm⟩

theorem widened_record_inv {v : Value} {gs : List (String × Value)} (h : v.widened = .record gs) :
    ∃ fs, v = .record fs ∧ gs = fs.map fun p => (p.1, p.2.widened) := by
  cases v <;> simp at h <;> (try simp [Value.widened] at h)
  exact ⟨_, rfl, h.symm⟩

theorem widened_call_inv {v : Value} {n : String} {ys : List Value} (h : v.widened = .call n ys) :
    ∃ xs, v = .call n xs ∧ ys = xs.map Value.widened := by
  cases v <;> simp at h <;> (try simp [Value.widened] at h)
  obtain ⟨rfl, h⟩ := h
  exact ⟨_, rfl, h.symm⟩

/-- Of two lists alike widened, each element of the second is one of the
first, alike widened. -/
theorem map_widened_mem {xs ys : List Value} (h : xs.map Value.widened = ys.map Value.widened) {y : Value}
    (hy : y ∈ ys) : ∃ x ∈ xs, x.widened = y.widened := by
  obtain ⟨i, hi, rfl⟩ := List.mem_iff_getElem.1 hy
  have hl : xs.length = ys.length := by simpa using congrArg List.length h
  refine ⟨xs[i], List.getElem_mem _, ?_⟩
  have := congrArg (·[i]?) h
  simpa [List.getElem?_map, hi, hl ▸ hi] using this

/-- **Every list in a value has an element**, of a value alike widened to
one whose every list does: so of one held as a type. -/
theorem full_widened : (v w : Value) → v.Full → v.widened = w.widened → w.Full
  | v, w, hv, h => by
    cases w with
    | list ys =>
      simp only [Value.widened_list] at h
      obtain ⟨xs, rfl, hxs⟩ := widened_list_inv h
      cases hv with
      | list hne hall =>
        refine .list ?_ fun y hy => ?_
        · intro he; subst he; simp at hxs; exact hne hxs
        · obtain ⟨x, hx, hxy⟩ := map_widened_mem hxs.symm hy
          have := List.sizeOf_lt_of_mem hx
          exact full_widened x y (hall x hx) hxy
      | other hc => simp [Value.isCompound] at hc
    | record gs =>
      simp only [Value.widened_record] at h
      obtain ⟨fs, rfl, hfs⟩ := widened_record_inv h
      cases hv with
      | record hall =>
        refine .record fun q hq => ?_
        have hm : (q.1, q.2.widened) ∈ fs.map fun p => (p.1, p.2.widened) := hfs ▸ List.mem_map.2 ⟨q, hq, rfl⟩
        obtain ⟨p, hp, he⟩ := List.mem_map.1 hm
        simp only [Prod.mk.injEq] at he
        have : sizeOf p.2 < sizeOf (Value.record fs) := by
          have := List.sizeOf_lt_of_mem hp; cases p; simp_all; omega
        exact full_widened p.2 q.2 (hall p hp) he.2
      | other hc => simp [Value.isCompound] at hc
    | tuple ys =>
      simp only [Value.widened_tuple] at h
      obtain ⟨xs, rfl, hxs⟩ := widened_tuple_inv h
      cases hv with
      | tuple hall =>
        refine .tuple fun y hy => ?_
        obtain ⟨x, hx, hxy⟩ := map_widened_mem hxs.symm hy
        have := List.sizeOf_lt_of_mem hx
        exact full_widened x y (hall x hx) hxy
      | other hc => simp [Value.isCompound] at hc
    | call n ys =>
      simp only [Value.widened_call] at h
      obtain ⟨xs, rfl, hxs⟩ := widened_call_inv h
      cases hv with
      | call hall =>
        refine .call fun y hy => ?_
        obtain ⟨x, hx, hxy⟩ := map_widened_mem hxs.symm hy
        have := List.sizeOf_lt_of_mem hx
        exact full_widened x y (hall x hx) hxy
      | other hc => simp [Value.isCompound] at hc
    | _ => exact .other rfl
termination_by v => sizeOf v

theorem heldAs_full {v : Value} (t : Ty) (h : v.Full) : (heldAs v t).Full :=
  full_widened v _ h (heldAs_widened v t).symm

theorem ok_heldAll {v : Value} {os : List (Outcome Value)} (t : Ty) (h : .ok v ∈ os) : .ok (heldAs v t) ∈ heldAll t os :=
  List.mem_map.2 ⟨_, h, rfl⟩

/-- A plain expression the check pass says nothing of has a value among its
outcomes, with an element in every list, of names holding the same. -/
theorem expr_some (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false → ∃ v, .ok v ∈ evalAll tys vals e ∧ v.Full
  | .int, _, _ => ⟨.int, by simp [evalAll], .other rfl⟩
  | .num u, _, _ => ⟨.num u, by simp [evalAll], .other rfl⟩
  | .str s, _, _ => ⟨.str s, by simp [evalAll], .other rfl⟩
  | .bool, _, _ => ⟨.bool, by simp [evalAll], .other rfl⟩
  | .hex, _, _ => ⟨.colour, by simp [evalAll], .other rfl⟩
  | .var n, _, _ => by
    refine ⟨(vals.lookup n).getD (boundVal n), by simp [evalAll], ?_⟩
    cases hv : vals.lookup n with
    | some v => exact hfull n v hv
    | none => exact bound_full n
  | .list es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨as, has, h⟩ := outcomesOfList_some (R := fun (_ : {e // e ∈ es}) (a : Value) => a.Full)
      (fun x => evalAll tys vals x.1) es.attach
      (fun ⟨e, he⟩ _ => expr_some tys vals henv htys hfull e (hp.2 e he) (by simpa using hr e he))
    have hf : (Value.list as).Full := by
      refine .list ?_ ?_
      · intro hn
        have := h.length_eq
        cases es with
        | nil => exact hp.1 rfl
        | cons => simp [hn] at this
      · intro a ha
        obtain ⟨_, _, r⟩ := h.right ha
        exact r
    exact ⟨_, by simp only [evalAll]; exact ok_heldAll _ (List.mem_map.2 ⟨_, has, rfl⟩), heldAs_full _ hf⟩
  | .tuple es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨as, has, h⟩ := outcomesOfList_some (R := fun (_ : {e // e ∈ es}) (a : Value) => a.Full)
      (fun x => evalAll tys vals x.1) es.attach
      (fun ⟨e, he⟩ _ => expr_some tys vals henv htys hfull e (hp.2 e he) (by simpa using hr e he))
    refine ⟨.tuple as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .tuple ?_⟩
    intro a ha
    obtain ⟨_, _, r⟩ := h.right ha
    exact r
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨kvs, has, h⟩ := outcomesOfList_some
      (R := fun (_ : {p // p ∈ fs}) (q : String × Value) => q.2.Full)
      (fun x => (evalAll tys vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
      (fun ⟨p, hpm⟩ _ => by
        obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull p.2 (hp.2 p hpm) (by simpa using hr p hpm)
        exact ⟨(p.1, v), List.mem_map.2 ⟨_, hv, rfl⟩, hf⟩)
    refine ⟨.record kvs, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .record ?_⟩
    intro q hq
    obtain ⟨_, _, r⟩ := h.right hq
    exact r
  | .field e k, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hft : fieldTy te k with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hft, Bool.or_eq_false_iff] at hr
    obtain ⟨rfl, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull e hp.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv htys e hp.1 (by simp [hse]) _ hv)
    rw [hse] at hcv
    obtain ⟨w, hw, hwf⟩ := field_some hc.1 hft hcv hf
    exact ⟨_, by simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hv, hw⟩), heldAs_full _ hwf⟩
  | .index e i, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rcases hit : indexTy te ti with ⟨u, r⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, hit, Bool.or_eq_false_iff] at hr
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have hsnd := indexTy_snd te ti
    rw [hit] at hsnd
    simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hsnd
    obtain ⟨vi, hvi, _⟩ := expr_some tys vals henv htys hfull i hp.1.2 (by simp [hsi])
    have hci := good_ok (expr_sound tys vals henv htys i hp.1.2 (by simp [hsi]) _ hvi)
    rw [hsi] at hci
    have hint := index_int hc.2 (by simpa using hsnd.1) hci
    subst hint
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull e hp.1.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv htys e hp.1.1 (by simp [hse]) _ hv)
    rw [hse] at hcv
    obtain ⟨w, hw, hwf⟩ := index_some hc.1 hsnd.2 hcv hf
    refine ⟨_, ?_, heldAs_full (synth tys (.index e i)).1 hwf⟩
    simp only [evalAll]
    refine ok_heldAll _ ?_
    simp only [List.mem_flatMap]
    exact ⟨_, hvi, by simp only [Outcome.bind_ok, List.mem_cons, List.mem_flatMap]; exact .inr ⟨_, hv, hw⟩⟩
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr
    obtain ⟨⟨⟨rfl, rfl⟩, hna⟩, hnb⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    obtain ⟨va, hva, _⟩ := expr_some tys vals henv htys hfull a hp.1.1 (by simp [hsa])
    obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv htys hfull b hp.1.2 (by simp [hsb])
    have hca := good_ok (expr_sound tys vals henv htys a hp.1.1 (by simp [hsa]) _ hva)
    have hcb := good_ok (expr_sound tys vals henv htys b hp.1.2 (by simp [hsb]) _ hvb)
    rw [hsa] at hca
    rw [hsb] at hcb
    refine ⟨.range, ?_, .other rfl⟩
    simp only [evalAll, List.mem_flatMap]
    refine ⟨_, hva, ?_⟩
    rw [Outcome.bind_ok, quantity_numberish hc.1 hca, hna, ite_eq_left rfl, List.mem_flatMap]
    refine ⟨_, hvb, ?_⟩
    rw [Outcome.bind_ok, quantity_numberish hc.2 hcb, hnb, ite_eq_left rfl]
    exact List.mem_singleton_self _
  | .tag n args, hp, hr => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨as, has, h⟩ := outcomesOfList_some (R := fun (_ : {e // e ∈ args}) (a : Value) => a.Full)
      (fun x => evalAll tys vals x.1) args.attach
      (fun ⟨e, he⟩ _ => expr_some tys vals henv htys hfull e (hp e he) (by simpa using hr e he))
    refine ⟨.call n as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .call ?_⟩
    intro a ha
    obtain ⟨_, _, r⟩ := h.right ha
    exact r
  | .call f args, hp, hr => by
    rw [plain_call] at hp
    rw [synth_call] at hr
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.all_eq_true, List.any_eq_true, Bool.or_eq_false_iff,
      List.any_eq_false] at hp hr
    have hok := hp.2.resolve_left (by simpa using hr.1)
    have hlen : (args.map fun e => (synth tys e).1).length = args.length := by simp
    obtain ⟨vs, hvs, hb⟩ := outcomesOfList_some
      (R := fun e a => conforms a (synth tys e).1 = true ∧ a.Full) (evalAll tys vals) args
      (fun e he => by
        have hre : (synth tys e).2 = false := by simpa using hr.1 e he
        obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull e (hp.1 e he) hre
        exact ⟨v, hv, good_ok (expr_sound tys vals henv htys e (hp.1 e he) hre _ hv), hf⟩)
    obtain ⟨v, hv, hfv⟩ := fun_some hok hr.2
      (Both.map_left (g := fun e => (synth tys e).1) (hb.imp fun _ _ h => h.1))
      (fun a ha => by obtain ⟨_, _, h⟩ := hb.right ha; exact h.2)
    refine ⟨_, ?_, heldAs_full (synth tys (.call f args)).1 hfv⟩
    rw [evalAll_call]
    refine ok_heldAll _ ?_
    rw [ite_eq_right (by simp [unseen_of_arity (hlen ▸ (funTy_said hr.2).2)])]
    exact List.mem_flatMap.2 ⟨_, hvs, by simpa using hv⟩
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr
    obtain ⟨rfl, rfl⟩ := hr
    have hab := hp.2.resolve_left (by simp)
    obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e hp.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv htys e hp.1 (by simp [hse]) _ hv)
    rw [hse] at hcv
    obtain ⟨r, hr', _⟩ := unary_sound hab hcv hut
    refine ⟨r, ?_, .other (unaryVal_scalar hr')⟩
    simp only [evalAll, List.mem_flatMap]
    exact ⟨_, hv, by simp [hr']⟩
  | .binary op a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rcases hbt : binTy op ta tb with ⟨t, rt⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, hbt, Bool.or_eq_false_iff] at hr
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    obtain ⟨⟨hop, hta⟩, htb⟩ := hc.resolve_left (by simp)
    obtain ⟨va, hva, _⟩ := expr_some tys vals henv htys hfull a hpa (by simp [hsa])
    obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv htys hfull b hpb (by simp [hsb])
    have hca := good_ok (expr_sound tys vals henv htys a hpa (by simp [hsa]) _ hva)
    have hcb := good_ok (expr_sound tys vals henv htys b hpb (by simp [hsb]) _ hvb)
    rw [hsa] at hca
    rw [hsb] at hcb
    simp only [evalAll, List.mem_flatMap]
    by_cases hl : (op == "and" || op == "or") = true
    · have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, hbb⟩ := hb'
      simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hbb
      obtain ⟨rfl, rfl⟩ := boolish_ab hta hbb.1 hca
      exact ⟨.bool, ⟨_, hva, by simp [hl]⟩, .other rfl⟩
    · obtain ⟨r, hr', _, hs⟩ := ab_binary_sound op (op_of_plain hop hl) ta tb t va vb hta htb hbt hca hcb
      refine ⟨r, ⟨_, hva, ?_⟩, .other hs⟩
      rw [Outcome.bind_ok, ite_eq_right hl, List.mem_flatMap]
      exact ⟨_, hvb, by simp [hr']⟩
  | .cond c a b, hp, hr => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, hbool⟩ := hr
    obtain ⟨⟨⟨hpc, hpa⟩, _⟩, hc⟩ := hp
    have htc := hc.resolve_left (by simp)
    obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc])
    have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc]) _ hvc)
    rw [hsc] at hcc
    obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull a hpa (by simp [hsa])
    exact ⟨_, by simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hvc, by simp [hv]⟩), heldAs_full _ hf⟩
  | .entry root k, _, hr => by
    have h := henv (entryName root k)
    simp only [synth] at hr
    cases ht : tys.lookup (entryName root k) with
    | none => simp [ht] at hr
    | some t =>
      cases hv : vals.lookup (entryName root k) with
      | none => simp [ht, hv] at h
      | some v => exact ⟨v, by simp [evalAll, hv], hfull _ v hv⟩
  | .slotAt i, hp, hr => by
    obtain ⟨s, t, hsi, ht, -⟩ := slotAt_quiet hp hr
    have hpi := (slotAt_plain hp).1
    obtain ⟨v, hv, -⟩ := expr_some tys vals henv htys hfull i hpi (by simp [hsi])
    have hc := good_ok (expr_sound tys vals henv htys i hpi (by simp [hsi]) _ hv)
    rw [hsi] at hc
    obtain rfl := lit_value hc
    have h := henv (entryName "model" s)
    rw [ht] at h
    cases hw : vals.lookup (entryName "model" s) with
    | none => simp [hw] at h
    | some w =>
      exact ⟨_, by simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hv, by simp [hw]⟩),
        heldAs_full _ (hfull _ w hw)⟩
  | .text hs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall,
      Bool.not_eq_true'] at hp
    rw [synth_text hp.2] at hr
    simp only [List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨as, has, -⟩ := outcomesOfList_some (R := fun (_ : {e // e ∈ hs}) (_ : Value) => True)
      (fun x => evalAll tys vals x.1) hs.attach
      (fun ⟨e, he⟩ _ => by
        obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e (hp.1 e he) (by simpa using hr e he)
        exact ⟨v, hv, trivial⟩)
    exact ⟨.str "", by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .other rfl⟩
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)

end Fairlight
