import Fairlight.Proofs.ExprAlarm
import Fairlight.Proofs.NoFalseAlarm
import Fairlight.Proofs.Fits

/-!
# At a property

The two halves put together where a frame reads them: an expression in a
property's position, the check pass's verdict on it, and what the reader
makes of each run.

- `satisfies_sound`: where `satisfies` lets a type through and is sure of
  it, the reader takes every value of the type.
- `satisfies_strict`: where it refuses a type with no union in it, the
  reader refuses every value of the type.
- `prop_sound`, T1 at a property: where the check pass says nothing of a
  plain expression or of it at the property, every run is read, or is
  refused for a magnitude.
- `prop_no_false_alarm`, T2 at a property: where it says something of
  either, some run is refused, or makes a value the reader refuses.

A type with a union in it is `Proofs/Union.lean`'s.
-/

namespace Fairlight

/-! ## Where `satisfies` is sure -/

def Want.isOneOf : Want → Bool
  | .oneOf _ => true
  | _ => false

mutual

/-- Whether `satisfies w` is sure of a type: whether the type says all
the reader asks. It is not of an unknown, a number of unknown unit or some
word, which it lets through where any of their values would do; nor of a
string where its text is matched against a setting's words; nor of a list
where a pair, edges or corners are wanted, whose length no type says; nor
of what was checked where it was written and not here: a call where a
motion, a profile or an albedo is wanted, of whose arguments `satisfies`
asks nothing, and a record where a finish or an edge is, of whose fields it
asks nothing. Nor of a
string or a name where a material is, which names none, as `could_be` says
and `satisfies` does not. An edges record is sure if each edge's type is. -/
def Ty.sure (w : Want) : Ty → Bool
  | .unknown | .num .unknown | .word => false
  | .str => !w.isOneOf && w != .material
  | .lit _ => w != .material
  | .list _ => !w.isListed && w != .outline && w != .carve
  | .record fs => w != .finish && w != .edge && w != .carve && fs.sure
  | .tagged _ _ => w != .motion && w != .profile && w != .albedo && w != .travel && w != .extent
  | .ident _ => w != .material
  | .either ts => ts.sure w
  | _ => true

def Tys.sure (w : Want) : Tys → Bool
  | .nil => true
  | .cons t ts => t.sure w && ts.sure w

/-- Each field's type is sure of a length, as an edge's is held to. -/
def Fields.sure : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.sure .length && fs.sure

end

theorem Tys.sure_of_mem {w : Want} {t : Ty} : (ts : Tys) → ts.sure w = true → t ∈ ts.toList → t.sure w = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hs, hm => by
    simp only [Tys.sure, Bool.and_eq_true] at hs
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hs.1
    · exact Tys.sure_of_mem us hs.2 hm

theorem Fields.sure_of_mem {k : String} {t : Ty} : (fs : Fields) → fs.sure = true → (k, t) ∈ fs.toList →
    t.sure .length = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hs, hm => by
    simp only [Fields.sure, Bool.and_eq_true] at hs
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hs.1
    · exact Fields.sure_of_mem us hs.2 hm

theorem lookup_widened (k : String) : (xs : List (String × Value)) →
    (xs.map fun p => (p.1, p.2.widened)).lookup k = (xs.lookup k).map Value.widened
  | [] => rfl
  | (j, x) :: xs => by
    by_cases h : k = j
    · subst h; simp
    · have h' : (k == j) = false := beq_false_of_ne h
      simp [List.lookup_cons, h', lookup_widened k xs]

/-- The keys of a value of a record type are the type's, where the type
names each once. -/
theorem key_of_exact {xs : List (String × Value)} {fs : Fields} {n : String}
    (ha : allConform xs fs = true) (hk : fs.hasKey n = true) : xs.any (·.1 == n) = true := by
  obtain ⟨u, hu⟩ := Fields.lookup_of_hasKey fs hk
  have := allConform_lookup xs n u fs ha hu
  cases hx : xs.lookup n with
  | none => simp [hx] at this
  | some x =>
    rw [List.any_eq_true]
    exact ⟨(n, x), mem_of_lookup hx, by simp⟩

/-- A value of the four edges is read as edges, given each edge's value is
read as a length. -/
theorem accepts_edges_record {xs : List (String × Value)} {fs : Fields} (he : isEdges fs = true)
    (hl : xs.length = fs.length) (ha : allConform xs fs = true)
    (hf : ∀ k t x, (k, t) ∈ fs.toList → conforms x t = true → isPx x.widened = true) :
    accepts .edges (.record xs) = true := by
  simp only [isEdges, Bool.and_eq_true, beq_iff_eq, List.all_eq_true] at he
  simp only [accepts, Value.widened_record, reads, Bool.and_eq_true, beq_iff_eq, List.length_map,
    List.all_eq_true, List.any_map, Function.comp_def, lookup_widened]
  refine ⟨⟨by omega, fun n hn => key_of_exact ha (he.2 n hn)⟩, fun n hn => ?_⟩
  obtain ⟨u, hu⟩ := Fields.lookup_of_hasKey fs (he.2 n hn)
  have := allConform_lookup xs n u fs ha hu
  cases hx : xs.lookup n with
  | none => simp [hx] at this
  | some x =>
    simp only [hx, Option.any_some] at this
    simpa using hf n u x (Fields.mem_of_lookup fs hu) this

/-- **`satisfies` is sound where it is sure.** Of a type it lets through and
is sure of, the reader takes every value. -/
theorem satisfies_sound (w : Want) (t : Ty) (hu : t.sure w = true) (hs : satisfies w t = true)
    (v : Value) (hc : conforms v t = true) : accepts w v = true := by
  cases t with
  | either ts =>
    rw [satisfies, satisfiesAll_eq, List.all_eq_true] at hs
    rw [conforms, anyConforms_eq, List.any_eq_true] at hc
    obtain ⟨m, hm, hc⟩ := hc
    have := Tys.sizeOf_lt_of_mem ts hm
    exact satisfies_sound w m (Tys.sure_of_mem ts (by simpa [Ty.sure] using hu) hm) (hs m hm) v hc
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    rename_i xs
    simp only [Bool.and_eq_true, beq_iff_eq] at hc
    cases w
    case finish | edge | carve => simp [Ty.sure] at hu
    all_goals simp only [satisfies, numberIn, listed, isForm, Bool.false_eq_true, reduceCtorEq,
      Bool.or_false, beq_iff_eq] at hs
    simp only [Bool.and_eq_true, satisfiesFields_eq, List.all_eq_true] at hs
    refine accepts_edges_record hs.1 hc.1 hc.2 fun k t x hm hx => ?_
    have := Fields.sizeOf_lt_of_mem fs hm
    have := satisfies_sound .length t (Fields.sure_of_mem fs (by simpa [Ty.sure] using hu) hm) (hs.2 _ hm) x hx
    simpa [accepts, reads] using this
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    cases w <;> simp_all [Ty.sure, Want.isListed, isForm, satisfies, numberIn, accepts, reads]
  | num u =>
    cases u with
    | unknown => simp [Ty.sure] at hu
    | known u =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hc
      · rename_i u'
        cases u <;> cases u' <;> simp [Unit.sameQuantity, Unit.quantity] at hc <;>
          cases w <;> simp_all [satisfies, isForm, numberIn, listed, accepts, reads, extentOk, isPx, dimOf, Unit.isAngle,
            Unit.isTime]
      · simp only [beq_iff_eq] at hc; subst hc
        cases w <;> simp_all [satisfies, isForm, numberIn, listed, accepts, reads]
  | _ =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc <;>
      cases w <;> simp_all [Ty.sure, Want.isOneOf, isForm, motionForms, profileForms, satisfies, satisfiesStr,
        numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk,
        dimOf]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-! ## Where `satisfies` refuses -/

mutual

/-- Whether a type has no union in it, and each record type in it names its
fields once. Of such a type, every value is what the type says, so a value
the reader refuses is refused for the type. -/
def Ty.simple : Ty → Bool
  | .either _ => false
  | .list t => t.simple
  | .record fs => decide (fs.toList.map Prod.fst).Nodup && fs.simple
  | _ => true

def Tys.simple : Tys → Bool
  | .nil => true
  | .cons _ _ => true

def Fields.simple : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.simple && fs.simple

end

theorem Fields.simple_of_mem {k : String} {t : Ty} : (fs : Fields) → fs.simple = true → (k, t) ∈ fs.toList →
    t.simple = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hs, hm => by
    simp only [Fields.simple, Bool.and_eq_true] at hs
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hs.1
    · exact Fields.simple_of_mem us hs.2 hm

/-- Of a record type a carve refuses, with no union in it, every value is
no carve: the record's names are the type's, and each field is of its
type, `ih` being `satisfies_strict` of the fields. -/
theorem carve_strict (fs : Fields) (hn : (fs.toList.map Prod.fst).Nodup ∧ fs.simple = true)
    (h : (fs.hasKey "by" && satisfiesCarve fs) = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.simple = true → w ≠ .carve → w ≠ .int →
      satisfies w t = false → ∀ v, conforms v t = true → accepts w v = false)
    (xs : List (String × Value)) (hl : xs.length = fs.length) (ha : allConform xs fs = true) :
    carveOne (.record (xs.map fun p => (p.1, p.2.widened))) = false := by
  cases hb : fs.hasKey "by"
  · have hl' : fs.lookup "by" = none := by
      cases h' : fs.lookup "by" with
      | none => rfl
      | some u =>
        rw [Fields.hasKey_eq] at hb
        have h1 : (fs.toList.any fun x : String × Ty => x.1 == "by") = true :=
          List.any_eq_true.2 ⟨_, Fields.mem_of_lookup fs h', beq_self_eq_true "by"⟩
        rw [hb] at h1
        exact absurd h1 (by simp)
    have hx := lookup_none_of_exact hn.1 hl ha hl'
    simp only [carveOne, Bool.and_eq_false_iff, List.any_map, Function.comp_def]
    right
    simp only [List.any_eq_false]
    intro p hp hk
    simp only [beq_iff_eq] at hk
    have := List.lookup_eq_none_iff.1 hx p hp
    simp_all
  · simp only [hb, Bool.true_and, satisfiesCarve_eq, List.all_eq_false] at h
    obtain ⟨⟨k, t⟩, hm, hs⟩ := h
    have hfl : fs.lookup k = some t := by
      rw [Fields.lookup_eq]; exact lookup_of_mem _ hn.1 _ hm
    have hxl := allConform_lookup xs k t fs ha hfl
    cases hx : xs.lookup k with
    | none => simp [hx] at hxl
    | some x =>
      simp only [hx, Option.any_some] at hxl
      have hmem : (k, x.widened) ∈ xs.map fun p => (p.1, p.2.widened) := by
        obtain ⟨l₁, l₂, he, _⟩ := List.lookup_eq_some_iff.1 hx
        rw [he]; simp
      cases hk : carveWant k with
      | none => exact carveOne_bad hmem (by simp [carveField, hk])
      | some w =>
        simp only [hk] at hs
        have hw : w ≠ .carve ∧ w ≠ .int := by
          unfold carveWant at hk; repeat' split at hk
          all_goals first | (cases hk; simp) | simp at hk
        have := Fields.sizeOf_lt_of_mem fs hm
        have ha' := ih w t (by simp; omega) (Fields.simple_of_mem fs hn.2 hm) hw.1 hw.2 (by simpa using hs) x hxl
        exact carveOne_bad hmem (by rw [carveField_accepts hk]; exact ha')

/-- Of a list's element type a carve's list refuses, with no union in it,
every value is no carve. -/
theorem carve_value_strict (e : Ty) (he : e.simple = true) (h : carveMembers e = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf e → t.simple = true → w ≠ .carve → w ≠ .int →
      satisfies w t = false → ∀ v, conforms v t = true → accepts w v = false)
    (x : Value) (hx : conforms x e = true) : carveOne x.widened = false := by
  cases e with
  | record fs =>
    rw [carveMembers] at h
    cases x with
    | record xs =>
      simp only [conforms, Bool.and_eq_true, beq_iff_eq] at hx
      simp only [Ty.simple, Bool.and_eq_true, decide_eq_true_eq] at he
      rw [Value.widened_record]
      exact carve_strict fs he h ih xs hx.1 hx.2
    | _ => simp [conforms] at hx
  | either _ => simp [Ty.simple] at he
  | unknown => simp [carveMembers] at h
  | num u => cases u <;> cases x <;> simp_all [conforms, carveOne]
  | _ => cases x <;> simp_all [conforms, carveOne]

/-- An outline's list's element type, with no union in it, that an outline
refuses: of two values of it, the first is no width or the second no
finish. -/
theorem outline_strict (e : Ty) (he : e.simple = true) (h : outlineOk e = false)
    (a b : Value) (ha : conforms a e = true) (hb : conforms b e = true) :
    (isPx a.widened && finishReads b.widened) = false := by
  cases e with
  | either _ => simp [Ty.simple] at he
  | num u =>
    cases u with
    | unknown => cases b <;> simp_all [conforms, finishReads]
    | known u =>
      cases u <;> simp [outlineOk, outlineWidth, outlineFinish, Ty.leavesAll, Ty.leavesAny] at h <;>
        cases a <;> cases b <;> simp_all [conforms, isPx, finishReads, Unit.sameQuantity, Unit.quantity]
  | _ =>
    simp [outlineOk, outlineWidth, outlineFinish, Ty.leavesAll, Ty.leavesAny] at h <;>
      cases a <;> cases b <;> simp_all [conforms, isPx, finishReads]

/-- **`satisfies` refuses no value it need not.** Of a type with no union
in it that it refuses, the reader refuses every value; but a whole number
where a bare number is said, which a count reads. -/
theorem satisfies_strict (w : Want) (t : Ty) (hn : t.simple = true) (hi : w = .int → t ≠ .num (.known .none))
    (hs : satisfies w t = false) (v : Value) (hc : conforms v t = true) (hne : w = .carve → v ≠ .list []) :
    accepts w v = false := by
  cases t with
  | either ts => simp [Ty.simple] at hn
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    rename_i xs
    simp only [Bool.and_eq_true, beq_iff_eq] at hc
    simp only [Ty.simple, Bool.and_eq_true, decide_eq_true_eq] at hn
    cases w
    case edges =>
      simp only [accepts, Value.widened_record, reads, Bool.and_eq_false_iff, List.all_eq_false,
        lookup_widened]
      cases he : isEdges fs
      · simp only [isEdges, Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq, List.all_eq_false] at he
        rcases he with he | ⟨n, hn', hk⟩
        · exact .inl (.inl (by simpa [hc.1] using he))
        · have hl : fs.lookup n = none := by
            cases h : fs.lookup n with
            | none => rfl
            | some u =>
              rw [Fields.hasKey_eq] at hk
              exact absurd (List.any_eq_true.2 ⟨_, Fields.mem_of_lookup fs h, by simp⟩) hk
          refine .inr ⟨n, hn', ?_⟩
          simp [lookup_none_of_exact hn.1 hc.1 hc.2 hl]
      · simp only [satisfies, he, Bool.true_and, satisfiesFields_eq, List.all_eq_false] at hs
        obtain ⟨⟨k, u⟩, hm, hsu⟩ := hs
        have hfl : fs.lookup k = some u := by
          rw [Fields.lookup_eq]; exact lookup_of_mem _ hn.1 _ hm
        have hxl := allConform_lookup xs k u fs hc.2 hfl
        cases hx : xs.lookup k with
        | none => simp [hx] at hxl
        | some x =>
          simp only [hx, Option.any_some] at hxl
          have := Fields.sizeOf_lt_of_mem fs hm
          have ha := satisfies_strict .length u (Fields.simple_of_mem fs hn.2 hm) (by simp) (by simpa using hsu) x hxl
            (by simp)
          refine .inr ⟨k, edge_of_isEdges he hm, ?_⟩
          simpa [hx, accepts, reads] using ha
    case finish | edge => simp [satisfies] at hs
    case carve =>
      simp only [satisfies] at hs
      simp only [accepts, Value.widened_record, reads]
      exact carve_strict fs ⟨hn.1, hn.2⟩ hs (fun w t hlt ht hwc hwi hst v hv => by
        have : sizeOf t < 1 + sizeOf fs := by simp at hlt; omega
        exact satisfies_strict w t ht (fun h => absurd h hwi) hst v hv (fun h => absurd h hwc)) xs hc.1 hc.2
    all_goals simp [accepts, reads, albedoOk, extentOk, isPx, dimOf]
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    rename_i xs
    simp only [List.all_eq_true] at hc
    have he : e.simple = true := by simpa [Ty.simple] using hn
    cases w
    case list => simp [satisfies] at hs
    case pair =>
      simp only [satisfies, listed, Bool.or_eq_false_iff] at hs
      match xs, hc with
      | [], _ | [_], _ | _ :: _ :: _ :: _, _ => simp [accepts, reads]
      | [a, _], hc =>
        have := satisfies_strict .dim e he (by simp) hs.2 a (hc a (by simp)) (by simp)
        simp_all [accepts, reads]
    case edges =>
      simp only [satisfies, listed] at hs
      match xs, hc with
      | [], _ => simp [accepts, reads]
      | a :: _, hc =>
        have := satisfies_strict .length e he (by simp) hs a (hc a (by simp)) (by simp)
        simp_all [accepts, reads]
    case corners =>
      simp only [satisfies, listed] at hs
      match xs, hc with
      | [], _ => simp [accepts, reads]
      | a :: _, hc =>
        have := satisfies_strict .length e he (by simp) hs a (hc a (by simp)) (by simp)
        simp_all [accepts, reads]
    case outline =>
      simp only [satisfies] at hs
      match xs, hc with
      | [a, b], hc =>
        simp only [accepts, Value.widened_list, List.map_cons, List.map_nil, reads]
        exact outline_strict e he hs a b (hc a (by simp)) (hc b (by simp))
      | [], _ | [_], _ | _ :: _ :: _ :: _, _ => simp [accepts, reads]
    case carve =>
      simp only [satisfies] at hs
      match xs, hc, hne rfl with
      | [], _, h => exact absurd rfl h
      | a :: rest, hc, _ =>
        have hb := carve_value_strict e he hs (fun w t hlt ht hwc hwi hst v hv => by
          have : sizeOf t < 1 + sizeOf e := by omega
          exact satisfies_strict w t ht (fun h => absurd h hwi) hst v hv (fun h => absurd h hwc)) a (hc a (by simp))
        simp [accepts, reads, hb]
    all_goals simp [accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf]
  | num u =>
    cases u with
    | unknown =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hc <;>
        cases w <;> simp_all [satisfies, isForm, numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, carveOne]
    | known u =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hc
      · rename_i u'
        cases u <;> cases u' <;> simp [Unit.sameQuantity, Unit.quantity] at hc <;>
          cases w <;> simp_all [satisfies, isForm, numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, isPx, dimOf, Unit.isAngle,
            Unit.isTime]
      · simp only [beq_iff_eq] at hc; subst hc
        cases w <;> simp_all [satisfies, isForm, numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, isPx, dimOf, Unit.isAngle,
          Unit.isTime]
  | _ =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc <;>
      cases w <;> simp_all [Ty.simple, isForm, motionForms, profileForms, tagWants_profile_other, tagWants_motion_other, tagWants_travel_other, satisfies, satisfiesStr,
        numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne,
        Want.takesWord, isPx, dimOf, Unit.isAngle, Unit.isTime]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-! ## At a property -/

/-- **T1 at a property.** Where the check pass says nothing of a plain
expression and is sure of its type at the property, every run is read by
the property's reader, or is refused for a magnitude. -/
theorem prop_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (e : Expr) (hp : e.plain tys = true) (h2 : (synth tys e).2 = false) (w : Want)
    (hu : (synth tys e).1.sure w = true) (hs : satisfies w (synth tys e).1 = true) :
    ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true := by
  intro o ho
  rcases expr_sound tys vals henv e hp h2 o ho with h | ⟨v, rfl, hc⟩
  · exact .inl h
  · exact .inr ⟨v, rfl, satisfies_sound w _ hu hs v hc⟩

/-- **T2 at a property.** Where the check pass says something of a plain
expression, or of its type at the property, some run is refused, or makes
a value the property's reader refuses. -/
theorem prop_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true) (w : Want)
    (hn : (synth tys e).1.simple = true)
    (h : (synth tys e).2 = true ∨ satisfies w (synth tys e).1 = false) :
    .refused ∈ evalAll vals e ∨ ∃ v, .ok v ∈ evalAll vals e ∧ accepts w v = false := by
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_eq_true, false_or] at h
    obtain ⟨v, hv, ⟨hc, hf⟩, hvf⟩ := expr_faithful tys vals henv hfull e hp h2
    refine .inr ⟨v, hv, ?_⟩
    by_cases hw : w = .int ∧ (synth tys e).1 = .num (.known .none)
    · obtain ⟨rfl, ht⟩ := hw
      rw [hf ht]
      rfl
    · exact satisfies_strict w _ hn (fun h1 h2 => hw ⟨h1, h2⟩) h v hc (fun _ hv => by subst hv; cases hvf with
        | list hne _ => exact hne rfl
        | other h => simp [Value.isCompound] at h)
  · exact .inl (expr_no_false_alarm tys vals henv hfull e hp h2)

end Fairlight
