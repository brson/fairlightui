import Fairlight.Expr
import Fairlight.Proofs.Binary

/-!
# An expression the check pass types, the evaluator evaluates to its type

T1 and T2 of an expression, its names holding values of their types:

- where the check pass says nothing, every run of the evaluator gives a
  value of the type the check pass gave the whole, or is refused for a
  magnitude, which no type says: an index past the end, a whole number past
  an `i64` (`expr_sound`);
- where it says something, some run is refused for what a value is
  (`expr_no_false_alarm`), every list the names hold having an element.

"Every run": the model does not know whether a boolean is true or how big
a number is, so `evalAll` has both arms of every `if`, both ways of every
`and` and `or`, and every element of a list indexed.

The expressions are the plain ones (`Expr.plain`): where the parts of a
construct are said nothing of, they are of the types its rule is sure of. An
operand is a number of a known unit, a whole number or true or false; what
is indexed, what an index is, what a field is asked of and a range's ends
are neither unknown nor one of several; what a field is asked of is no
finish, whose value may be a record of any fields; an index is not a bare
number, which a whole number of that type is too; a record names each field
once, as the parser holds it to; and a list has an element, the empty one
being unknown elements. Where a part is said something of, the construct
around it may be anything: the part's refusal is the whole's.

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

/-- The expressions the theorems are of: see the module's doc. -/
def Expr.plain (env : List (String × Ty)) : Expr → Bool
  | .int | .num _ | .str _ | .bool | .hex | .var _ => true
  | .list es => !es.isEmpty && es.attach.all fun ⟨e, _⟩ => e.plain env
  | .record fs => decide (fs.map Prod.fst).Nodup && fs.attach.all fun ⟨p, _⟩ => p.2.plain env
  | .field e _ =>
    let (t, r) := synth env e
    e.plain env && (r || t.settled && t != .finish && t.distinct)
  | .index e i =>
    let (te, re) := synth env e
    let (ti, ri) := synth env i
    e.plain env && i.plain env && (re || ri || te.settled && ti.settled && ti != .num (.known .none))
  | .range a b =>
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    a.plain env && b.plain env && (ra || rb || ta.settled && tb.settled)
  | .tag _ args => args.attach.all fun ⟨e, _⟩ => e.plain env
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
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | omega

/-- The names typed in `tys` are those holding values in `vals`, each of
its type. -/
def Holds (tys : List (String × Ty)) (vals : List (String × Value)) : Prop :=
  ∀ n, match tys.lookup n, vals.lookup n with
    | some t, some v => conforms v t = true
    | none, none => True
    | _, _ => False

/-- Every list in a value has an element. -/
inductive Value.Full : Value → Prop
  | list {xs : List Value} : xs ≠ [] → (∀ x ∈ xs, Full x) → Full (.list xs)
  | record {fs : List (String × Value)} : (∀ p ∈ fs, Full p.2) → Full (.record fs)
  | call {n : String} {xs : List Value} : (∀ x ∈ xs, Full x) → Full (.call n xs)
  | other {v : Value} : v.isCompound = false → Full v

/-- An outcome of the type: a value of it, or a refusal for a magnitude. -/
def Good (t : Ty) (o : Outcome Value) : Prop := o = .past ∨ ∃ v, o = .ok v ∧ conforms v t = true

theorem good_flatMap {t u : Ty} {os : List (Outcome Value)} {f : Value → List (Outcome Value)}
    (ho : ∀ o ∈ os, Good t o) (hf : ∀ v, conforms v t = true → ∀ o ∈ f v, Good u o) :
    ∀ o ∈ os.flatMap (·.bind f), Good u o := by
  intro o h
  simp only [List.mem_flatMap] at h
  obtain ⟨o', hmem, h⟩ := h
  rcases ho o' hmem with rfl | ⟨v, rfl, hv⟩
  · simp only [Outcome.bind_past, List.mem_singleton] at h
    exact .inl h
  · exact hf v hv o h

/-! ## Fields -/

theorem mem_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    (k, x) ∈ fs := by
  obtain ⟨l₁, l₂, rfl, _⟩ := List.lookup_eq_some_iff.1 h
  simp

theorem key_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    k ∈ fs.map Prod.fst :=
  List.mem_map.2 ⟨(k, x), mem_of_lookup h, rfl⟩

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
theorem field_sound {t u : Ty} {k : String} {v : Value} (hs : t.settled = true) (hf : t ≠ .finish)
    (hft : fieldTy t k = (u, false)) (hv : conforms v t = true) : ∀ o ∈ fieldVal v k, Good u o := by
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
    split at hft <;> cases hft <;> simp_all [fieldVal, Good, conforms]
  | range =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [fieldTy] at hft
    split at hft <;> cases hft <;> simp_all [fieldVal, Good, conforms, Unit.sameQuantity]
  | finish => exact absurd rfl hf
  | num u => cases u <;> simp_all [fieldTy, Ty.settled]
  | either ts => simp [Ty.settled] at hs
  | unknown => simp [Ty.settled] at hs
  | _ => simp [fieldTy] at hft

/-- A field the check pass refuses, of a value of the type it is asked of,
is refused. -/
theorem field_refuses {t : Ty} {k : String} {v : Value} (hs : t.settled = true) (hf : t ≠ .finish)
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
  | finish => exact absurd rfl hf
  | num u => cases u <;> cases v <;> simp_all [fieldTy, Ty.settled, conforms, fieldVal]
  | either ts => simp [Ty.settled] at hs
  | unknown => simp [Ty.settled] at hs
  | _ => cases v <;> simp_all [conforms, fieldVal]

/-! ## Indexes and ranges -/

/-- What may be indexed without a complaint. -/
def Ty.indexable : Ty → Bool
  | .list _ | .ident _ | .word | .unknown | .either _ => true
  | _ => false

theorem indexTy_snd (t i : Ty) : (indexTy t i).2 = ((!i.numberish || i.measured) || !t.indexable) := by
  cases t <;> simp [indexTy, Ty.indexable]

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

/-- What the check pass lets be indexed, of a value of its type, gives an
element of the type it says, or is past the end. -/
theorem index_sound {t i : Ty} {v : Value} (hs : t.settled = true)
    (hb : t.indexable = true) (hv : conforms v t = true) : ∀ o ∈ indexVal v, Good (indexTy t i).1 o := by
  cases t with
  | list u =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hv
    simp only [List.all_eq_true] at hv
    intro o ho
    simp only [indexVal, List.mem_append, List.mem_map, List.mem_singleton] at ho
    rcases ho with ⟨x, hx, rfl⟩ | rfl
    · exact .inr ⟨x, rfl, by simpa [indexTy] using hv x hx⟩
    · exact .inl rfl
  | ident _ | word => cases v <;> simp_all [conforms, indexVal, indexTy, Good]
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.indexable] at hb

/-- What the check pass refuses to index, of a value of its type, is
refused. -/
theorem index_refuses {t : Ty} {v : Value} (hb : t.indexable = false) (hv : conforms v t = true) :
    .refused ∈ indexVal v := by
  cases t with
  | num u => cases u <;> cases v <;> (try simp only [conforms, Bool.false_eq_true] at hv) <;> simp_all [indexVal]
  | _ =>
    simp [Ty.indexable] at hb <;> cases v <;>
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

theorem list_conforms {xs : List β} {as : List Value} {f : β → Ty}
    (h : Both (fun x a => conforms a (f x) = true) xs as) :
    conforms (.list as) (.list (Ty.joinAll (xs.map f))) = true := by
  simp only [conforms, List.all_eq_true]
  intro a ha
  obtain ⟨x, hx, hc⟩ := h.right ha
  exact conforms_joinAll (List.mem_map_of_mem hx) hc

theorem tag_conforms {xs : List β} {as : List Value} {f : β → Ty} {n : String}
    (h : Both (fun x a => conforms a (f x) = true) xs as) :
    conforms (.call n as) (.tagged n (Tys.ofList (xs.map f))) = true := by
  simp only [conforms, beq_self_eq_true, Bool.true_and]
  induction h with
  | nil => simp [argsConform, Tys.ofList]
  | cons hr _ ih => simp [Tys.ofList, argsConform, hr, ih]

theorem record_conforms {xs : List β} {kvs : List (String × Value)} {key : β → String} {f : β → Ty}
    (hn : (xs.map key).Nodup) (h : Both (fun x p => p.1 = key x ∧ conforms p.2 (f x) = true) xs kvs) :
    conforms (.record kvs) (.record (Fields.ofList (xs.map fun x => (key x, f x)))) = true := by
  have hk : kvs.map Prod.fst = xs.map key := h.map_eq fun _ _ r => r.1
  simp only [conforms, allConform_eq, Fields.toList_ofList, Fields.ofList_length, List.length_map,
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

/-! ## T1 -/

/-- **T1 of an expression.** Every run of a plain expression the check pass
says nothing of, its names holding values of their types, gives a value of
the type the check pass gave it, or is refused for a magnitude. -/
theorem expr_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false →
    ∀ o ∈ evalAll vals e, Good (synth tys e).1 o
  | .int, _, _ => by simp [evalAll, synth, Good, conforms]
  | .num u, _, _ => by simp [evalAll, synth, Good, conforms, Unit.sameQuantity]
  | .str _, _, _ => by simp [evalAll, synth, Good, conforms]
  | .bool, _, _ => by simp [evalAll, synth, Good, conforms]
  | .hex, _, _ => by simp [evalAll, synth, Good, conforms]
  | .var n, _, _ => by
    have h := henv n
    simp only [evalAll, synth, List.mem_singleton, forall_eq]
    cases ht : tys.lookup n <;> cases hv : vals.lookup n <;> simp only [ht, hv] at h <;>
      simp [Good, conforms, h]
  | .list es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (x : {e // e ∈ es}) a => conforms a (synth tys x.1).1 = true)
      (fun x => evalAll vals x.1) es.attach
      (fun ⟨e, he⟩ _ o ho => expr_sound tys vals henv e (hp.2 e he) (by simpa using hr e he) o ho)
      o' ho' with rfl | ⟨as, rfl, h⟩
    · exact .inl rfl
    · exact .inr ⟨_, rfl, by simpa [Function.comp_def] using list_conforms h⟩
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good
      (R := fun (x : {p // p ∈ fs}) (q : String × Value) => q.1 = x.1.1 ∧ conforms q.2 (synth tys x.1.2).1 = true)
      (fun x => (evalAll vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
      (fun ⟨p, hpm⟩ _ o ho => by
        simp only [List.mem_map] at ho
        obtain ⟨o2, ho2, rfl⟩ := ho
        rcases expr_sound tys vals henv p.2 (hp.2 p hpm) (by simpa using hr p hpm) o2 ho2 with
          rfl | ⟨v, rfl, hv⟩
        · exact .inl rfl
        · exact .inr ⟨(p.1, v), rfl, rfl, hv⟩)
      o' ho' with rfl | ⟨kvs, rfl, h⟩
    · exact .inl rfl
    · refine .inr ⟨_, rfl, ?_⟩
      have hn : (fs.attach.map fun x => x.1.1).Nodup := by
        rw [List.attach_map_val (f := Prod.fst)]; exact hp.1
      have := record_conforms (key := fun x : {p // p ∈ fs} => x.1.1) (f := fun x => (synth tys x.1.2).1) hn h
      simpa [Function.comp_def] using this
  | .field e k, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hft : fieldTy te k with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hft, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨rfl, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    simp only [bne_iff_ne, ne_eq] at hc
    have ih := expr_sound tys vals henv e hp.1 (by simp [hse])
    rw [hse] at ih
    simp only [evalAll]
    exact good_flatMap ih fun v hv => field_sound hc.1.1 hc.1.2 hft hv
  | .index e i, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rcases hit : indexTy te ti with ⟨u, r⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, hit, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    simp only [bne_iff_ne, ne_eq] at hc
    have hsnd := indexTy_snd te ti
    rw [hit] at hsnd
    simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hsnd
    have ihe := expr_sound tys vals henv e hp.1.1 (by simp [hse])
    have ihi := expr_sound tys vals henv i hp.1.2 (by simp [hsi])
    rw [hse] at ihe
    rw [hsi] at ihi
    simp only [evalAll]
    apply good_flatMap ihi
    intro vi hvi
    rw [(index_whole hc.1.2 hc.2 hvi).1 (by simpa using hsnd.1)]
    intro o ho
    simp only [List.mem_cons] at ho
    rcases ho with rfl | ho
    · exact .inl rfl
    · refine good_flatMap ihe (fun v hv => ?_) o ho
      have := index_sound (i := ti) hc.1.1 hsnd.2 hv
      rwa [hit] at this
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr ⊢
    obtain ⟨⟨⟨rfl, rfl⟩, hna⟩, hnb⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have iha := expr_sound tys vals henv a hp.1.1 (by simp [hsa])
    have ihb := expr_sound tys vals henv b hp.1.2 (by simp [hsb])
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll]
    refine good_flatMap iha fun va hva => ?_
    rw [quantity_numberish hc.1 hva, hna, ite_eq_left rfl]
    refine good_flatMap ihb fun vb hvb => ?_
    rw [quantity_numberish hc.2 hvb, hnb, ite_eq_left rfl]
    simp [Good, conforms]
  | .tag n args, hp, hr => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr ⊢
    intro o ho
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨o', ho', rfl⟩ := ho
    rcases outcomesOfList_good (R := fun (x : {e // e ∈ args}) a => conforms a (synth tys x.1).1 = true)
      (fun x => evalAll vals x.1) args.attach
      (fun ⟨e, he⟩ _ o ho => expr_sound tys vals henv e (hp e he) (by simpa using hr e he) o ho)
      o' ho' with rfl | ⟨as, rfl, h⟩
    · exact .inl rfl
    · exact .inr ⟨_, rfl, by simpa [Function.comp_def] using tag_conforms (n := n) h⟩
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨rfl, rfl⟩ := hr
    have hab := hp.2.resolve_left (by simp)
    have ih := expr_sound tys vals henv e hp.1 (by simp [hse])
    rw [hse] at ih
    simp only [evalAll]
    refine good_flatMap ih fun v hv o ho => ?_
    obtain ⟨r, hr', hc⟩ := unary_sound hab hv hut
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
    have iha := expr_sound tys vals henv a hpa (by simp [hsa])
    have ihb := expr_sound tys vals henv b hpb (by simp [hsb])
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll]
    refine good_flatMap iha fun va hva => ?_
    by_cases hl : (op == "and" || op == "or") = true
    · -- Both sides are booleans, and so is the answer.
      have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, hbb⟩ := hb'
      simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hbb
      obtain ⟨rfl, rfl⟩ := boolish_ab hta hbb.1 hva
      simp only [hl, ite_true]
      intro o ho
      simp only [List.mem_cons] at ho
      rcases ho with rfl | ho
      · exact .inr ⟨.bool, rfl, by simp [conforms]⟩
      · refine good_flatMap ihb (fun vb hvb => ?_) o ho
        obtain ⟨rfl, rfl⟩ := boolish_ab htb hbb.2 hvb
        simp [Good, conforms]
    · rw [ite_eq_right hl]
      refine good_flatMap ihb fun vb hvb o ho => ?_
      obtain ⟨r, hr', hc, _⟩ := ab_binary_sound op (op_of_plain hop hl) ta tb t va vb hta htb hbt hva hvb
      simp only [hr', Outcome.ofOption_some, List.mem_cons] at ho
      rcases ho with rfl | ho
      · exact .inr ⟨r, rfl, hc⟩
      · split at ho <;> simp_all [Good]
  | .cond c a b, hp, hr => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr ⊢
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, hbool⟩ := hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    have htc := hc.resolve_left (by simp)
    have ihc := expr_sound tys vals henv c hpc (by simp [hsc])
    have iha := expr_sound tys vals henv a hpa (by simp [hsa])
    have ihb := expr_sound tys vals henv b hpb (by simp [hsb])
    rw [hsc] at ihc
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll]
    refine good_flatMap ihc fun vc hvc => ?_
    obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hvc
    intro o ho
    simp only [ite_true, List.mem_append] at ho
    rcases ho with ho | ho
    · rcases iha o ho with rfl | ⟨v, rfl, hv⟩
      · exact .inl rfl
      · exact .inr ⟨v, rfl, conforms_join_left v ta tb hv⟩
    · rcases ihb o ho with rfl | ⟨v, rfl, hv⟩
      · exact .inl rfl
      · exact .inr ⟨v, rfl, conforms_join_right v ta tb hv⟩
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)

/-! ## No false alarm -/

theorem good_ok {t : Ty} {v : Value} (h : Good t (.ok v)) : conforms v t = true := by
  rcases h with h | ⟨w, h, hc⟩
  · cases h
  · cases h; exact hc

theorem full_scalar {v : Value} (h : v.isCompound = false) : v.Full := .other h

theorem unaryVal_scalar {op : String} {v r : Value} (h : unaryVal op v = some r) : r.isCompound = false := by
  cases v <;> simp only [unaryVal, reduceCtorEq] at h <;> split at h <;> cases h <;> rfl

/-- A field the check pass types, of a value of the type it is asked of
with an element in every list, is a value of the same. -/
theorem field_some {t u : Ty} {k : String} {v : Value} (hs : t.settled = true) (hf : t ≠ .finish)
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
  | finish => exact absurd rfl hf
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
  | ident _ | word => cases v <;> simp_all [conforms, indexVal] <;> exact .other rfl
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp [Ty.indexable] at hb

/-- A plain expression the check pass says nothing of has a value among its
outcomes, with an element in every list, of names holding the same. -/
theorem expr_some (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false → ∃ v, .ok v ∈ evalAll vals e ∧ v.Full
  | .int, _, _ => ⟨.int, by simp [evalAll], .other rfl⟩
  | .num u, _, _ => ⟨.num u, by simp [evalAll], .other rfl⟩
  | .str s, _, _ => ⟨.str s, by simp [evalAll], .other rfl⟩
  | .bool, _, _ => ⟨.bool, by simp [evalAll], .other rfl⟩
  | .hex, _, _ => ⟨.colour, by simp [evalAll], .other rfl⟩
  | .var n, _, _ => by
    refine ⟨(vals.lookup n).getD (.name n), by simp [evalAll], ?_⟩
    cases hv : vals.lookup n with
    | some v => exact hfull n v hv
    | none => exact .other rfl
  | .list es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨as, has, h⟩ := outcomesOfList_some (R := fun (_ : {e // e ∈ es}) (a : Value) => a.Full)
      (fun x => evalAll vals x.1) es.attach
      (fun ⟨e, he⟩ _ => expr_some tys vals henv hfull e (hp.2 e he) (by simpa using hr e he))
    refine ⟨.list as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .list ?_ ?_⟩
    · intro hn
      have := h.length_eq
      cases es with
      | nil => exact hp.1 rfl
      | cons => simp [hn] at this
    · intro a ha
      obtain ⟨_, _, r⟩ := h.right ha
      exact r
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr
    obtain ⟨kvs, has, h⟩ := outcomesOfList_some
      (R := fun (_ : {p // p ∈ fs}) (q : String × Value) => q.2.Full)
      (fun x => (evalAll vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
      (fun ⟨p, hpm⟩ _ => by
        obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull p.2 (hp.2 p hpm) (by simpa using hr p hpm)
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
    simp only [bne_iff_ne, ne_eq] at hc
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull e hp.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv e hp.1 (by simp [hse]) _ hv)
    rw [hse] at hcv
    obtain ⟨w, hw, hwf⟩ := field_some hc.1.1 hc.1.2 hft hcv hf
    exact ⟨w, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hv, hw⟩, hwf⟩
  | .index e i, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rcases hit : indexTy te ti with ⟨u, r⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, hit, Bool.or_eq_false_iff] at hr
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    simp only [bne_iff_ne, ne_eq] at hc
    have hsnd := indexTy_snd te ti
    rw [hit] at hsnd
    simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hsnd
    obtain ⟨vi, hvi, _⟩ := expr_some tys vals henv hfull i hp.1.2 (by simp [hsi])
    have hci := good_ok (expr_sound tys vals henv i hp.1.2 (by simp [hsi]) _ hvi)
    rw [hsi] at hci
    have hint := (index_whole hc.1.2 hc.2 hci).1 (by simpa using hsnd.1)
    subst hint
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull e hp.1.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv e hp.1.1 (by simp [hse]) _ hv)
    rw [hse] at hcv
    obtain ⟨w, hw, hwf⟩ := index_some hc.1.1 hsnd.2 hcv hf
    refine ⟨w, ?_, hwf⟩
    simp only [evalAll, List.mem_flatMap]
    exact ⟨_, hvi, by simp only [Outcome.bind_ok, List.mem_cons, List.mem_flatMap]; exact .inr ⟨_, hv, hw⟩⟩
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr
    obtain ⟨⟨⟨rfl, rfl⟩, hna⟩, hnb⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    obtain ⟨va, hva, _⟩ := expr_some tys vals henv hfull a hp.1.1 (by simp [hsa])
    obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv hfull b hp.1.2 (by simp [hsb])
    have hca := good_ok (expr_sound tys vals henv a hp.1.1 (by simp [hsa]) _ hva)
    have hcb := good_ok (expr_sound tys vals henv b hp.1.2 (by simp [hsb]) _ hvb)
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
      (fun x => evalAll vals x.1) args.attach
      (fun ⟨e, he⟩ _ => expr_some tys vals henv hfull e (hp e he) (by simpa using hr e he))
    refine ⟨.call n as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, .call ?_⟩
    intro a ha
    obtain ⟨_, _, r⟩ := h.right ha
    exact r
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr
    obtain ⟨rfl, rfl⟩ := hr
    have hab := hp.2.resolve_left (by simp)
    obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull e hp.1 (by simp [hse])
    have hcv := good_ok (expr_sound tys vals henv e hp.1 (by simp [hse]) _ hv)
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
    obtain ⟨va, hva, _⟩ := expr_some tys vals henv hfull a hpa (by simp [hsa])
    obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv hfull b hpb (by simp [hsb])
    have hca := good_ok (expr_sound tys vals henv a hpa (by simp [hsa]) _ hva)
    have hcb := good_ok (expr_sound tys vals henv b hpb (by simp [hsb]) _ hvb)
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
    obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv hfull c hpc (by simp [hsc])
    have hcc := good_ok (expr_sound tys vals henv c hpc (by simp [hsc]) _ hvc)
    rw [hsc] at hcc
    obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
    obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull a hpa (by simp [hsa])
    exact ⟨v, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hvc, by simp [hv]⟩, hf⟩
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)

/-- A refusal, of one case, computed: where the check pass says something
of two numbers or booleans, the evaluator refuses these. -/
def refusesAt (op : String) (x y : Ty) (a b : Value) : Bool :=
  !(binTy op x y).2 || (evalBin op a b).isNone

/-- Of numbers and booleans, an operator the check pass refuses is refused
of every value of its operands' types, not only of some. -/
theorem ab_binary_refuses (op : String) (hop : op ∈ arithOps) (x y : Ty) (a b : Value)
    (hx : x.ab = true) (hy : y.ab = true) (hb : (binTy op x y).2 = true)
    (ha : conforms a x = true) (hb' : conforms b y = true) : evalBin op a b = none := by
  have h : refusesAt op x y a b = true := by
    simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
    rcases ab_value hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
    rcases ab_value hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨q, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
    rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    decide +kernel
  simpa [refusesAt, hb] using h

/-- A plain part has a value of its type, or a refusal, among its outcomes. -/
theorem expr_either (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true)
    (h2 : (synth tys e).2 = true → .refused ∈ evalAll vals e) :
    (∃ v, .ok v ∈ evalAll vals e ∧ conforms v (synth tys e).1 = true ∧ v.Full) ∨ .refused ∈ evalAll vals e := by
  cases hr : (synth tys e).2
  · obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull e hp hr
    exact .inl ⟨v, hv, good_ok (expr_sound tys vals henv e hp hr _ hv), hf⟩
  · exact .inr (h2 hr)

theorem refused_flatMap {os : List (Outcome α)} {f : α → List (Outcome β)} (h : .refused ∈ os) :
    .refused ∈ os.flatMap (·.bind f) :=
  List.mem_flatMap.2 ⟨_, h, by simp⟩

theorem flatMap_ok {os : List (Outcome α)} {f : α → List (Outcome β)} {a : α} {o : Outcome β}
    (h : .ok a ∈ os) (ho : o ∈ f a) : o ∈ os.flatMap (·.bind f) :=
  List.mem_flatMap.2 ⟨_, h, by simpa using ho⟩

/-- **T2 of an expression.** Where the check pass says something of a plain
expression, its names holding values of their types and every list in them
an element, some run of the evaluator is refused for what a value is. -/
theorem expr_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = true → .refused ∈ evalAll vals e
  | .int, _, hr | .num _, _, hr | .str _, _, hr | .bool, _, hr | .hex, _, hr | .var _, _, hr => by
    simp [synth] at hr
  | .list es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll vals x.1) es.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv hfull e (hp.2 e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv hfull x (hp.2 x hx)
      (expr_no_false_alarm tys vals henv hfull x (hp.2 x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨p, hpm, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => (evalAll vals x.1.2).map (·.map (x.1.1, ·))) fs.attach ?_
      ⟨⟨p, hpm⟩, List.mem_attach _ _,
        List.mem_map.2 ⟨_, expr_no_false_alarm tys vals henv hfull p.2 (hp.2 p hpm) hre, rfl⟩⟩, rfl⟩
    rintro ⟨q, hq⟩ _
    rcases expr_either tys vals henv hfull q.2 (hp.2 q hq)
      (expr_no_false_alarm tys vals henv hfull q.2 (hp.2 q hq)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨(q.1, v), List.mem_map.2 ⟨_, hv, rfl⟩⟩
    · exact .inr (List.mem_map.2 ⟨_, h, rfl⟩)
  | .tag n args, hp, hr => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll vals x.1) args.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv hfull e (hp e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv hfull x (hp x hx)
      (expr_no_false_alarm tys vals henv hfull x (hp x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
  | .field e k, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hre : re
    · have hft : (fieldTy te k).2 = true := by simpa [hre] using hr
      have hc := hp.2.resolve_left (by simp [hre])
      simp only [bne_iff_ne, ne_eq] at hc
      obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull e hp.1 (by simp [hse, hre])
      have hcv := good_ok (expr_sound tys vals henv e hp.1 (by simp [hse, hre]) _ hv)
      rw [hse] at hcv
      exact flatMap_ok hv (field_refuses hc.1.1 hc.1.2 hc.2 hft hcv)
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull e hp.1 (by simp [hse, hre]))
  | .index e i, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hri : ri
    · obtain ⟨vi, hvi, _⟩ := expr_some tys vals henv hfull i hp.1.2 (by simp [hsi, hri])
      have hci := good_ok (expr_sound tys vals henv i hp.1.2 (by simp [hsi, hri]) _ hvi)
      rw [hsi] at hci
      refine flatMap_ok hvi ?_
      cases vi
      case int =>
        simp only [List.mem_cons, reduceCtorEq, false_or]
        cases hre : re
        · have hc := (hp.2.resolve_left (by simp [hre, hri]))
          simp only [bne_iff_ne, ne_eq] at hc
          have hit : (indexTy te ti).2 = true := by simpa [hre, hri] using hr
          rw [indexTy_snd, (index_whole hc.1.2 hc.2 hci).2 rfl, Bool.false_or, Bool.not_eq_true'] at hit
          obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull e hp.1.1 (by simp [hse, hre])
          have hcv := good_ok (expr_sound tys vals henv e hp.1.1 (by simp [hse, hre]) _ hv)
          rw [hse] at hcv
          exact flatMap_ok hv (index_refuses hit hcv)
        · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull e hp.1.1 (by simp [hse, hre]))
      all_goals simp
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull i hp.1.2 (by simp [hsi, hri]))
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hra : ra
    · obtain ⟨va, hva, _⟩ := expr_some tys vals henv hfull a hp.1.1 (by simp [hsa, hra])
      refine flatMap_ok hva ?_
      cases hqa : va.quantity.isSome
      · simp
      · rw [ite_eq_left rfl]
        cases hrb : rb
        · obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv hfull b hp.1.2 (by simp [hsb, hrb])
          refine flatMap_ok hvb ?_
          cases hqb : vb.quantity.isSome
          · simp
          · exfalso
            have hc := hp.2.resolve_left (by simp [hra, hrb])
            have hca := good_ok (expr_sound tys vals henv a hp.1.1 (by simp [hsa, hra]) _ hva)
            have hcb := good_ok (expr_sound tys vals henv b hp.1.2 (by simp [hsb, hrb]) _ hvb)
            rw [hsa] at hca
            rw [hsb] at hcb
            rw [quantity_numberish hc.1 hca] at hqa
            rw [quantity_numberish hc.2 hcb] at hqb
            simp [hra, hrb, hqa, hqb] at hr
        · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull b hp.1.2 (by simp [hsb, hrb]))
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull a hp.1.1 (by simp [hsa, hra]))
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hre : re
    · have hab := hp.2.resolve_left (by simp [hre])
      have hru : (unaryTy op te).2 = true := by simpa [hre] using hr
      obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull e hp.1 (by simp [hse, hre])
      have hcv := good_ok (expr_sound tys vals henv e hp.1 (by simp [hse, hre]) _ hv)
      rw [hse] at hcv
      exact flatMap_ok hv (by simp [unary_refuses hab hcv hru])
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull e hp.1 (by simp [hse, hre]))
  | .binary op a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_true] at hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    simp only [evalAll]
    cases hra : ra
    · obtain ⟨va, hva, _⟩ := expr_some tys vals henv hfull a hpa (by simp [hsa, hra])
      have hca := good_ok (expr_sound tys vals henv a hpa (by simp [hsa, hra]) _ hva)
      rw [hsa] at hca
      refine flatMap_ok hva ?_
      cases hrb : rb
      · obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv hfull b hpb (by simp [hsb, hrb])
        have hcb := good_ok (expr_sound tys vals henv b hpb (by simp [hsb, hrb]) _ hvb)
        rw [hsb] at hcb
        obtain ⟨⟨hop, hta⟩, htb⟩ := hc.resolve_left (by simp [hra, hrb])
        have hrt : (binTy op ta tb).2 = true := by simpa [hra, hrb] using hr
        by_cases hl : (op == "and" || op == "or") = true
        · have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
            delta binTy; rw [ite_eq_left hl]
          rw [hb'] at hrt
          rw [ite_eq_left hl]
          by_cases hv : va = .bool
          · subst hv
            have hta' : ta = .bool := by
              rcases ab_value hta hca with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all
            subst hta'
            have hnb : tb.boolish = false := by simpa [Ty.boolish] using hrt
            have : vb ≠ .bool := by
              rintro rfl
              rcases ab_value htb hcb with ⟨_, _, rfl, h⟩ | ⟨_, rfl, h⟩ | ⟨rfl, h⟩ | ⟨rfl, h⟩ <;>
                simp_all [Ty.boolish]
            simp only [ite_true, List.mem_cons, reduceCtorEq, false_or]
            exact flatMap_ok hvb (by cases vb <;> simp_all)
          · cases va <;> simp_all
        · rw [ite_eq_right hl]
          exact flatMap_ok hvb (by simp [ab_binary_refuses op (op_of_plain hop hl) ta tb va vb hta htb hrt hca hcb])
      · have hnb := expr_no_false_alarm tys vals henv hfull b hpb (by simp [hsb, hrb])
        by_cases hl : (op == "and" || op == "or") = true
        · rw [ite_eq_left hl]
          by_cases hv : va = .bool
          · subst hv
            simp only [ite_true, List.mem_cons, reduceCtorEq, false_or]
            exact refused_flatMap hnb
          · cases va <;> simp_all
        · rw [ite_eq_right hl]
          exact refused_flatMap hnb
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull a hpa (by simp [hsa, hra]))
  | .cond c a b, hp, hr => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_true] at hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    simp only [evalAll]
    cases hrc : rc
    · obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv hfull c hpc (by simp [hsc, hrc])
      have hcc := good_ok (expr_sound tys vals henv c hpc (by simp [hsc, hrc]) _ hvc)
      rw [hsc] at hcc
      refine flatMap_ok hvc ?_
      by_cases hbool : vc = .bool
      · subst hbool
        have htc' : tc = .bool := by
          rcases ab_value (hc.resolve_left (by simp [hrc])) hcc with
            ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all
        subst htc'
        simp only [ite_true, List.mem_append]
        cases hra : ra
        · have hrb : rb = true := by simpa [hrc, hra, Ty.boolish] using hr
          exact .inr (expr_no_false_alarm tys vals henv hfull b hpb (by simp [hsb, hrb]))
        · exact .inl (expr_no_false_alarm tys vals henv hfull a hpa (by simp [hsa, hra]))
      · cases vc <;> simp_all
    · exact refused_flatMap (expr_no_false_alarm tys vals henv hfull c hpc (by simp [hsc, hrc]))
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)

end Fairlight
