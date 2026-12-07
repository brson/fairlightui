import Fairlight.Proofs.Property
import Fairlight.Proofs.Widens

/-!
# A union at a property

`prop_no_false_alarm` leaves out a union: a name of `px | str` refused at a
length may hold a length in every run. What does hold is that some values
of the names' types make a run the reader refuses (`prop_no_false_alarm_some`):
a name holds one value, but a component's caller, or a host writing a slot,
may give it any value of its type.

Two parts, each a generalization of one `prop_no_false_alarm` rests on.

- `satisfies_bad`, of `satisfies_strict`: where `satisfies` refuses a type,
  there is a place in it -- through elements, fields and a union's members
  -- such that the reader refuses every value with a value of the place's
  type there. A union is refused for one member, and a list of a union for
  an element of one member.
- `expr_reaches`, of `expr_faithful`: for every place in a plain
  expression's type, some values of the names' types make a run that has a
  value of the place's type there, once the whole numbers the evaluator
  made bare, holding what an `if`, an index, a field or a call made as its
  type, are whole again (`Made`). The reader refuses what it is so made of
  as it refuses it (`accepts_widens`).
-/

namespace Fairlight

/-- A step into a type: to an element of a list, to the element in a place
of a list of known length, to a field of a record, to one member of a
union, or from a list of any length to one of three elements. A value has
no steps of the last two kinds: it is of one member, and a list of three is
a list. -/
inductive Pick where
  | elem
  | nth (i : Nat)
  | field (k : String)
  | member (m : Ty)
  | long

/-- The type at a place in a type, if the type has the place. -/
def Ty.via : Ty → List Pick → Option Ty
  | t, [] => some t
  | .list e, .elem :: p => e.via p
  | .tuple ts, .nth i :: p => match ts.toList[i]? with
    | some u => u.via p
    | none => none
  | .record fs, .field k :: p => match fs.lookup k with
    | some u => u.via p
    | none => none
  | .either ts, .member m :: p => if m ∈ ts.toList then m.via p else none
  | .list e, .long :: p => (Ty.tuple (.cons e (.cons e (.cons e .nil)))).via p
  | _, _ :: _ => none

/-- Whether a value has, at a place, a value of which `P` holds: some
element, for a step to an element. -/
def Value.Via : Value → List Pick → (Value → Prop) → Prop
  | v, [], P => P v
  | v, .elem :: p, P => ∃ xs, v = .list xs ∧ ∃ x ∈ xs, x.Via p P
  | v, .nth i :: p, P => ∃ xs x, v = .list xs ∧ xs[i]? = some x ∧ x.Via p P
  | v, .field k :: p, P => ∃ fs x, v = .record fs ∧ fs.lookup k = some x ∧ x.Via p P
  | v, .member _ :: p, P => v.Via p P
  | v, .long :: p, P => v.Via p P

@[simp] theorem Ty.via_nil (t : Ty) : t.via [] = some t := by cases t <;> rfl

theorem Value.Via.mono {P Q : Value → Prop} (hpq : ∀ v, P v → Q v) : (p : List Pick) → (v : Value) →
    v.Via p P → v.Via p Q
  | [], v, h => hpq v h
  | .elem :: p, v, h => by
    obtain ⟨xs, rfl, x, hx, h⟩ := h
    exact ⟨xs, rfl, x, hx, Value.Via.mono hpq p x h⟩
  | .nth i :: p, v, h => by
    obtain ⟨xs, x, rfl, hx, h⟩ := h
    exact ⟨xs, x, rfl, hx, Value.Via.mono hpq p x h⟩
  | .field k :: p, v, h => by
    obtain ⟨fs, x, rfl, hl, h⟩ := h
    exact ⟨fs, x, rfl, hl, Value.Via.mono hpq p x h⟩
  | .member _ :: p, v, h => Value.Via.mono hpq p v h
  | .long :: p, v, h => Value.Via.mono hpq p v h

/-- A step a value has as every value of the type has it: all but from a
list of any length to one of three. -/
def Pick.firm : Pick → Bool
  | .long => false
  | _ => true

mutual

/-- Whether a type is a list of any length, or a union with one among its
members. -/
def Ty.topList : Ty → Bool
  | .list _ => true
  | .either ts => ts.topList
  | _ => false

def Tys.topList : Tys → Bool
  | .nil => false
  | .cons t ts => t.topList || ts.topList

end

theorem Tys.topList_of_mem {t : Ty} : (ts : Tys) → t ∈ ts.toList → t.topList = true → ts.topList = true
  | .nil, hm, _ => by simp at hm
  | .cons u us, hm, h => by
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · simp [Tys.topList, h]
    · simp [Tys.topList, Tys.topList_of_mem us hm h]

/-- A place `satisfies_bad` finds: firm, but where a list of any length is
refused for its length, as a pair, edges, corners or an outline. -/
def Firm (w : Want) (t : Ty) (q : List Pick) : Prop :=
  q.all Pick.firm = true ∨ ((w.isListed || w == .outline) = true ∧ t.topList = true)

theorem firm_tail {s : Pick} {q : List Pick} (h : (s :: q).all Pick.firm = true) : q.all Pick.firm = true := by
  simp only [List.all_cons, Bool.and_eq_true] at h; exact h.2

theorem firm_cons {s : Pick} {q : List Pick} (hs : s.firm = true) (h : q.all Pick.firm = true) :
    (s :: q).all Pick.firm = true := by
  rw [List.all_cons, hs, h]; rfl

theorem Firm.firm {w : Want} {t : Ty} {q : List Pick} (h : Firm w t q) (hw : (w.isListed || w == .outline) = false) :
    q.all Pick.firm = true :=
  h.resolve_right fun h' => by simp [hw] at h'

theorem Firm.step {w w' : Want} {t t' : Ty} {s : Pick} {q : List Pick} (hs : s.firm = true)
    (hw : (w'.isListed || w' == .outline) = false) (h : Firm w' t' q) : Firm w t (s :: q) :=
  .inl (by simp [hs, h.firm hw])

theorem carveWant_unlisted {k : String} {w : Want} (hk : carveWant k = some w) :
    (w.isListed || w == .outline) = false := by
  unfold carveWant at hk; repeat' split at hk
  all_goals first | (cases hk; rfl) | simp at hk

/-! ## Where `satisfies` refuses -/

mutual

/-- Whether every value of a type is what the type says: each record type
in it naming its fields once. `Ty.simple`, but that a union is allowed. -/
def Ty.exact : Ty → Bool
  | .list t => t.exact
  | .tuple ts => ts.exact
  | .record fs => decide (fs.toList.map Prod.fst).Nodup && fs.exact
  | .either ts => ts.exact
  -- A call's arguments are no place, so one of several types is left out.
  | .tagged _ ts => ts.simple
  | _ => true

def Tys.exact : Tys → Bool
  | .nil => true
  | .cons t ts => t.exact && ts.exact

def Fields.exact : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.exact && fs.exact

end

theorem Tys.exact_of_mem {t : Ty} : (ts : Tys) → ts.exact = true → t ∈ ts.toList → t.exact = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hs, hm => by
    simp only [Tys.exact, Bool.and_eq_true] at hs
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hs.1
    · exact Tys.exact_of_mem us hs.2 hm

theorem Fields.exact_of_mem {k : String} {t : Ty} : (fs : Fields) → fs.exact = true → (k, t) ∈ fs.toList →
    t.exact = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hs, hm => by
    simp only [Fields.exact, Bool.and_eq_true] at hs
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hs.1
    · exact Fields.exact_of_mem us hs.2 hm

/-! ### Places among a union's members -/

def Pick.isMember : Pick → Bool
  | .member _ => true
  | _ => false

theorem members_firm : (q : List Pick) → q.all Pick.isMember = true → q.all Pick.firm = true
  | [], _ => rfl
  | s :: q, h => by
    cases s <;> simp_all [Pick.isMember, Pick.firm, members_firm q]

/-- A place reached by members only: a value has it as it is. -/
theorem via_members {q : List Pick} (hq : q.all Pick.isMember = true) (v : Value) (P : Value → Prop) :
    v.Via q P ↔ P v := by
  induction q with
  | nil => exact Iff.rfl
  | cons s q ih =>
    cases s <;> simp_all [Pick.isMember, Value.Via]

theorem via_append (r : List Pick) : (q : List Pick) → (t : Ty) → t.via (q ++ r) = (t.via q).bind (·.via r)
  | [], t => by simp
  | s :: q, t => by
    cases s with
    | elem => cases t <;> simp [Ty.via, via_append r q]
    | long => cases t <;> simp [Ty.via, via_append r q]
    | nth i =>
      cases t <;> simp only [List.cons_append, Ty.via, Option.bind_none]
      rename_i ts
      cases ts.toList[i]? with
      | none => rfl
      | some u => exact via_append r q u
    | field k =>
      cases t <;> simp only [List.cons_append, Ty.via, Option.bind_none]
      rename_i fs
      cases fs.lookup k with
      | none => rfl
      | some u => exact via_append r q u
    | member m =>
      cases t <;> simp only [List.cons_append, Ty.via, Option.bind_none]
      split
      · exact via_append r q m
      · rfl

theorem Value.Via_append {q : List Pick} (hq : q.all Pick.isMember = true) (r : List Pick) (v : Value)
    (P : Value → Prop) : v.Via (q ++ r) P ↔ v.Via r P := by
  induction q with
  | nil => exact Iff.rfl
  | cons s q ih =>
    cases s <;> simp_all [Pick.isMember, Value.Via]

/-- Of a type's members, through unions in unions, one `carveMembers`
refuses, at a place reached by members only. -/
theorem carve_leaf : (e : Ty) → carveMembers e = false →
    ∃ q m, e.via q = some m ∧ q.all Pick.isMember = true ∧ (∀ ts, m ≠ .either ts) ∧ carveMembers m = false ∧
      (e.exact = true → m.exact = true)
  | .either ts, h => by
    rw [carveMembers] at h
    obtain ⟨t, ht, h'⟩ := carveMemberAll_false ts h
    have := Tys.sizeOf_lt_of_mem ts ht
    obtain ⟨q, m, hq, hm, hne, hc, hx⟩ := carve_leaf t h'
    refine ⟨.member t :: q, m, by simp [Ty.via, ht, hq], by simp [Pick.isMember, hm], hne, hc, fun he => ?_⟩
    exact hx (Tys.exact_of_mem ts (by simpa [Ty.exact] using he) ht)
  | .num _, h | .int, h | .str, h | .bool, h | .colour, h | .finish, h | .range, h | .list _, h | .record _, h
  | .tuple _, h | .ident _, h | .word, h | .tagged _ _, h | .indexed, h | .material, h | .lit _, h | .unknown, h =>
    ⟨[], _, by simp, rfl, by simp, h, id⟩
termination_by e => sizeOf e
decreasing_by simp_wf; omega

/-- A carve read where its `by` is not: no carve. -/
theorem carveOne_no_by {xs : List (String × Value)} (h : xs.lookup "by" = none) :
    carveOne (.record (xs.map fun p => (p.1, p.2.widened))) = false := by
  simp only [carveOne, Bool.and_eq_false_iff, List.any_map, Function.comp_def]
  right
  simp only [List.any_eq_false]
  intro p hp hk
  simp only [beq_iff_eq] at hk
  have := List.lookup_eq_none_iff.1 h p hp
  simp_all

theorem carveOne_of_accepts {x : Value} (h : accepts .carve x = false) : carveOne x.widened = false := by
  cases x with
  | list xs => simp [carveOne]
  | _ => simpa [accepts, reads] using h

theorem mem_widened {xs : List (String × Value)} {k : String} {x : Value} (h : xs.lookup k = some x) :
    (k, x.widened) ∈ xs.map fun p => (p.1, p.2.widened) := by
  obtain ⟨l₁, l₂, he, _⟩ := List.lookup_eq_some_iff.1 h
  rw [he]; simp

/-- A place among a type's members is no bigger than the type. -/
theorem via_sizeOf : (q : List Pick) → q.all Pick.isMember = true → (t m : Ty) → t.via q = some m →
    sizeOf m ≤ sizeOf t
  | [], _, t, m, h => by simp at h; subst h; omega
  | s :: q, hq, t, m, h => by
    cases s with
    | member m' =>
      cases t <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i ts
      split at h
      · rename_i hm
        have := via_sizeOf q (by simpa [Pick.isMember] using hq) m' m h
        have := Tys.sizeOf_lt_of_mem ts hm
        simp; omega
      · simp at h
    | _ => simp [Pick.isMember] at hq

/-- A value of a type that is no record, no union and no unknown is no
record. -/
theorem not_record_of {m : Ty} {x : Value} (hr : ∀ fs, m ≠ .record fs) (he : ∀ ts, m ≠ .either ts)
    (hu : m ≠ .unknown) (hx : conforms x m = true) : carveOne x.widened = false := by
  cases m with
  | record fs => exact absurd rfl (hr fs)
  | either ts => exact absurd rfl (he ts)
  | unknown => exact absurd rfl hu
  | num u => cases u <;> cases x <;> simp_all [conforms, carveOne]
  | _ => cases x <;> simp_all [conforms, carveOne]

/-- Of a type an edge's measure is not, a member, through unions in unions,
that is not either, at a place reached by members only. -/
theorem measure_path : (t : Ty) → satisfiesMeasure t = false →
    ∃ q m, t.via q = some m ∧ q.all Pick.isMember = true ∧ (∀ ts, m ≠ .either ts) ∧ satisfiesMeasure m = false
  | .either ts, h => by
    rw [satisfiesMeasure] at h
    obtain ⟨t, ht, h'⟩ := measure_bad.measure_all ts h
    have := Tys.sizeOf_lt_of_mem ts ht
    obtain ⟨q, m, hq, hm, hne, hp⟩ := measure_path t h'
    exact ⟨.member t :: q, m, by simp [Ty.via, ht, hq], by simp [Pick.isMember, hm], hne, hp⟩
  | .num _, h | .int, h | .str, h | .bool, h | .colour, h | .finish, h | .range, h | .list _, h | .record _, h
  | .tuple _, h | .ident _, h | .word, h | .tagged _ _, h | .indexed, h | .material, h | .lit _, h | .unknown, h =>
    ⟨[], _, rfl, rfl, by simp, h⟩
termination_by t => sizeOf t
decreasing_by simp_wf; omega

/-- A value of a type that is no union and no edge's measure: no measure. -/
theorem measure_leaf {m : Ty} {x : Value} (hne : ∀ ts, m ≠ .either ts) (h : satisfiesMeasure m = false)
    (hx : conforms x m = true) : x.widened.isMeasure = false := by
  cases m with
  | either ts => exact absurd rfl (hne ts)
  | unknown => simp [satisfiesMeasure] at h
  | num u =>
    have h' : numberIn [.px, .pct] (.num u) = false := by simpa [satisfiesMeasure] using h
    cases u with
    | unknown => simp [numberIn] at h'
    | known u =>
      cases x with
      | num u' => cases u <;> cases u' <;> simp_all [numberIn, conforms, Unit.sameQuantity, Unit.quantity, Value.isMeasure]
      | int => simp [Value.isMeasure]
      | _ => simp [conforms] at hx
  | _ => cases x <;> simp_all [conforms, Value.isMeasure]

/-- A type with no step from it, but no union: every value of it is what
`satisfies_strict` says of it. -/
theorem leaf_bad (w : Want) (t : Ty) (hn : t.simple = true) (hl : ∀ e, t ≠ .list e) (hs : satisfies w t = false)
    (v : Value) (hv : Faith t v) : accepts w v = false := by
  obtain ⟨hc, hf⟩ := hv
  by_cases hw : w = .int ∧ t = .num (.known .none)
  · obtain ⟨rfl, rfl⟩ := hw
    rw [hf rfl]
    rfl
  · refine satisfies_strict w t hn (fun h1 h2 => hw ⟨h1, h2⟩) (fun _ e => hl e) hs v hc fun _ hv => ?_
    subst hv
    cases t with
    | list e => exact absurd rfl (hl e)
    | num u => cases u <;> simp_all [conforms]
    | tuple ts => cases ts <;> simp_all [conforms, argsConform, satisfies, carveMemberAll, Tys.length, maxCarves]
    | _ => simp_all [conforms, Ty.simple, satisfies]

/-- A list of three: no pair, edges, corners nor outline. -/
theorem three_refused {w : Want} (hw : (w.isListed || w == .outline) = true) (a b c : Value) :
    accepts w (.list [a, b, c]) = false := by
  cases w <;> simp [Want.isListed] at hw <;> simp [accepts, reads]

/-- A list where a carve is wanted, with an element no carve: refused. -/
theorem carve_list_bad (xs : List Value) (x : Value) (hx : x ∈ xs) (hb : carveOne x.widened = false) :
    accepts .carve (.list xs) = false := by
  simp only [accepts, Value.widened_list, reads, Bool.and_eq_false_iff, List.all_eq_false, List.mem_map]
  exact .inr ⟨_, ⟨x, hx, rfl⟩, by simp [hb]⟩

/-- **Where `satisfies` refuses, a place the reader refuses.** Of a type
`satisfies` refuses, there is a place in it such that the reader refuses
every value with a value of the place's type there. -/
theorem satisfies_bad (w : Want) (t : Ty) (hx : t.exact = true) (hs : satisfies w t = false) :
    ∃ q b, t.via q = some b ∧ (∀ v, v.Via q (Faith b) → accepts w v = false) ∧ Firm w t q := by
  cases t with
  | either ts =>
    rw [satisfies, satisfiesAll_eq, List.all_eq_false] at hs
    obtain ⟨m, hm, hsm⟩ := hs
    have := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨q, b, hq, hb, hf⟩ := satisfies_bad w m (Tys.exact_of_mem ts (by simpa [Ty.exact] using hx) hm)
      (by simpa using hsm)
    refine ⟨.member m :: q, b, by simp [Ty.via, hm, hq], fun v hv => hb v hv, ?_⟩
    rcases hf with hf | ⟨hw, ht⟩
    · exact .inl (by simp [Pick.firm, hf])
    · exact .inr ⟨hw, by simp only [Ty.topList]; exact Tys.topList_of_mem ts hm ht⟩
  | record fs =>
    simp only [Ty.exact, Bool.and_eq_true, decide_eq_true_eq] at hx
    have hleaf : ∀ v, Faith (.record fs) v → ∃ xs, v = .record xs ∧ xs.length = fs.length ∧
        allConform xs fs = true := by
      intro v hv
      cases v <;> simp only [Faith, conforms, Bool.false_eq_true, false_and] at hv
      rename_i xs
      simp only [Bool.and_eq_true, beq_iff_eq] at hv
      exact ⟨xs, rfl, hv.1.1, hv.1.2⟩
    cases w
    case edges =>
      cases he : isEdges fs
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
        simp only [accepts, Value.widened_record, reads, Bool.and_eq_false_iff, List.all_eq_false,
          lookup_widened]
        simp only [isEdges, Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq, List.all_eq_false] at he
        rcases he with he | ⟨n, hn', hk⟩
        · exact .inl (.inl (by simpa [hl] using he))
        · have hl' : fs.lookup n = none := by
            cases h : fs.lookup n with
            | none => rfl
            | some u =>
              rw [Fields.hasKey_eq] at hk
              exact absurd (List.any_eq_true.2 ⟨_, Fields.mem_of_lookup fs h, by simp⟩) hk
          refine .inr ⟨n, hn', ?_⟩
          simp [lookup_none_of_exact hx.1 hl ha hl']
      · simp only [satisfies, he, Bool.true_and, satisfiesFields_eq, List.all_eq_false] at hs
        obtain ⟨⟨k, u⟩, hm, hsu⟩ := hs
        have hfl : fs.lookup k = some u := by
          rw [Fields.lookup_eq]; exact lookup_of_mem _ hx.1 _ hm
        have := Fields.sizeOf_lt_of_mem fs hm
        obtain ⟨q, b, hq, hb, hf⟩ := satisfies_bad .length u (Fields.exact_of_mem fs hx.2 hm) (by simpa using hsu)
        refine ⟨.field k :: q, b, by simp [Ty.via, hfl, hq], fun v hv => ?_,
          Firm.step rfl (by simp [Want.isListed]) hf⟩
        obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
        have ha := hb x hxv
        simp only [accepts, Value.widened_record, reads, Bool.and_eq_false_iff, List.all_eq_false,
          lookup_widened]
        refine .inr ⟨k, edge_of_isEdges he hm, ?_⟩
        simpa [hxl, accepts, reads] using ha
    case finish =>
      simp only [satisfies] at hs
      rw [satisfiesFinish_eq, List.all_eq_false] at hs
      obtain ⟨⟨k, t⟩, hm, hsk⟩ := hs
      have hfl : fs.lookup k = some t := by
        rw [Fields.lookup_eq]; exact lookup_of_mem _ hx.1 _ hm
      have hrec : ∀ xs : List (String × Value), ∀ x, xs.lookup k = some x → finishField k x.widened = false →
          accepts .finish (.record xs) = false := fun xs x hxk hb => by
        simp only [accepts, Value.widened_record, reads, finishReads, List.all_eq_false]
        exact ⟨_, mem_widened hxk, by simpa using hb⟩
      cases hk : finishWant k with
      | none =>
        refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
        have hxl := allConform_lookup xs k t fs ha hfl
        cases hxk : xs.lookup k with
        | none => simp [hxk] at hxl
        | some x => exact hrec xs x hxk (by simp [finishField, hk])
      | some w =>
        simp only [hk] at hsk
        have := Fields.sizeOf_lt_of_mem fs hm
        obtain ⟨q, b, hq, hb', hf⟩ := satisfies_bad w t (Fields.exact_of_mem fs hx.2 hm) (by simpa using hsk)
        refine ⟨.field k :: q, b, by simp [Ty.via, hfl, hq], fun v hv => ?_,
          Firm.step rfl (part_unlisted (finishWant_part hk)) hf⟩
        obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
        refine hrec xs x hxl ?_
        have := hb' x hxv
        rw [accepts_part (finishWant_part hk)] at this
        simpa [finishField, hk] using this
    case edge =>
      simp only [satisfies, Bool.and_eq_false_iff] at hs
      have hrec : ∀ xs : List (String × Value), ∀ k x, xs.lookup k = some x → edgeField k x.widened = false →
          accepts .edge (.record xs) = false := fun xs k x hxk hb => by
        simp only [accepts, Value.widened_record, reads, edgeSide, Bool.and_eq_false_iff, List.all_eq_false]
        exact .inl ⟨_, mem_widened hxk, by simpa using hb⟩
      rcases hs with hs | hs
      · rw [satisfiesEdge_eq, List.all_eq_false] at hs
        obtain ⟨⟨k, t⟩, hm, hsk⟩ := hs
        have hfl : fs.lookup k = some t := by
          rw [Fields.lookup_eq]; exact lookup_of_mem _ hx.1 _ hm
        have := Fields.sizeOf_lt_of_mem fs hm
        by_cases hme : edgeMeasure k = true
        · simp only [hme, ite_true] at hsk
          obtain ⟨q, m, hq, hqm, hne, hm'⟩ := measure_path t (by simpa using hsk)
          refine ⟨.field k :: q, m, by simp [Ty.via, hfl, hq], fun v hv => ?_,
            .inl (by rw [List.all_cons, members_firm q hqm]; rfl)⟩
          obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
          rw [via_members hqm] at hxv
          exact hrec xs k x hxl (by simp [edgeField, hme, measure_leaf hne hm' hxv.1])
        · simp only [hme, Bool.false_eq_true, ite_false] at hsk
          by_cases hka : k = "angle"
          · subst hka
            simp only [beq_self_eq_true, ite_true] at hsk
            obtain ⟨q, b, hq, hb', hf⟩ := satisfies_bad .angle t (Fields.exact_of_mem fs hx.2 hm) (by simpa using hsk)
            refine ⟨.field "angle" :: q, b, by simp [Ty.via, hfl, hq], fun v hv => ?_,
              Firm.step rfl (by simp [Want.isListed]) hf⟩
            obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
            have := hb' x hxv
            simp only [accepts, reads] at this
            refine hrec xs "angle" x hxl ?_
            cases h : x.widened <;> simp_all [edgeField, edgeMeasure, Value.isAngle]
          · by_cases hkr : k = "plateau_radius"
            · subst hkr
              simp only [beq_self_eq_true, ite_true, show ("plateau_radius" == "angle") = false from rfl,
                Bool.false_eq_true, ite_false] at hsk
              obtain ⟨q, b, hq, hb', hf⟩ := satisfies_bad .length t (Fields.exact_of_mem fs hx.2 hm) (by simpa using hsk)
              refine ⟨.field "plateau_radius" :: q, b, by simp [Ty.via, hfl, hq], fun v hv => ?_,
                Firm.step rfl (by simp [Want.isListed]) hf⟩
              obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
              have := hb' x hxv
              simp only [accepts, reads] at this
              exact hrec xs "plateau_radius" x hxl (by simp [edgeField, edgeMeasure, this])
            · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
              obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
              have hxl := allConform_lookup xs k t fs ha hfl
              cases hxk : xs.lookup k with
              | none => simp [hxk] at hxl
              | some x => exact hrec xs k x hxk (by simp [edgeField, hme, hka, hkr])
      · simp only [List.all_eq_false] at hs
        obtain ⟨k, hk, hno⟩ := hs
        refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
        have hl' : fs.lookup k = none := by
          cases h' : fs.lookup k with
          | none => rfl
          | some u =>
            have h1 : fs.hasKey k = true := by
              rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨_, Fields.mem_of_lookup fs h', by simp⟩
            simp [h1] at hno
        have hxk := lookup_none_of_exact hx.1 hl ha hl'
        have hno' : ∀ p ∈ xs, p.1 ≠ k := fun p hp hk' => by
          have := List.lookup_eq_none_iff.1 hxk p hp
          simp_all
        simp only [accepts, Value.widened_record, reads, edgeSide, Bool.and_eq_false_iff, List.all_eq_false]
        right
        refine ⟨k, hk, ?_⟩
        simpa [List.any_map, Function.comp_def, List.any_eq_false] using fun x hx => hno' (k, x) hx rfl
    case carve =>
      simp only [satisfies] at hs
      cases hb : fs.hasKey "by"
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
        have hl' : fs.lookup "by" = none := by
          cases h' : fs.lookup "by" with
          | none => rfl
          | some u =>
            rw [Fields.hasKey_eq] at hb
            have h1 : (fs.toList.any fun x : String × Ty => x.1 == "by") = true :=
              List.any_eq_true.2 ⟨_, Fields.mem_of_lookup fs h', beq_self_eq_true "by"⟩
            rw [hb] at h1
            exact absurd h1 (by simp)
        simp only [accepts, Value.widened_record, reads]
        exact carveOne_no_by (lookup_none_of_exact hx.1 hl ha hl')
      · simp only [hb, Bool.true_and, satisfiesCarve_eq, List.all_eq_false] at hs
        obtain ⟨⟨k, t⟩, hm, hsk⟩ := hs
        have hfl : fs.lookup k = some t := by
          rw [Fields.lookup_eq]; exact lookup_of_mem _ hx.1 _ hm
        cases hk : carveWant k with
        | none =>
          refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
          obtain ⟨xs, rfl, hl, ha⟩ := hleaf v hv
          have hxl := allConform_lookup xs k t fs ha hfl
          cases hxk : xs.lookup k with
          | none => simp [hxk] at hxl
          | some x =>
            simp only [accepts, Value.widened_record, reads]
            exact carveOne_bad (mem_widened hxk) (by simp [carveField, hk])
        | some w =>
          simp only [hk] at hsk
          have := Fields.sizeOf_lt_of_mem fs hm
          obtain ⟨q, b, hq, hb', hf⟩ := satisfies_bad w t (Fields.exact_of_mem fs hx.2 hm) (by simpa using hsk)
          refine ⟨.field k :: q, b, by simp [Ty.via, hfl, hq], fun v hv => ?_,
            Firm.step rfl (carveWant_unlisted hk) hf⟩
          obtain ⟨xs, x, rfl, hxl, hxv⟩ := hv
          simp only [accepts, Value.widened_record, reads]
          exact carveOne_bad (mem_widened hxl) (by rw [carveField_accepts hk]; exact hb' x hxv)
    all_goals
      refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
      obtain ⟨xs, rfl, -, -⟩ := hleaf v hv
      simp [accepts, reads, albedoOk, extentOk, isPx, dimOf]
  | list e =>
    have he : e.exact = true := by simpa [Ty.exact] using hx
    have hleaf : ∀ v, Faith (.list e) v → ∃ xs, v = .list xs := by
      intro v hv
      cases v <;> simp only [Faith, conforms, Bool.false_eq_true, false_and] at hv
      exact ⟨_, rfl⟩
    cases w
    case list => simp [satisfies] at hs
    -- Of three, which no pair, edges, corners nor outline is.
    case pair | edges | corners | outline =>
      refine ⟨[.long], .tuple (.cons e (.cons e (.cons e .nil))), by simp [Ty.via], fun v hv => ?_,
        .inr ⟨by simp [Want.isListed], by simp [Ty.topList]⟩⟩
      simp only [Value.Via] at hv
      obtain ⟨hc, -⟩ := hv
      cases v <;> simp only [conforms, Bool.false_eq_true] at hc
      rename_i xs
      rcases xs with _ | ⟨a, _ | ⟨b, _ | ⟨c, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [argsConform] at hc
      exact three_refused (by simp [Want.isListed]) a b c
    case carve =>
      simp only [satisfies] at hs
      obtain ⟨q, m, hq, hqm, hne, hcm, hxm⟩ := carve_leaf e hs
      have hsz := via_sizeOf q hqm e m hq
      -- The list with an element no carve, at a place in it, or as it is.
      have hlist : ∀ xs : List Value, ∀ x ∈ xs, carveOne x.widened = false →
          accepts .carve (.list xs) = false := fun xs x hx hb => by
        simp only [accepts, Value.widened_list, reads, Bool.and_eq_false_iff, List.all_eq_false, List.mem_map]
        exact .inr ⟨_, ⟨x, hx, rfl⟩, by simp [hb]⟩
      by_cases hrec : ∃ fs, m = .record fs
      · obtain ⟨fs, rfl⟩ := hrec
        have hsm : satisfies .carve (.record fs) = false := by simpa [satisfies, carveMembers] using hcm
        have : 1 + sizeOf fs ≤ sizeOf e := by simpa using hsz
        obtain ⟨q', b, hq', hb, hf⟩ := satisfies_bad .carve (.record fs) (hxm he) hsm
        refine ⟨.elem :: (q ++ q'), b, by simp [Ty.via, via_append, hq, hq'], fun v hv => ?_,
          .inl (by rw [List.all_cons, List.all_append, members_firm q hqm, hf.firm (by simp [Want.isListed])]; rfl)⟩
        obtain ⟨xs, rfl, x, hx, hxv⟩ := hv
        rw [Value.Via_append hqm] at hxv
        exact hlist xs x hx (carveOne_of_accepts (hb x hxv))
      · have hu : m ≠ .unknown := by rintro rfl; simp [carveMembers] at hcm
        refine ⟨.elem :: q, m, by simp [Ty.via, hq], fun v hv => ?_, .inl (by rw [List.all_cons, members_firm q hqm]; rfl)⟩
        obtain ⟨xs, rfl, x, hx, hxv⟩ := hv
        rw [via_members hqm] at hxv
        exact hlist xs x hx (not_record_of (fun fs h => hrec ⟨fs, h⟩) hne hu hxv.1)
    all_goals
      refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
      obtain ⟨xs, rfl⟩ := hleaf v hv
      simp [accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf]
  | tuple ts =>
    have htx : ts.exact = true := by simpa [Ty.exact] using hx
    have hleaf : ∀ v, Faith (.tuple ts) v → ∃ xs, v = .list xs ∧ argsConform xs ts = true := by
      intro v hv
      cases v <;> simp only [Faith, conforms, Bool.false_eq_true, false_and] at hv
      exact ⟨_, rfl, hv.1⟩
    -- A refused element type's place, in its place in the list.
    have ih : ∀ (w' : Want) (i : Nat) (t : Ty), ts.toList[i]? = some t → satisfies w' t = false →
        ∃ q b, (Ty.tuple ts).via (.nth i :: q) = some b ∧
          (∀ x, x.Via q (Faith b) → accepts w' x = false) ∧ Firm w' t q := by
      intro w' i t hi hst
      have := Tys.sizeOf_lt_of_mem ts (List.mem_of_getElem? hi)
      obtain ⟨q, b, hq, hb, hf⟩ := satisfies_bad w' t (Tys.exact_of_mem ts htx (List.mem_of_getElem? hi)) hst
      exact ⟨q, b, by simp [Ty.via, hi, hq], hb, hf⟩
    have hlisted : ∀ w', w'.isListed = true → listed w' (.tuple ts) = false →
        ∃ q b, (Ty.tuple ts).via q = some b ∧ (∀ v, v.Via q (Faith b) → accepts w' v = false) ∧
          Firm w' (.tuple ts) q := by
      intro w' hwl hs
      simp only [listed, Bool.and_eq_false_iff, satisfiesAll_eq, List.all_eq_false] at hs
      rcases hs with hcnt | ⟨t, ht, hst⟩
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hc⟩ := hleaf v hv
        exact listed_bad hwl (.inr (by rw [argsConform_length xs ts hc]; exact hcnt))
      · obtain ⟨i, hi⟩ := List.mem_iff_getElem?.1 ht
        obtain ⟨q, b, hq, hb, hf⟩ := ih _ i t hi (by simpa using hst)
        refine ⟨.nth i :: q, b, hq, fun v hv => ?_,
          Firm.step rfl (by cases w' <;> simp [Want.each, Want.isListed]) hf⟩
        obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
        exact listed_bad hwl (.inl ⟨x, List.mem_of_getElem? hx, hb x hxv⟩)
    cases w
    case pair => exact hlisted .pair rfl (by simpa [satisfies] using hs)
    case edges => exact hlisted .edges rfl (by simpa [satisfies] using hs)
    case corners => exact hlisted .corners rfl (by simpa [satisfies] using hs)
    case outline =>
      have hread : ∀ xs : List Value, xs.length ≠ 2 → accepts .outline (.list xs) = false := by
        intro xs hl
        match xs, hl with
        | [], _ | [_], _ | _ :: _ :: _ :: _, _ => simp [accepts, reads]
        | [_, _], hl => simp at hl
      rcases ts with _ | ⟨a, _ | ⟨f, _ | ⟨g, rest⟩⟩⟩
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hc⟩ := hleaf v hv
        exact hread xs (by simp [argsConform_length xs _ hc, Tys.length])
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hc⟩ := hleaf v hv
        exact hread xs (by simp [argsConform_length xs _ hc, Tys.length])
      · simp only [satisfies, Bool.and_eq_false_iff] at hs
        rcases hs with h | h
        · obtain ⟨q, b, hq, hb, hf⟩ := ih .length 0 a (by simp) h
          refine ⟨.nth 0 :: q, b, hq, fun v hv => ?_, Firm.step rfl (by simp [Want.isListed]) hf⟩
          obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
          have ha := hb x hxv
          match xs, hx with
          | [y, z], hx =>
            simp only [List.getElem?_cons_zero, Option.some.injEq] at hx
            subst hx
            simp_all [accepts, reads]
          | [], _ | [_], _ | _ :: _ :: _ :: _, _ => exact hread _ (by simp)
        · obtain ⟨q, b, hq, hb, hf⟩ := ih .finish 1 f (by simp) h
          refine ⟨.nth 1 :: q, b, hq, fun v hv => ?_, Firm.step rfl (by simp [Want.isListed]) hf⟩
          obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
          have ha := hb x hxv
          match xs, hx with
          | [y, z], hx =>
            simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at hx
            subst hx
            simp_all [accepts, reads]
          | [], _ | [_], _ | _ :: _ :: _ :: _, _ => exact hread _ (by simp)
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hc⟩ := hleaf v hv
        exact hread xs (by simp [argsConform_length xs _ hc, Tys.length])
    case carve =>
      simp only [satisfies, Bool.and_eq_false_iff, decide_eq_false_iff_not] at hs
      rcases hs with h | h
      · refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
        obtain ⟨xs, rfl, hc⟩ := hleaf v hv
        simp only [accepts, Value.widened_list, reads, List.length_map, argsConform_length xs ts hc,
          Bool.and_eq_false_iff, decide_eq_false_iff_not]
        exact .inl h
      · obtain ⟨t, ht, ht'⟩ := carveMemberAll_false ts h
        obtain ⟨i, hi⟩ := List.mem_iff_getElem?.1 ht
        obtain ⟨q, m, hq, hqm, hne, hcm, hxm⟩ := carve_leaf t ht'
        have hsz := via_sizeOf q hqm t m hq
        have htlt := Tys.sizeOf_lt_of_mem ts ht
        by_cases hrec : ∃ fs, m = .record fs
        · obtain ⟨fs, rfl⟩ := hrec
          have hsm : satisfies .carve (.record fs) = false := by simpa [satisfies, carveMembers] using hcm
          have : 1 + sizeOf fs ≤ sizeOf t := by simpa using hsz
          obtain ⟨q', b, hq', hb, hf⟩ := satisfies_bad .carve (.record fs) (hxm (Tys.exact_of_mem ts htx ht)) hsm
          refine ⟨.nth i :: (q ++ q'), b, by simp [Ty.via, hi, via_append, hq, hq'], fun v hv => ?_,
            .inl (by rw [List.all_cons, List.all_append, members_firm q hqm, hf.firm (by simp [Want.isListed])]; rfl)⟩
          obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
          rw [Value.Via_append hqm] at hxv
          exact carve_list_bad xs x (List.mem_of_getElem? hx) (carveOne_of_accepts (hb x hxv))
        · have hu : m ≠ .unknown := by rintro rfl; simp [carveMembers] at hcm
          refine ⟨.nth i :: q, m, by simp [Ty.via, hi, hq], fun v hv => ?_,
            .inl (by rw [List.all_cons, members_firm q hqm]; rfl)⟩
          obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
          rw [via_members hqm] at hxv
          exact carve_list_bad xs x (List.mem_of_getElem? hx) (not_record_of (fun fs h => hrec ⟨fs, h⟩) hne hu hxv.1)
    all_goals
      clear ih hlisted
      refine ⟨[], _, rfl, fun v hv => ?_, .inl rfl⟩
      obtain ⟨xs, rfl, -⟩ := hleaf v hv
      simp_all [satisfies, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf]
  | _ => exact ⟨[], _, rfl, leaf_bad w _ (by first | (simp [Ty.simple]; done) | simpa [Ty.simple, Ty.exact] using hx) (by simp) hs,
    .inl rfl⟩
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-! ## A place in a join -/

/-- The shapes a join takes: one side, the join of two lists' elements, the
fields of two records of the same names joined, a union of the two, or a
type with no place in it but itself. -/
theorem join_cases (a c : Ty) :
    a.join c = a ∨
    (∃ a' c', a = .list a' ∧ c = .list c' ∧ a.join c = .list (a'.join c')) ∨
    (∃ as cs, a = .tuple as ∧ c = .tuple cs ∧ a.join c = .tuple (as.zipJoin cs)) ∨
    (∃ fa fb, a = .record fa ∧ c = .record fb ∧ fa.keysIn fb = true ∧ a.join c = .record (fa.joinWith fb)) ∨
    a.join c = .either (a.union c) ∨
    (∀ s q, (a.join c).via (s :: q) = none) := by
  have hrest : ∀ x y : Ty, x.joinRest y = .either (x.union y) ∨ ∀ s q, (x.joinRest y).via (s :: q) = none := by
    intro x y
    unfold Ty.joinRest
    split
    · right; intro s q; cases s <;> simp [Ty.via]
    · split
      · exact .inl rfl
      · right; intro s q; cases s <;> simp [Ty.via]
  rw [Ty.join.eq_def]
  split
  · exact .inl rfl
  · split
    all_goals first
      | (right; right; right; right; right; intro s q; cases s <;> simp [Ty.via]; done)
      | (right; left; exact ⟨_, _, rfl, rfl, rfl⟩)
      | skip
    · rename_i as cs _
      split
      · exact .inr (.inr (.inl ⟨as, cs, rfl, rfl, rfl⟩))
      · rcases hrest (.tuple as) (.tuple cs) with h | h
        · exact .inr (.inr (.inr (.inr (.inl h))))
        · exact .inr (.inr (.inr (.inr (.inr h))))
    · rename_i fa fb _
      split
      · rename_i h
        simp only [Bool.and_eq_true] at h
        exact .inr (.inr (.inr (.inl ⟨fa, fb, rfl, rfl, h.2, rfl⟩)))
      · exact .inr (.inr (.inr (.inr (.inl rfl))))
    · rcases hrest _ _ with h | h
      · exact .inr (.inr (.inr (.inr (.inl h))))
      · exact .inr (.inr (.inr (.inr (.inr h))))

/-- The place in a list of three of the same: it. -/
theorem three_get? {j u : Ty} {i : Nat} (h : [j, j, j][i]? = some u) : u = j ∧ i < 3 := by
  rcases i with _ | _ | _ | i <;> simp_all

theorem three_get_value {x : Value} {i : Nat} (h : i < 3) : [x, x, x][i]? = some x := by
  rcases i with _ | _ | _ | i <;> simp_all <;> omega

theorem three_get?' {j : Ty} {i : Nat} (h : i < 3) : [j, j, j][i]? = some j := by
  rcases i with _ | _ | _ | i <;> simp_all <;> omega

/-- Of a value with a value of `b'` at `q'`, a value of `b` at `q`; and `q'`
firm where `q` is. -/
def Carries (q' : List Pick) (b' : Ty) (q : List Pick) (b : Ty) : Prop :=
  (q.all Pick.firm = true → q'.all Pick.firm = true) ∧ ∀ v : Value, v.Via q' (Faith b') → v.Via q (Faith b)

theorem Carries.refl (q : List Pick) (b : Ty) : Carries q b q b := ⟨id, fun _ h => h⟩

theorem mem_members {m a : Ty} (h : m ∈ a.members.toList) : (∃ ts, a = .either ts ∧ m ∈ ts.toList) ∨ m = a := by
  cases a <;> simp_all [Ty.members]

/-- A member of a union a join makes, of a side, is a place in that side. -/
theorem member_side {m s : Ty} {q : List Pick} {b : Ty} (hm : m ∈ s.members.toList) (h : m.via q = some b) :
    ∃ q', s.via q' = some b ∧ Carries q' b (.member m :: q) b := by
  rcases mem_members hm with ⟨ts, rfl, hts⟩ | rfl
  · exact ⟨.member m :: q, by simp [Ty.via, hts, h], Carries.refl _ _⟩
  · exact ⟨q, h, fun hq => by simpa [Pick.firm] using hq, fun v hv => by simpa [Value.Via] using hv⟩

/-- **A place in a join is a place in a side.** A value with a value of the
side's place there has a value of the join's. -/
theorem join_via : (q : List Pick) → (a c b : Ty) → (a.join c).via q = some b →
    ∃ s q' b', (s = a ∨ s = c) ∧ s.via q' = some b' ∧ Carries q' b' q b
  | [], a, c, b, h => by
    simp only [Ty.via_nil, Option.some.injEq] at h
    subst h
    by_cases ha : a = .num (.known .none)
    · exact ⟨a, [], a, .inl rfl, rfl, fun _ => rfl, fun v hv => ⟨conforms_join_left v a c hv.1, fun _ => hv.2 ha⟩⟩
    by_cases hc : c = .num (.known .none)
    · exact ⟨c, [], c, .inr rfl, rfl, fun _ => rfl, fun v hv => ⟨conforms_join_right v a c hv.1, fun _ => hv.2 hc⟩⟩
    refine ⟨a, [], a, .inl rfl, rfl, fun _ => rfl, fun v hv => ⟨conforms_join_left v a c hv.1, fun hj => ?_⟩⟩
    rcases join_bare hj with h | h <;> simp_all
  | s :: q, a, c, b, h => by
    rcases join_cases a c with hj | ⟨a', c', rfl, rfl, hj⟩ | ⟨as, cs, rfl, rfl, hj⟩ | ⟨fa, fb, rfl, rfl, hk, hj⟩ | hj | hj
    · rw [hj] at h
      exact ⟨a, s :: q, b, .inl rfl, h, Carries.refl _ _⟩
    · rw [hj] at h
      cases s with
      | elem =>
        simp only [Ty.via] at h
        obtain ⟨s', q', b', hs, hq, hc⟩ := join_via q a' c' b h
        refine ⟨.list s', .elem :: q', b', by rcases hs with rfl | rfl <;> simp, by simp [Ty.via, hq],
          fun hf => firm_cons rfl (hc.1 (firm_tail hf)), ?_⟩
        intro v hv
        obtain ⟨xs, rfl, x, hx, hxv⟩ := hv
        exact ⟨xs, rfl, x, hx, hc.2 x hxv⟩
      | long =>
        simp only [Ty.via] at h
        cases q with
        | nil =>
          simp only [Ty.via_nil, Option.some.injEq] at h
          subst h
          refine ⟨.list a', [.long], .tuple (.cons a' (.cons a' (.cons a' .nil))), .inl rfl, by simp [Ty.via],
            fun hf => by simp [Pick.firm] at hf, fun v hv => ?_⟩
          simp only [Value.Via] at hv ⊢
          obtain ⟨hc, -⟩ := hv
          refine ⟨?_, fun h => by cases h⟩
          cases v <;> simp only [conforms, Bool.false_eq_true] at hc
          rename_i xs
          rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨z, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [argsConform] at hc
          simp [conforms, argsConform, conforms_join_left _ _ _ hc.1, conforms_join_left _ _ _ hc.2.1,
            conforms_join_left _ _ _ hc.2.2]
        | cons s q =>
          cases s with
          | nth i =>
            simp only [Ty.via, Tys.toList_cons, Tys.toList_nil] at h
            split at h
            · rename_i u hu
              obtain ⟨rfl, hi⟩ := three_get? hu
              obtain ⟨s', q', b', hs, hq, hc⟩ := join_via q a' c' b h
              refine ⟨.list s', .long :: .nth i :: q', b', by rcases hs with rfl | rfl <;> simp,
                by simp [Ty.via, three_get?' hi, hq], fun hf => by simp [Pick.firm] at hf, fun v hv => ?_⟩
              obtain ⟨xs, x, rfl, hx, hxv⟩ := hv
              exact ⟨xs, x, rfl, hx, hc.2 x hxv⟩
            · simp at h
          | _ => simp [Ty.via] at h
      | _ => simp [Ty.via] at h
    · rw [hj] at h
      cases s with
      | nth i =>
        simp only [Ty.via] at h
        cases hz : (as.zipJoin cs).toList[i]? with
        | none => simp [hz] at h
        | some u =>
          simp only [hz] at h
          obtain ⟨x, y, hx, hy, rfl⟩ := Tys.zipJoin_get? as cs hz
          obtain ⟨s', q', b', hs, hq, hc⟩ := join_via q x y b h
          have hcar : Carries (.nth i :: q') b' (.nth i :: q) b :=
            ⟨fun hf => firm_cons rfl (hc.1 (firm_tail hf)), fun v hv => by
              obtain ⟨xs, z, rfl, hz', hzv⟩ := hv
              exact ⟨xs, z, rfl, hz', hc.2 z hzv⟩⟩
          rcases hs with rfl | rfl
          · exact ⟨.tuple as, .nth i :: q', b', .inl rfl, by simp [Ty.via, hx, hq], hcar⟩
          · exact ⟨.tuple cs, .nth i :: q', b', .inr rfl, by simp [Ty.via, hy, hq], hcar⟩
      | _ => simp [Ty.via] at h
    · rw [hj] at h
      cases s <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i k
      rw [Fields.joinWith_lookup] at h
      cases ha : fa.lookup k with
      | none => simp [ha] at h
      | some ua =>
        simp only [ha, Option.map_some] at h
        obtain ⟨ub, hb⟩ : ∃ ub, fb.lookup k = some ub := by
          apply Fields.lookup_of_hasKey
          rw [Fields.keysIn_eq, List.all_eq_true] at hk
          simpa using hk _ (Fields.mem_of_lookup fa ha)
        rw [hb, Option.getD_some] at h
        obtain ⟨s', q', b', hs, hq, hc⟩ := join_via q ua ub b h
        have hcar : Carries (.field k :: q') b' (.field k :: q) b := by
          refine ⟨fun hf => firm_cons rfl (hc.1 (firm_tail hf)), fun v hv => ?_⟩
          obtain ⟨xs, x, rfl, hl, hxv⟩ := hv
          exact ⟨xs, x, rfl, hl, hc.2 x hxv⟩
        rcases hs with rfl | rfl
        · exact ⟨.record fa, .field k :: q', b', .inl rfl, by simp [Ty.via, ha, hq], hcar⟩
        · exact ⟨.record fb, .field k :: q', b', .inr rfl, by simp [Ty.via, hb, hq], hcar⟩
    · rw [hj] at h
      cases s <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i m
      split at h
      · rename_i hm
        rw [Ty.union, Tys.mem_addAll] at hm
        rcases hm with hm | hm
        · obtain ⟨q', hq, hc⟩ := member_side hm h
          exact ⟨a, q', b, .inl rfl, hq, hc⟩
        · obtain ⟨q', hq, hc⟩ := member_side hm h
          exact ⟨c, q', b, .inr rfl, hq, hc⟩
      · simp at h
    · simp [hj] at h
termination_by q => q.length

/-- A place in a join of a list's elements is a place in one of them. -/
theorem foldl_join_via (q : List Pick) (b : Ty) : (ts : List Ty) → (acc : Ty) →
    (ts.foldl Ty.join acc).via q = some b →
    ∃ s q' b', (s = acc ∨ s ∈ ts) ∧ s.via q' = some b' ∧ Carries q' b' q b
  | [], acc, h => ⟨acc, q, b, .inl rfl, h, Carries.refl _ _⟩
  | t :: ts, acc, h => by
    obtain ⟨s, q', b', hs, hq, hc⟩ := foldl_join_via q b ts (acc.join t) h
    rcases hs with rfl | hs
    · obtain ⟨s'', q'', b'', hs'', hq'', hc''⟩ := join_via q' acc t b' hq
      refine ⟨s'', q'', b'', ?_, hq'', fun hf => hc''.1 (hc.1 hf), fun v hv => hc.2 v (hc''.2 v hv)⟩
      rcases hs'' with rfl | rfl
      · exact .inl rfl
      · exact .inr List.mem_cons_self
    · exact ⟨s, q', b', .inr (List.mem_cons_of_mem _ hs), hq, hc⟩

theorem joinAll_via {q : List Pick} {b : Ty} {ts : List Ty} (hne : ts ≠ []) (h : (Ty.joinAll ts).via q = some b) :
    ∃ s ∈ ts, ∃ q' b', s.via q' = some b' ∧ Carries q' b' q b := by
  cases ts with
  | nil => exact absurd rfl hne
  | cons t ts =>
    obtain ⟨s, q', b', hs, hq, hc⟩ := foldl_join_via q b ts t h
    rcases hs with rfl | hs
    · exact ⟨s, List.mem_cons_self, q', b', hq, hc⟩
    · exact ⟨s, List.mem_cons_of_mem _ hs, q', b', hq, hc⟩

/-! ## Values of the names' types -/

mutual

/-- A value of a type, where it has one, each list in it of one element. -/
def Ty.full : Ty → Value
  | .num (.known u) => .num u
  | .num .unknown => .num .none
  | .int => .int
  | .str => .str ""
  | .lit s => .str s
  | .bool => .bool
  | .colour => .colour
  | .finish => .finish
  | .range => .range
  | .material => .material
  | .list t => .list [t.full]
  | .tuple ts => .list ts.full
  | .record fs => .record (fs.fullWith "" none)
  | .ident n => .name n
  | .word => .name ""
  | .indexed => .indexed ""
  | .tagged n ts => .call n ts.full
  | .either (.cons t _) => t.full
  | .either .nil => .nil
  | .unknown => .nil

def Tys.full : Tys → List Value
  | .nil => []
  | .cons t ts => t.full :: ts.full

/-- A record type's fields' values, the field `n` being `x` where `x` is
given. -/
def Fields.fullWith (n : String) (x : Option Value) : Fields → List (String × Value)
  | .nil => []
  | .cons k t fs => (k, if k == n then x.getD t.full else t.full) :: fs.fullWith n x

end

theorem allHold_skip (k : String) (x : Value) (xs : List (String × Value)) :
    (rest : Fields) → rest.hasKey k = false → allHold ((k, x) :: xs) rest = allHold xs rest
  | .nil, _ => by simp [allHold]
  | .cons j u r, h => by
    simp only [Fields.hasKey, Bool.or_eq_false_iff] at h
    have hj : (j == k) = false := h.1
    simp only [allHold, List.lookup_cons, allHold_skip k x xs r h.2]
    simp [hj]

theorem Fields.fullWith_length (n : String) (x : Option Value) : (fs : Fields) →
    (fs.fullWith n x).length = fs.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.fullWith, Fields.length, Fields.fullWith_length n x fs]

theorem Fields.fullWith_lookup (n : String) (v : Value) :
    (fs : Fields) → fs.hasKey n = true → (fs.fullWith n (some v)).lookup n = some v
  | .nil, h => by simp [Fields.hasKey] at h
  | .cons k _ fs, h => by
    by_cases hk : k = n
    · subst hk; simp [Fields.fullWith]
    · simp only [Fields.hasKey, Bool.or_eq_true, beq_iff_eq, hk, false_or] at h
      have hk' : (n == k) = false := beq_false_of_ne (Ne.symm hk)
      have hk'' : (k == n) = false := beq_false_of_ne hk
      simp [Fields.fullWith, List.lookup_cons, hk', Fields.fullWith_lookup n v fs h]

mutual

theorem holds_full (t : Ty) (hw : t.wf = true) : holds t.full t = true ∧ t.full.Full := by
  cases t with
  | num u => cases u <;> exact ⟨by simp [Ty.full, holds, Unit.sameQuantity], full_scalar rfl⟩
  | list e =>
    have h := holds_full e (by simpa [Ty.wf] using hw)
    refine ⟨by simp [Ty.full, holds, h.1], .list (by simp) (by simp [h.2])⟩
  | record fs =>
    have h := fields_full "" none fs (by simpa [Ty.wf] using hw) (by simp)
    simp only [Ty.full, holds, Fields.fullWith_length, beq_self_eq_true, Bool.true_and]
    exact ⟨h.1, .record h.2⟩
  | either ts =>
    cases ts with
    | nil => simp [Ty.wf] at hw
    | cons u us =>
      simp only [Ty.wf, Tys.wf, Bool.and_eq_true] at hw
      have h := holds_full u hw.1
      simp [Ty.full, holds, anyHolds, h.1, h.2]
  | tagged n ts =>
    have h := args_full ts (by simpa [Ty.wf] using hw)
    simp only [Ty.full, holds, beq_self_eq_true, Bool.true_and]
    exact ⟨h.1, .call h.2⟩
  | tuple ts =>
    have h := args_full ts (Ty.wf_tuple hw)
    refine ⟨by simp [Ty.full, holds, h.1], .list ?_ h.2⟩
    cases ts with
    | nil => simp [Ty.wf] at hw
    | cons => simp [Tys.full]
  | _ => exact ⟨by simp [Ty.full, holds], full_scalar rfl⟩

theorem args_full (ts : Tys) (hw : ts.wf = true) : argsHold ts.full ts = true ∧ ∀ x ∈ ts.full, x.Full := by
  cases ts with
  | nil => simp [Tys.full, argsHold]
  | cons t rest =>
    simp only [Tys.wf, Bool.and_eq_true] at hw
    have h := holds_full t hw.1
    have hr := args_full rest hw.2
    simp only [Tys.full, argsHold, h.1, hr.1, Bool.and_self, List.mem_cons, forall_eq_or_imp]
    exact ⟨trivial, h.2, hr.2⟩

theorem fields_full (n : String) (x : Option Value) (fs : Fields) (hw : fs.wf = true)
    (hx : ∀ v, x = some v → (∀ t, (n, t) ∈ fs.toList → holds v t = true) ∧ v.Full) :
    allHold (fs.fullWith n x) fs = true ∧ ∀ p ∈ fs.fullWith n x, p.2.Full := by
  cases fs with
  | nil => simp [allHold, Fields.fullWith]
  | cons k t rest =>
    simp only [Fields.wf, Bool.and_eq_true, Bool.not_eq_true'] at hw
    have ht := holds_full t hw.1.2
    have hv : holds (if k == n then x.getD t.full else t.full) t = true ∧
        (if k == n then x.getD t.full else t.full).Full := by
      by_cases hk : k = n
      · subst hk
        cases x with
        | none => simpa using ht
        | some v =>
          obtain ⟨h1, h2⟩ := hx v rfl
          simpa using ⟨h1 t (by simp [Fields.toList]), h2⟩
      · simpa [hk] using ht
    have hr := fields_full n x rest hw.2 fun v hv' =>
      ⟨fun u hu => (hx v hv').1 u (by simp [Fields.toList, hu]), (hx v hv').2⟩
    simp only [Fields.fullWith, allHold, List.lookup_cons, beq_self_eq_true, hv.1,
      Bool.true_and, List.mem_cons, forall_eq_or_imp]
    rw [allHold_skip k _ _ rest hw.1.1]
    exact ⟨hr.1, hv.2, hr.2⟩

end

theorem Tys.full_length : (ts : Tys) → ts.full.length = ts.toList.length
  | .nil => rfl
  | .cons _ ts => by simp [Tys.full, Tys.full_length ts]

/-- A tuple's value with the element in a place replaced by one of the
place's type. -/
theorem argsHold_set : (xs : List Value) → (ts : Tys) → argsHold xs ts = true → {i : Nat} → {u : Ty} →
    ts.toList[i]? = some u → {x : Value} → holds x u = true → argsHold (xs.set i x) ts = true
  | _ :: _, .cons _ _, h, 0, _, hu, _, hx => by
    simp only [argsHold, Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.getElem?_cons_zero, Option.some.injEq] at hu
    subst hu
    simp [argsHold, hx, h.2]
  | _ :: xs, .cons _ ts, h, _ + 1, _, hu, _, hx => by
    simp only [argsHold, Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.getElem?_cons_succ] at hu
    simp [argsHold, h.1, argsHold_set xs ts h.2 hu hx]
  | [], .nil, _, _, _, hu, _, _ | _ :: _, .nil, _, _, _, hu, _, _ => by simp at hu
  | [], .cons _ _, h, _, _, _, _, _ => by simp [argsHold] at h

/-- **A value with a value of a place's type there.** Of a well-formed type
and a place in it, some value of the type, each list in it with an
element, has a value of the place's type at the place. -/
theorem held_via : (q : List Pick) → (t b : Ty) → t.wf = true → t.via q = some b →
    ∃ v, holds v t = true ∧ v.Full ∧ v.Via q (Faith b)
  | [], t, b, hw, h => by
    simp only [Ty.via_nil, Option.some.injEq] at h
    subst h
    obtain ⟨h1, h2⟩ := holds_full t hw
    exact ⟨t.full, h1, h2, holds_conforms _ _ h1, fun h => by subst h; rfl⟩
  | .elem :: q, t, b, hw, h => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i e
    obtain ⟨x, hx, hf, hv⟩ := held_via q e b (by simpa [Ty.wf] using hw) h
    exact ⟨.list [x], by simp [holds, hx], .list (by simp) (by simp [hf]), [x], rfl, x, by simp, hv⟩
  | .field k :: q, t, b, hw, h => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i fs
    split at h
    · rename_i u hu
      have hfw : fs.wf = true := by simpa [Ty.wf] using hw
      have hm := Fields.mem_of_lookup fs hu
      obtain ⟨x, hx, hf, hv⟩ := held_via q u b (Fields.wf_of_mem fs hfw hm) h
      have hnd := Fields.nodup_of_wf fs hfw
      have hh := fields_full k (some x) fs hfw fun v hv' => by
        cases hv'
        refine ⟨fun t ht => ?_, hf⟩
        have : t = u := by
          have h1 := lookup_of_mem _ hnd _ ht
          rw [← Fields.lookup_eq, hu] at h1
          simpa using h1.symm
        subst this; exact hx
      have hk : fs.hasKey k = true := by
        rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨_, hm, by simp⟩
      refine ⟨.record (fs.fullWith k (some x)), ?_, .record hh.2, _, x, rfl,
        Fields.fullWith_lookup k x fs hk, hv⟩
      simp [holds, Fields.fullWith_length, hh.1]
    · simp at h
  | .member m :: q, t, b, hw, h => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i ts
    split at h
    · rename_i hm
      have htw : ts.wf = true := by cases ts <;> simp_all [Ty.wf]
      obtain ⟨x, hx, hf, hv⟩ := held_via q m b (Tys.wf_of_mem ts htw hm) h
      refine ⟨x, ?_, hf, hv⟩
      rw [holds, anyHolds_eq, List.any_eq_true]
      exact ⟨m, hm, hx⟩
    · simp at h
  | .nth i :: q, t, b, hw, h => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i ts
    split at h
    · rename_i u hu
      have htw := Ty.wf_tuple hw
      obtain ⟨x, hx, hf, hv⟩ := held_via q u b (Tys.wf_of_mem ts htw (List.mem_of_getElem? hu)) h
      have hfl := args_full ts htw
      have hi : i < ts.full.length := by rw [Tys.full_length]; exact (List.getElem?_eq_some_iff.1 hu).1
      refine ⟨.list (ts.full.set i x), by simp [holds, argsHold_set _ ts hfl.1 hu hx], .list ?_ ?_,
        ts.full.set i x, x, rfl, by simp [hi], hv⟩
      · intro he
        have : (ts.full.set i x).length = ts.full.length := List.length_set
        rw [he] at this
        simp at this
        omega
      · intro y hy
        rcases List.mem_or_eq_of_mem_set hy with hy | rfl
        · exact hfl.2 y hy
        · exact hf
    · simp at h
  | .long :: q, t, b, hw, h => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i e
    have hew : e.wf = true := by simpa [Ty.wf] using hw
    have h3 : (Ty.tuple (.cons e (.cons e (.cons e .nil)))).wf = true := by simp [Ty.wf, Tys.wf, hew]
    obtain ⟨v, hv, hf, hvia⟩ := held_via q _ b h3 h
    refine ⟨v, ?_, hf, hvia⟩
    cases v <;> simp only [holds, Bool.false_eq_true] at hv
    rename_i xs
    rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨z, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [argsHold] at hv
    simp [holds, hv]

theorem lookup_map_snd {β γ} (f : β → γ) (n : String) : (l : List (String × β)) →
    (l.map fun p => (p.1, f p.2)).lookup n = (l.lookup n).map f
  | [] => rfl
  | (k, x) :: l => by
    by_cases h : n = k
    · subst h; simp
    · have h' : (n == k) = false := beq_false_of_ne h
      simp [List.lookup_cons, h', lookup_map_snd f n l]

/-- Values of the names' types, each list in them with an element, and `n`'s
being `v`. -/
theorem env_with (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (n : String) (t : Ty) (ht : tys.lookup n = some t) (v : Value) (hv : holds v t = true) (hf : v.Full) :
    ∃ vals, Holds tys vals ∧ (∀ m x, vals.lookup m = some x → x.Full) ∧ vals.lookup n = some v := by
  refine ⟨(n, v) :: tys.map fun p => (p.1, p.2.full), fun m => ?_, fun m x hx => ?_, by simp⟩
  · by_cases hm : m = n
    · subst hm; simp [ht, hv]
    · have hm' : (m == n) = false := beq_false_of_ne hm
      simp only [List.lookup_cons, hm', lookup_map_snd]
      cases h : tys.lookup m with
      | none => simp
      | some u => simp [(holds_full u (htys m u h)).1]
  · by_cases hm : m = n
    · subst hm; simp at hx; subst hx; exact hf
    · have hm' : (m == n) = false := beq_false_of_ne hm
      simp only [List.lookup_cons, hm', lookup_map_snd] at hx
      cases h : tys.lookup m with
      | none => simp [h] at hx
      | some u =>
        simp only [h, Option.map_some, Option.some.injEq] at hx
        subst hx; exact (holds_full u (htys m u h)).2

/-- Values of the names' types, each list in them with an element. -/
theorem env_some (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    ∃ vals, Holds tys vals ∧ ∀ m x, vals.lookup m = some x → x.Full := by
  refine ⟨tys.map fun p => (p.1, p.2.full), fun m => ?_, fun m x hx => ?_⟩
  · simp only [lookup_map_snd]
    cases h : tys.lookup m with
    | none => simp
    | some u => simp [(holds_full u (htys m u h)).1]
  · simp only [lookup_map_snd] at hx
    cases h : tys.lookup m with
    | none => simp [h] at hx
    | some u =>
      simp only [h, Option.map_some, Option.some.injEq] at hx
      subst hx; exact (holds_full u (htys m u h)).2

/-! ## A value of a type without unions -/

mutual

/-- Whether a type has no union at any place in it: every value of it has a
value of each place's type there. -/
def Ty.unionless : Ty → Bool
  | .either _ => false
  | .list t => t.unionless
  | .tuple ts => ts.unionless
  | .record fs => fs.unionless
  | _ => true

def Tys.unionless : Tys → Bool
  | .nil => true
  | .cons t ts => t.unionless && ts.unionless

def Fields.unionless : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.unionless && fs.unionless

end

theorem Fields.unionless_of_lookup {k : String} {u : Ty} : (fs : Fields) → fs.unionless = true →
    fs.lookup k = some u → u.unionless = true
  | .nil, _, h => by simp [Fields.lookup] at h
  | .cons j t fs, hu, h => by
    simp only [Fields.unionless, Bool.and_eq_true] at hu
    simp only [Fields.lookup] at h
    split at h
    · cases h; exact hu.1
    · exact Fields.unionless_of_lookup fs hu.2 h

theorem Tys.unionless_of_mem {t : Ty} : (ts : Tys) → ts.unionless = true → t ∈ ts.toList → t.unionless = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hs, hm => by
    simp only [Tys.unionless, Bool.and_eq_true] at hs
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hs.1
    · exact Tys.unionless_of_mem us hs.2 hm

mutual

/-- Whether a type has no list of any length at any place in it. -/
def Ty.listless : Ty → Bool
  | .list _ => false
  | .tuple ts => ts.listless
  | .record fs => fs.listless
  | .either ts => ts.listless
  | _ => true

def Tys.listless : Tys → Bool
  | .nil => true
  | .cons t ts => t.listless && ts.listless

def Fields.listless : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.listless && fs.listless

end

theorem Tys.listless_of_mem {t : Ty} : (ts : Tys) → ts.listless = true → t ∈ ts.toList → t.listless = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hs, hm => by
    simp only [Tys.listless, Bool.and_eq_true] at hs
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hs.1
    · exact Tys.listless_of_mem us hs.2 hm

theorem Fields.listless_of_lookup {k : String} {u : Ty} : (fs : Fields) → fs.listless = true →
    fs.lookup k = some u → u.listless = true
  | .nil, _, h => by simp [Fields.lookup] at h
  | .cons j t fs, hu, h => by
    simp only [Fields.listless, Bool.and_eq_true] at hu
    simp only [Fields.lookup] at h
    split at h
    · cases h; exact hu.1
    · exact Fields.listless_of_lookup fs hu.2 h

/-- A place in a type with no list of any length is a firm one. -/
theorem via_firm : (q : List Pick) → {t b : Ty} → t.listless = true → t.via q = some b → q.all Pick.firm = true
  | [], _, _, _, _ => rfl
  | s :: q, t, b, hl, h => by
    cases s with
    | elem | long => cases t <;> simp_all [Ty.via, Ty.listless]
    | nth i =>
      cases t <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i ts
      split at h
      · rename_i u hu
        simp only [List.all_cons, Pick.firm, Bool.true_and]
        exact via_firm q (Tys.listless_of_mem ts (by simpa [Ty.listless] using hl) (List.mem_of_getElem? hu)) h
      · simp at h
    | field k =>
      cases t <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i fs
      split at h
      · rename_i u hu
        simp only [List.all_cons, Pick.firm, Bool.true_and]
        exact via_firm q (Fields.listless_of_lookup fs (by simpa [Ty.listless] using hl) hu) h
      · simp at h
    | member m =>
      cases t <;> simp only [Ty.via, reduceCtorEq] at h
      rename_i ts
      split at h
      · rename_i hm
        simp only [List.all_cons, Pick.firm, Bool.true_and]
        exact via_firm q (Tys.listless_of_mem ts (by simpa [Ty.listless] using hl) hm) h
      · simp at h

theorem bound_listless (n : String) : (boundTy n).listless = true := by
  unfold boundTy
  split
  · rfl
  · split
    · decide +kernel
    · split <;> rfl

theorem holds_faith {v : Value} {t : Ty} (hv : holds v t = true) : Faith t v :=
  ⟨holds_conforms _ _ hv, fun hb => by subst hb; exact holds_bare hv⟩

/-- **A held value has every place of a type without unions.** -/
theorem holds_via : (q : List Pick) → {v : Value} → {t b : Ty} → t.unionless = true → holds v t = true →
    v.Full → t.via q = some b → q.all Pick.firm = true → v.Via q (Faith b)
  | [], v, t, b, _, hv, hf, h, _ => by
    simp only [Ty.via_nil, Option.some.injEq] at h
    subst h
    exact holds_faith hv
  | .elem :: q, v, t, b, hu, hv, hf, h, hq => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i e
    cases v <;> simp only [holds, Bool.false_eq_true] at hv
    rename_i xs
    simp only [List.all_eq_true] at hv
    cases hf with
    | list hne hall =>
      obtain ⟨x, hx⟩ := List.exists_mem_of_ne_nil xs hne
      exact ⟨xs, rfl, x, hx, holds_via q (by simpa [Ty.unionless] using hu) (hv x hx) (hall x hx) h
        (by simp [Pick.firm] at hq ⊢; exact hq)⟩
    | other h => simp [Value.isCompound] at h
  | .field k :: q, v, t, b, hu, hv, hf, h, hq => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i fs
    cases hl : fs.lookup k with
    | none => simp [hl] at h
    | some u =>
      simp only [hl] at h
      cases v <;> simp only [holds, Bool.false_eq_true] at hv
      rename_i ys
      simp only [Bool.and_eq_true, allHold_eq, List.all_eq_true] at hv
      have := hv.2 _ (Fields.mem_of_lookup fs hl)
      cases hy : ys.lookup k with
      | none => simp [hy] at this
      | some y =>
        simp only [hy, Option.any_some] at this
        have hyf : y.Full := by
          cases hf with
          | record hall => exact hall _ (mem_of_lookup hy)
          | other h => simp [Value.isCompound] at h
        exact ⟨ys, y, rfl, hy,
          holds_via q (Fields.unionless_of_lookup fs (by simpa [Ty.unionless] using hu) hl) this hyf h
            (by simp [Pick.firm] at hq ⊢; exact hq)⟩
  | .member _ :: q, v, t, b, hu, _, _, h, _ => by
    cases t <;> simp_all [Ty.via, Ty.unionless]
  | .nth i :: q, v, t, b, hu, hv, hf, h, hq => by
    cases t <;> simp only [Ty.via, reduceCtorEq] at h
    rename_i ts
    split at h
    · rename_i u hu'
      cases v <;> simp only [holds, Bool.false_eq_true] at hv
      rename_i xs
      obtain ⟨x, hx, hxh⟩ := argsHold_get? xs ts hv hu'
      have hxf : x.Full := by
        cases hf with
        | list _ hall => exact hall x (List.mem_of_getElem? hx)
        | other h => simp [Value.isCompound] at h
      exact ⟨xs, x, rfl, hx, holds_via q
        (Tys.unionless_of_mem ts (by simpa [Ty.unionless] using hu) (List.mem_of_getElem? hu')) hxh hxf h
        (by simp [Pick.firm] at hq ⊢; exact hq)⟩
    · simp at h
  | .long :: _, _, _, _, _, _, _, _, hq => by simp [Pick.firm] at hq

theorem bound_unionless (n : String) : (boundTy n).unionless = true := by
  unfold boundTy
  split
  · rfl
  · split
    · decide +kernel
    · split <;> rfl

/-! ## A place reached -/

/-- Whether a value, with some of its whole numbers made whole again, has
a value of `b`'s type at the place `q`: what a run makes of a place, the
evaluator having held what an `if`, an index, a field or a call made as
their types, which makes whole numbers bare (`widens_heldAs`). The reader
refuses what it is so made of as it refuses it (`accepts_widens`). -/
def Made (v : Value) (q : List Pick) (b : Ty) : Prop := ∃ v' : Value, v'.Widens v ∧ v'.Via q (Faith b)

theorem Made.of {v : Value} {q : List Pick} {b : Ty} (h : v.Via q (Faith b)) : Made v q b :=
  ⟨v, Value.Widens.refl v, h⟩

theorem Made.held {v : Value} {q : List Pick} {b : Ty} (h : Made v q b) (t : Ty) : Made (heldAs v t) q b := by
  obtain ⟨v', hw, hv⟩ := h
  exact ⟨v', Value.Widens.trans _ _ _ hw (widens_heldAs v t), hv⟩

theorem Value.Widens.of_all {xs ys : List Value} (h : Value.WidensAll xs ys) : (Value.list xs).Widens (.list ys) := by
  simpa [Value.Widens] using h

theorem Value.Widens.of_fields {fs gs : List (String × Value)} (h : Value.WidensFields fs gs) :
    (Value.record fs).Widens (.record gs) := by
  simpa [Value.Widens] using h

/-- What `expr_reaches` says of an expression and a place: some values of
the names' types, each list in them with an element, make a run with a
value of the place's type at the place, once its whole numbers are as they
were made. -/
def Reached (tys : List (String × Ty)) (e : Expr) (q : List Pick) (b : Ty) : Prop :=
  ∃ vals, Holds tys vals ∧ (∀ n v, vals.lookup n = some v → v.Full) ∧
    ∃ v, .ok v ∈ evalAll tys vals e ∧ Made v q b

/-- Whether a type has no place in it but itself. -/
def Ty.stepless : Ty → Bool
  | .list _ | .tuple _ | .record _ | .either _ => false
  | _ => true

theorem via_stepless {t : Ty} (h : t.stepless = true) (s : Pick) (q : List Pick) : t.via (s :: q) = none := by
  cases t <;> cases s <;> simp_all [Ty.stepless, Ty.via]

theorem unaryTy_stepless {op : String} {t u : Ty} {r : Bool} (h : unaryTy op t = (u, r)) : u.stepless = true := by
  unfold unaryTy at h
  split at h <;> (try split at h) <;> (try split at h) <;> simp only [Prod.mk.injEq] at h <;>
    obtain ⟨rfl, -⟩ := h <;> rfl

theorem ab_cases {x : Ty} (h : x.ab = true) : x = .int ∨ x = .bool ∨ ∃ p, x = .num (.known p) := by
  cases x with
  | num u => cases u <;> simp_all [Ty.ab, Ty.arith]
  | _ => simp_all [Ty.ab, Ty.arith]

/-- An operator of numbers and true or false makes a number, a whole number
or true or false. -/
theorem binTy_stepless (op : String) (hop : op ∈ arithOps) (x y : Ty) (hx : x.ab = true) (hy : y.ab = true) :
    (binTy op x y).1.stepless = true := by
  simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
  rcases ab_cases hx with rfl | rfl | ⟨p, rfl⟩ <;> (try cases p) <;>
    rcases ab_cases hy with rfl | rfl | ⟨q, rfl⟩ <;> (try cases q) <;>
    rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    decide +kernel

/-- Of a function, only `fill` makes a list, of its first argument. -/
theorem funTy_via {f : String} {tys : List Ty} {s : Pick} {p : List Pick} {u : Ty}
    (h : (funTy f tys).1.via (s :: p) = some u) :
    f = "fill" ∧ ∃ x, tys.head? = some x ∧
      ((s = .elem ∧ x.via p = some u) ∨ (s = .long ∧ (Ty.tuple (.cons x (.cons x (.cons x .nil)))).via p = some u)) := by
  simp only [funTy] at h
  repeat' split at h
  all_goals simp_all [Ty.via]
  cases hx : tys.head? with
  | none => cases s <;> simp [hx, Ty.via] at h
  | some x => cases s <;> simp_all [Ty.via]

theorem reached_nil (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (e : Expr) (hp : e.plain tys = true) (hr : (synth tys e).2 = false) : Reached tys e [] (synth tys e).1 := by
  obtain ⟨vals, henv, hfull⟩ := env_some tys htys
  obtain ⟨v, hv, hf, -⟩ := expr_faithful tys vals henv htys hfull e hp hr
  exact ⟨vals, henv, hfull, v, hv, .of hf⟩

/-- **A place reached.** Where the check pass says nothing of a plain
expression, for every place in its type, some values of the names' types
make a run with a value of the place's type at the place. -/
theorem expr_reaches (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false → (q : List Pick) → (b : Ty) →
    (synth tys e).1.via q = some b → Reached tys e q b
  | e, hp, hr, [], b, h => by
    simp only [Ty.via_nil, Option.some.injEq] at h
    subst h
    exact reached_nil tys htys e hp hr
  | .int, _, _, s :: q, b, h | .num _, _, _, s :: q, b, h | .str _, _, _, s :: q, b, h
  | .bool, _, _, s :: q, b, h | .hex, _, _, s :: q, b, h | .range _ _, _, _, s :: q, b, h
  | .tag _ _, _, _, s :: q, b, h => by
    simp only [synth] at h
    cases s <;> simp [Ty.via] at h
  | .var n, _, _, s :: q, b, h => by
    simp only [synth] at h
    cases ht : tys.lookup n with
    | none =>
      simp only [ht, Option.getD_none] at h
      obtain ⟨vals, henv, hfull⟩ := env_some tys htys
      have hv : vals.lookup n = none := by
        have := henv n
        rw [ht] at this
        cases hv : vals.lookup n <;> simp_all
      exact ⟨vals, henv, hfull, boundVal n, by simp [evalAll, hv],
        .of (holds_via _ (bound_unionless n) (bound_holds n) (bound_full n) h (via_firm _ (bound_listless n) h))⟩
    | some t =>
      simp only [ht, Option.getD_some] at h
      obtain ⟨v, hv, hf, hvia⟩ := held_via _ t b (htys n t ht) h
      obtain ⟨vals, henv, hfull, hn⟩ := env_with tys htys n t ht v hv hf
      exact ⟨vals, henv, hfull, v, by simp [evalAll, hn], .of hvia⟩
  | .list es, hp, hr, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    have hne : (List.map (fun x => synth tys x.val) es.attach).isEmpty = false := by simpa using hp.1
    simp only [hne, Bool.false_eq_true, ite_false, List.map_map] at h
    cases s with
    | elem | field _ | member _ | long => simp [Ty.via] at h
    | nth i =>
      simp only [Ty.via, Tys.toList_ofList, List.getElem?_map] at h
      cases hai : es.attach[i]? with
      | none => simp [hai] at h
      | some y =>
        obtain ⟨e, he⟩ := y
        simp only [hai, Option.map_some, Function.comp_apply] at h
        obtain ⟨vals, henv, hfull, x, hx, hxv⟩ :=
          expr_reaches tys htys e (hp.2 e he) (by simpa using hr e he) q b h
        obtain ⟨as, has, hb⟩ := outcomesOfList_some
          (R := fun (y : {e // e ∈ es}) (a : Value) => y.1 = e → Made a q b)
          (fun x => evalAll tys vals x.1) es.attach
          (fun ⟨y, hy⟩ _ => by
            by_cases hye : y = e
            · subst hye; exact ⟨x, hx, fun _ => hxv⟩
            · obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull y (hp.2 y hy) (by simpa using hr y hy)
              exact ⟨v, hv, fun h => absurd h hye⟩)
        obtain ⟨a, ha, hab⟩ := hb.get? hai
        obtain ⟨a', hw, hvia⟩ := hab rfl
        obtain ⟨hset, hget⟩ := Value.WidensAll.set as ha hw
        exact ⟨vals, henv, hfull, .list as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩,
          .list (as.set i a'), .of_all hset, as.set i a', a', rfl, hget, hvia⟩
  | .record fs, hp, hr, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    cases s with
    | elem | member _ | nth _ | long => simp [Ty.via] at h
    | field k =>
      simp only [Ty.via] at h
      split at h
      · rename_i u hu
        rw [Fields.lookup_eq, Fields.toList_ofList] at hu
        have hm := mem_of_lookup' hu
        simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists,
          Function.comp_apply, Prod.mk.injEq] at hm
        obtain ⟨pr, hpr, rfl, rfl⟩ := hm
        obtain ⟨vals, henv, hfull, x, hx, hxb⟩ :=
          expr_reaches tys htys pr.2 (hp.2 pr hpr) (by simpa using hr pr hpr) q b h
        obtain ⟨kvs, has, hb⟩ := outcomesOfList_some
          (R := fun (y : {p // p ∈ fs}) (kv : String × Value) => kv.1 = y.1.1 ∧ (y.1 = pr → Made kv.2 q b))
          (fun x => (evalAll tys vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
          (fun ⟨y, hy⟩ _ => by
            by_cases hyq : y = pr
            · subst hyq; exact ⟨(y.1, x), List.mem_map.2 ⟨_, hx, rfl⟩, rfl, fun _ => hxb⟩
            · obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull y.2 (hp.2 y hy) (by simpa using hr y hy)
              exact ⟨(y.1, v), List.mem_map.2 ⟨_, hv, rfl⟩, rfl, fun h => absurd h hyq⟩)
        obtain ⟨kv, hkv, hk, hkb⟩ := hb.left (x := ⟨pr, hpr⟩) (List.mem_attach _ _)
        have hkeys : kvs.map Prod.fst = fs.map Prod.fst := by
          rw [hb.map_eq (g := fun (y : {p // p ∈ fs}) => y.1.1) fun _ _ r => r.1]
          exact List.attach_map_val (l := fs) (f := Prod.fst)
        have hl := lookup_of_mem kvs (hkeys ▸ hp.1) kv hkv
        rw [hk] at hl
        obtain ⟨x', hw, hvia⟩ := hkb rfl
        obtain ⟨hrep, hlk⟩ := Value.WidensFields.replace hw kvs (hkeys ▸ hp.1) hl
        exact ⟨vals, henv, hfull, .record kvs, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩,
          _, .of_fields hrep, _, x', rfl, hlk, hvia⟩
      · simp at h
  | .field e k, hp, hr, s :: q, b, h => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hft : fieldTy te k with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hft, Bool.or_eq_false_iff] at hr h
    obtain ⟨rfl, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    cases te with
    | record fs =>
      simp only [fieldTy] at hft
      split at hft
      · rename_i u' hu
        simp only [Prod.mk.injEq] at hft
        obtain ⟨rfl, -⟩ := hft
        have h' : (synth tys e).1.via (.field k :: s :: q) = some b := by simp [hse, Ty.via, hu, h]
        obtain ⟨vals, henv, hfull, v, hv, v', hw, fs', x', rfl, hx', hxb⟩ :=
          expr_reaches tys htys e hp.1 (by simp [hse]) _ _ h'
        obtain ⟨fs, rfl, hfs⟩ := Value.Widens.record_inv hw
        obtain ⟨x, hx, hxw⟩ := hfs.lookup fs' fs hx'
        exact ⟨vals, henv, hfull, _, by
          simp only [evalAll]
          exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hv, by simp [fieldVal, hx]⟩),
          Made.held ⟨x', hxw, hxb⟩ _⟩
      · simp at hft
    | range =>
      simp only [fieldTy] at hft
      split at hft
      · simp only [Prod.mk.injEq] at hft
        obtain ⟨rfl, -⟩ := hft
        cases s <;> simp [Ty.via] at h
      · simp at hft
    | material =>
      simp only [fieldTy] at hft
      split at hft <;> simp only [Prod.mk.injEq] at hft <;> obtain ⟨rfl, _⟩ := hft
      · cases s <;> simp [Ty.via] at h
      · simp at *
    | finish =>
      -- Of a finish's fields only `albedo` has a place but itself: a colour
      -- or a gradient, each of which its field makes in some run.
      obtain ⟨vals, henv, hfull⟩ := env_some tys htys
      obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e hp.1 (by simp [hse])
      have hcv := good_ok (expr_sound tys vals henv htys e hp.1 (by simp [hse]) _ hv)
      rw [hse] at hcv
      cases v <;> simp only [conforms, Bool.false_eq_true] at hcv
      have hrun : ∀ x, .ok x ∈ fieldVal .finish k →
          .ok (heldAs x (synth tys (.field e k)).1) ∈ evalAll tys vals (.field e k) := fun x hx => by
        simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hv, by simpa using hx⟩)
      simp only [fieldTy] at hft
      split at hft
      · rename_i hk
        simp only [Prod.mk.injEq] at hft
        obtain ⟨rfl, -⟩ := hft
        have hk' : k = "albedo" := by simpa using hk
        subst hk'
        cases s with
        | elem | field _ | nth _ | long => simp [Ty.via, Ty.albedo] at h
        | member m =>
          simp only [Ty.via, Ty.albedo] at h
          split at h
          · rename_i hm
            simp only [Tys.toList_cons, Tys.toList_nil, List.mem_cons, List.not_mem_nil, or_false] at hm
            rcases hm with rfl | rfl
            · cases q with
              | cons s q => cases s <;> simp [Ty.via] at h
              | nil =>
                simp only [Ty.via_nil, Option.some.injEq] at h
                subst h
                exact ⟨vals, henv, hfull, _, hrun _ (by simp [fieldVal]),
                  Made.held (.of (v := .colour) (by simp [Value.Via, Faith, conforms])) _⟩
            · cases q with
              | cons s q => cases s <;> simp [Ty.via, Ty.gradient] at h
              | nil =>
                simp only [Ty.via_nil, Option.some.injEq] at h
                subst h
                exact ⟨vals, henv, hfull, _, hrun (.call "linear" [.num .deg, .colour, .colour]) (by simp [fieldVal]),
                  Made.held (.of (v := .call "linear" [.num .deg, .colour, .colour])
                    (by simp [Value.Via, Faith, conforms, Ty.gradient, argsConform, Unit.sameQuantity])) _⟩
          · simp at h
      · repeat' split at hft
        all_goals simp only [Prod.mk.injEq] at hft
        all_goals obtain ⟨rfl, _⟩ := hft
        all_goals cases s <;> simp [Ty.via] at h
    | either _ | unknown => simp [Ty.settled] at hc
    | num w => cases w <;> simp_all [fieldTy, Ty.settled]
    | _ => simp_all [fieldTy]
  | .index e i, hp, hr, s :: q, b, h => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rcases hit : indexTy te ti with ⟨u, r⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, hit, Bool.or_eq_false_iff] at hr h
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    have hc := hp.2.resolve_left (by simp)
    have hsnd := indexTy_snd te ti
    rw [hit] at hsnd
    simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hsnd
    -- A run of the index, a whole number, and of what it indexes, an
    -- element at the place.
    have hrun : ∀ vals, Holds tys vals → (∀ n v, vals.lookup n = some v → v.Full) → ∀ v, .ok v ∈ evalAll tys vals e →
        ∀ x, .ok x ∈ indexVal v → .ok (heldAs x (synth tys (.index e i)).1) ∈ evalAll tys vals (.index e i) :=
        fun vals henv hfull v hv x hx => by
      obtain ⟨vi, hvi, _⟩ := expr_some tys vals henv htys hfull i hp.1.2 (by simp [hsi])
      have hci := good_ok (expr_sound tys vals henv htys i hp.1.2 (by simp [hsi]) _ hvi)
      rw [hsi] at hci
      have hint := index_int hc.2 (by simpa using hsnd.1) hci
      subst hint
      simp only [evalAll]
      refine ok_heldAll _ ?_
      simp only [List.mem_flatMap]
      exact ⟨_, hvi, by
        simp only [Outcome.bind_ok, List.mem_cons, List.mem_flatMap]
        exact .inr ⟨_, hv, hx⟩⟩
    cases te with
    | list u' =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      have h' : (synth tys e).1.via (.elem :: s :: q) = some b := by simp [hse, Ty.via, h]
      obtain ⟨vals, henv, hfull, v, hv, v', hw, xs', rfl, x', hx', hxb⟩ :=
        expr_reaches tys htys e hp.1.1 (by simp [hse]) _ _ h'
      obtain ⟨xs, rfl, hxs⟩ := Value.Widens.list_inv hw
      obtain ⟨x, hx, hxw⟩ := hxs.mem hx'
      exact ⟨vals, henv, hfull, _, hrun vals henv hfull _ hv x (by simp [indexVal, hx]), Made.held ⟨x', hxw, hxb⟩ _⟩
    | tuple ts =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      have hne : ts.toList ≠ [] := by
        intro he
        simp [he, Ty.joinAll, Ty.via] at h
      obtain ⟨t, ht, q', b', hq', hcar⟩ := joinAll_via hne h
      obtain ⟨j, hj⟩ := List.mem_iff_getElem?.1 ht
      have h' : (synth tys e).1.via (.nth j :: q') = some b' := by simp [hse, Ty.via, hj, hq']
      obtain ⟨vals, henv, hfull, v, hv, v', hw, xs', x', rfl, hx', hxb⟩ :=
        expr_reaches tys htys e hp.1.1 (by simp [hse]) _ _ h'
      obtain ⟨xs, rfl, hxs⟩ := Value.Widens.list_inv hw
      obtain ⟨x, hx, hxw⟩ := hxs.get? xs' xs hx'
      exact ⟨vals, henv, hfull, _, hrun vals henv hfull _ hv x (by simp [indexVal, List.mem_of_getElem? hx]),
        Made.held ⟨x', hxw, hcar.2 x' hxb⟩ _⟩
    | ident _ | word =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      cases s <;> simp [Ty.via] at h
    | either _ | unknown => simp [Ty.settled] at hc
    | num w => cases w <;> simp_all [indexTy, Ty.elem]
    | _ => simp_all [indexTy, Ty.elem]
  | .call f args, hp, hr, s :: q, b, h => by
    rw [plain_call] at hp
    rw [synth_call] at hr h
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.all_eq_true, List.any_eq_true, Bool.or_eq_false_iff,
      List.any_eq_false] at hp hr
    have hok := hp.2.resolve_left (by simpa using hr.1)
    obtain ⟨rfl, x, hx, hxp⟩ := funTy_via h
    have ha : args.length = 2 := by
      have := (funTy_said hr.2).2
      simpa [arityWrong] using this
    match hargs : args, hp, hr, hok, hx, ha with
    | [e0, e1], hp, hr, hok, hx, _ =>
      simp only [List.map_cons, List.map_nil, List.head?_cons, Option.some.injEq] at hx
      subst hx
      have hr0 : (synth tys e0).2 = false := by simpa using hr.1 e0 (by simp)
      have hr1 : (synth tys e1).2 = false := by simpa using hr.1 e1 (by simp)
      -- A run of `fill` of a run of its first argument, of one or of three.
      have hrun : ∀ vals, Holds tys vals → (∀ n v, vals.lookup n = some v → v.Full) → ∀ x0,
          .ok x0 ∈ evalAll tys vals e0 →
            .ok (heldAs (.list [x0]) (synth tys (.call "fill" [e0, e1])).1) ∈ evalAll tys vals (.call "fill" [e0, e1]) ∧
            .ok (heldAs (.list [x0, x0, x0]) (synth tys (.call "fill" [e0, e1])).1) ∈
              evalAll tys vals (.call "fill" [e0, e1]) := by
        intro vals henv hfull x0 hx0
        obtain ⟨x1, hx1, _⟩ := expr_some tys vals henv htys hfull e1 (hp.1 e1 (by simp)) hr1
        have hc1 := good_ok (expr_sound tys vals henv htys e1 (hp.1 e1 (by simp)) hr1 _ hx1)
        have hw := (funTy_said hr.2).1
        simp only [List.map_cons, List.map_nil, argsWrong, numericArg, wholeArg] at hw
        simp only [callOk, List.map_cons, List.map_nil] at hok
        have hs1 : (synth tys e1).1.settled = true := by simp_all
        have h1 := (count_int hs1 (by simp_all) (by simp_all) hc1).2
        subst h1
        have hargs : .ok [x0, .int] ∈ outcomesOfList ([e0, e1].map (evalAll tys vals)) := by
          simp only [List.map_cons, List.map_nil, outcomesOfList, List.mem_flatMap]
          refine ⟨_, hx0, ?_⟩
          rw [Outcome.bind_ok]
          exact List.mem_map.2 ⟨.ok [.int], List.mem_flatMap.2 ⟨.ok .int, hx1, by simp⟩, rfl⟩
        rw [evalAll_call, ite_eq_right (by simp [refusedUnseen])]
        exact ⟨ok_heldAll _ (List.mem_flatMap.2 ⟨_, hargs, by simp [funVal]⟩),
          ok_heldAll _ (List.mem_flatMap.2 ⟨_, hargs, by simp [funVal]⟩)⟩
      rcases hxp with ⟨rfl, hxp⟩ | ⟨rfl, hxp⟩
      · obtain ⟨vals, henv, hfull, x0, hx0, x0', hw, hxb⟩ := expr_reaches tys htys e0 (hp.1 e0 (by simp)) hr0 q b hxp
        have hm : Made (.list [x0]) (.elem :: q) b :=
          ⟨.list [x0'], .of_all (by simp [Value.WidensAll, hw]), [x0'], rfl, x0', by simp, hxb⟩
        exact ⟨vals, henv, hfull, _, (hrun vals henv hfull x0 hx0).1, hm.held _⟩
      · cases q with
        | nil =>
          simp only [Ty.via_nil, Option.some.injEq] at hxp
          subst hxp
          obtain ⟨vals, henv, hfull⟩ := env_some tys htys
          obtain ⟨x0, hx0, _⟩ := expr_some tys vals henv htys hfull e0 (hp.1 e0 (by simp)) hr0
          have hc0 := good_ok (expr_sound tys vals henv htys e0 (hp.1 e0 (by simp)) hr0 _ hx0)
          refine ⟨vals, henv, hfull, _, (hrun vals henv hfull x0 hx0).2, Made.held (.of ?_) _⟩
          simp only [Value.Via, Faith]
          exact ⟨by simp [conforms, argsConform, hc0], fun h => by cases h⟩
        | cons s' q =>
          cases s' with
          | nth j =>
            simp only [Ty.via, Tys.toList_cons, Tys.toList_nil] at hxp
            split at hxp
            · rename_i u hu
              obtain ⟨rfl, hj⟩ := three_get? hu
              obtain ⟨vals, henv, hfull, x0, hx0, x0', hw, hxb⟩ :=
                expr_reaches tys htys e0 (hp.1 e0 (by simp)) hr0 q b hxp
              have hm : Made (.list [x0, x0, x0]) (.long :: .nth j :: q) b :=
                ⟨.list [x0', x0', x0'], .of_all (by simp [Value.WidensAll, hw]), [x0', x0', x0'], x0', rfl,
                  three_get_value hj, hxb⟩
              exact ⟨vals, henv, hfull, _, (hrun vals henv hfull x0 hx0).2, hm.held _⟩
            · simp at hxp
          | _ => simp [Ty.via] at hxp
    | [], _, _, _, _, ha | [_], _, _, _, _, ha | _ :: _ :: _ :: _, _, _, _, _, ha => simp at ha
  | .unary op e, _, _, s :: q, b, h => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [synth, hse, hut] at h
    rw [via_stepless (unaryTy_stepless hut)] at h
    cases h
  | .binary op a c, hp, hr, s :: q, b, h => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys c with ⟨tb, rb⟩
    rcases hbt : binTy op ta tb with ⟨t, rt⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, hbt, Bool.or_eq_false_iff] at hr h
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    obtain ⟨⟨hop, hta⟩, htb⟩ := hc.resolve_left (by simp)
    by_cases hl : (op == "and" || op == "or") = true
    · have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, -⟩ := hb'
      cases s <;> simp [Ty.via] at h
    · have hs := binTy_stepless op (op_of_plain hop hl) ta tb hta htb
      rw [hbt] at hs
      rw [via_stepless hs] at h
      cases h
  | .cond c a d, hp, hr, s :: q, b, h => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys d with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr h
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, hbool⟩ := hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    have htc := hc.resolve_left (by simp)
    obtain ⟨side, q', b', hs, hq, hcar⟩ := join_via _ ta tb b h
    rcases hs with rfl | rfl
    · obtain ⟨vals, henv, hfull, v, hv, v', hw, hvb⟩ := expr_reaches tys htys a hpa (by simp [hsa]) q' b' (by simp [hsa, hq])
      obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc])
      have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc]) _ hvc)
      rw [hsc] at hcc
      obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
      exact ⟨vals, henv, hfull, _, by
        simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hvc, by simp [hv]⟩),
        Made.held ⟨v', hw, hcar.2 v' hvb⟩ _⟩
    · obtain ⟨vals, henv, hfull, v, hv, v', hw, hvb⟩ := expr_reaches tys htys d hpb (by simp [hsb]) q' b' (by simp [hsb, hq])
      obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc])
      have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc]) _ hvc)
      rw [hsc] at hcc
      obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
      exact ⟨vals, henv, hfull, _, by
        simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hvc, by simp [hv]⟩),
        Made.held ⟨v', hw, hcar.2 v' hvb⟩ _⟩
  | .entry root k, _, hr, s :: q, b, h => by
    simp only [synth] at hr h
    cases ht : tys.lookup (entryName root k) with
    | none => simp [ht] at hr
    | some t =>
      simp only [ht] at h
      obtain ⟨v, hv, hf, hvia⟩ := held_via _ t b (htys _ t ht) h
      obtain ⟨vals, henv, hfull, hn⟩ := env_with tys htys _ t ht v hv hf
      exact ⟨vals, henv, hfull, v, by simp [evalAll, hn], .of hvia⟩
  | .slotAt i, hp, hr, s :: q, b, h => by
    obtain ⟨str, t, hsi, ht, hst⟩ := slotAt_quiet hp hr
    rw [hst] at h
    have hpi := (slotAt_plain hp).1
    obtain ⟨v, hv, hf, hvia⟩ := held_via _ t b (htys _ t ht) h
    obtain ⟨vals, henv, hfull, hn⟩ := env_with tys htys _ t ht v hv hf
    obtain ⟨x, hx, -⟩ := expr_some tys vals henv htys hfull i hpi (by simp [hsi])
    have hc := good_ok (expr_sound tys vals henv htys i hpi (by simp [hsi]) _ hx)
    rw [hsi] at hc
    obtain rfl := lit_value hc
    exact ⟨vals, henv, hfull, _, by
      simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hx, by simp [hn]⟩), Made.held (.of hvia) _⟩
  | .text hs, hp, _, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true'] at hp
    rw [synth_text hp.2] at h
    cases s <;> simp [Ty.via] at h
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | simp_all; omega

/-! ## At a property -/

/-- **T2 at a property, a union among the types.** Where the check pass
says something of a plain expression, or of its type at the property, some
values of the names' types make a run that is refused, or that makes a value
the property's reader refuses. -/
theorem prop_no_false_alarm_some (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (e : Expr) (hp : e.plain tys = true) (w : Want) (hx : (synth tys e).1.exact = true)
    (h : (synth tys e).2 = true ∨ satisfies w (synth tys e).1 = false) :
    ∃ vals, Holds tys vals ∧ (∀ n v, vals.lookup n = some v → v.Full) ∧
      (.refused ∈ evalAll tys vals e ∨ ∃ v, .ok v ∈ evalAll tys vals e ∧ accepts w v = false) := by
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_eq_true, false_or] at h
    obtain ⟨q, b, hq, hb, -⟩ := satisfies_bad w _ hx h
    obtain ⟨vals, henv, hfull, v, hv, v', hw, hvb⟩ := expr_reaches tys htys e hp h2 q b hq
    exact ⟨vals, henv, hfull, .inr ⟨v, hv, accepts_widens hw (hb v' hvb)⟩⟩
  · obtain ⟨vals, henv, hfull⟩ := env_some tys htys
    exact ⟨vals, henv, hfull, .inl (expr_no_false_alarm tys vals henv htys hfull e hp h2)⟩

end Fairlight
