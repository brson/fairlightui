import Fairlight.Proofs.Laws

/-!
# No false alarms

`check.rs` promises that it reports nothing it is not sure of: a property
the check pass refuses is one the reader would refuse too, on whichever
branch reaches it. At a property, that is `no_false_alarm`: where
`satisfies` refuses a type, some value of the type is one the reader does
not take. Whatever the expression in the property's position, if it can
make that value, the frame that reads it is refused.

Some value, not every value: a union is refused if any member is, so that
`if c { "a" } else { b }` is refused where a string is wanted although its
first branch reads.

The theorem is about well-formed types: a union has a member, and a
record's names are distinct (`Ty.wf`). The check pass builds no other.
-/

namespace Fairlight

mutual

def Ty.wf : Ty → Bool
  | .list t => t.wf
  | .record fs => fs.wf
  | .tagged _ ts => ts.wf
  | .either .nil => false
  | .either ts => ts.wf
  | _ => true

def Tys.wf : Tys → Bool
  | .nil => true
  | .cons t ts => t.wf && ts.wf

def Fields.wf : Fields → Bool
  | .nil => true
  | .cons k t fs => !fs.hasKey k && t.wf && fs.wf

end

mutual

/-- A value of a type, where it has one: the plainest. -/
def Ty.sample : Ty → Value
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
  | .list _ => .list []
  | .record fs => .record fs.sample
  | .ident n => .name n
  | .word => .name ""
  | .indexed => .indexed ""
  | .tagged n ts => .call n ts.sample
  | .either (.cons t _) => t.sample
  | .either .nil => .nil
  | .unknown => .nil

def Tys.sample : Tys → List Value
  | .nil => []
  | .cons t ts => t.sample :: ts.sample

def Fields.sample : Fields → List (String × Value)
  | .nil => []
  | .cons k t fs => (k, t.sample) :: fs.sample

end

theorem Fields.sample_length : (fs : Fields) → fs.sample.length = fs.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.sample, Fields.length, Fields.sample_length fs]

theorem Tys.wf_of_mem {t : Ty} : (ts : Tys) → ts.wf = true → t ∈ ts.toList → t.wf = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hw, hm => by
    simp only [Tys.wf, Bool.and_eq_true] at hw
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hw.1
    · exact Tys.wf_of_mem us hw.2 hm

/-- A field a record does not name is no business of the record's. -/
theorem allConform_skip (k : String) (x : Value) (xs : List (String × Value)) :
    (rest : Fields) → rest.hasKey k = false → allConform ((k, x) :: xs) rest = allConform xs rest
  | .nil, _ => by simp [allConform]
  | .cons j u r, h => by
    simp only [Fields.hasKey, Bool.or_eq_false_iff] at h
    have hj : (j == k) = false := h.1
    simp only [allConform_cons, List.lookup_cons, allConform_skip k x xs r h.2]
    simp [hj]

mutual

theorem conforms_sample (t : Ty) (hw : t.wf = true) : conforms t.sample t = true := by
  cases t with
  | num u => cases u <;> simp [Ty.sample, conforms, Unit.sameQuantity]
  | record fs =>
    simp only [Ty.sample, conforms, Fields.sample_length, beq_self_eq_true, Bool.true_and]
    exact fields_sample fs (by simpa [Ty.wf] using hw)
  | either ts =>
    cases ts with
    | nil => simp [Ty.wf] at hw
    | cons u us =>
      simp only [Ty.wf, Tys.wf, Bool.and_eq_true] at hw
      simp [Ty.sample, conforms, anyConforms, conforms_sample u hw.1]
  | tagged n ts =>
    simp only [Ty.sample, conforms, beq_self_eq_true, Bool.true_and]
    exact args_sample ts (by simpa [Ty.wf] using hw)
  | _ => simp [Ty.sample, conforms]

theorem args_sample (ts : Tys) (hw : ts.wf = true) : argsConform ts.sample ts = true := by
  cases ts with
  | nil => simp [Tys.sample, argsConform]
  | cons t rest =>
    simp only [Tys.wf, Bool.and_eq_true] at hw
    simp only [Tys.sample, argsConform, conforms_sample t hw.1, args_sample rest hw.2, Bool.and_self]

theorem fields_sample (fs : Fields) (hw : fs.wf = true) : allConform fs.sample fs = true := by
  cases fs with
  | nil => simp [allConform]
  | cons k t rest =>
    simp only [Fields.wf, Bool.and_eq_true, Bool.not_eq_true'] at hw
    simp only [Fields.sample, allConform_cons, List.lookup_cons, beq_self_eq_true, Option.any_some,
      conforms_sample t hw.1.2, Bool.true_and]
    rw [allConform_skip k _ _ rest hw.1.1]
    exact fields_sample rest hw.2

end

theorem Fields.sample_hasKey (n : String) : (fs : Fields) → fs.sample.any (·.1 == n) = fs.hasKey n
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.sample, Fields.hasKey, Fields.sample_hasKey n fs]

/-- A record type that is not edges has a value the reader does not take as
edges. -/
theorem refused_edges_record (fs : Fields) (h : isEdges fs = false) :
    accepts .edges (.record fs.sample) = false := by
  simp only [isEdges, Bool.and_eq_false_iff] at h
  have hl : (fs.sample.map fun p => (p.1, p.2.widened)).length = fs.length := by
    simp [Fields.sample_length]
  have hk : ∀ n, (fs.sample.map fun p => (p.1, p.2.widened)).any (·.1 == n) = fs.hasKey n := by
    intro n; simp [List.any_map, Function.comp_def, ← Fields.sample_hasKey n fs]
  simp only [accepts, Value.widened_record, reads, hl, hk, Bool.and_eq_false_iff]
  rcases h with h | h
  · exact .inl (.inl h)
  · exact .inl (.inr h)

theorem Fields.wf_of_mem {k : String} {t : Ty} : (fs : Fields) → fs.wf = true → (k, t) ∈ fs.toList → t.wf = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hw, hm => by
    simp only [Fields.wf, Bool.and_eq_true] at hw
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hw.1.2
    · exact Fields.wf_of_mem us hw.2 hm

theorem Fields.nodup_of_wf : (fs : Fields) → fs.wf = true → (fs.toList.map Prod.fst).Nodup
  | .nil, _ => by simp [Fields.toList]
  | .cons k t us, hw => by
    simp only [Fields.wf, Bool.and_eq_true, Bool.not_eq_true'] at hw
    have hk := hw.1.1
    rw [Fields.hasKey_eq, List.any_eq_false] at hk
    simp only [Fields.toList, List.map_cons, List.nodup_cons, List.mem_map]
    refine ⟨?_, Fields.nodup_of_wf us hw.2⟩
    rintro ⟨p, hp, rfl⟩
    simpa using hk p hp

/-- Of four fields that are the four edges, each is an edge. -/
theorem edge_of_isEdges {fs : Fields} {k : String} {t : Ty} (he : isEdges fs = true)
    (hm : (k, t) ∈ fs.toList) : k ∈ edgeNames := by
  apply Classical.byContradiction
  intro hk
  simp only [isEdges, Bool.and_eq_true, beq_iff_eq, List.all_eq_true] at he
  have hsub : edgeNames ⊆ (fs.toList.map Prod.fst).erase k := by
    intro n hn
    have hne : n ≠ k := by rintro rfl; exact hk hn
    have := he.2 n hn
    rw [Fields.hasKey_eq, List.any_eq_true] at this
    obtain ⟨p, hp, hpn⟩ := this
    exact (List.mem_erase_of_ne hne).2 (List.mem_map.2 ⟨p, hp, by simpa using hpn⟩)
  have hl := (show edgeNames.Nodup by decide).length_le_of_subset hsub
  have hin : k ∈ fs.toList.map Prod.fst := List.mem_map.2 ⟨(k, t), hm, rfl⟩
  rw [List.length_erase_of_mem hin, List.length_map, ← Fields.length_eq, he.1] at hl
  simp [edgeNames] at hl

/-- A record's plainest value but at `n`, which is `v`. -/
def Fields.sampleWith (n : String) (v : Value) : Fields → List (String × Value)
  | .nil => []
  | .cons k t fs => (k, if k == n then v else t.sample) :: fs.sampleWith n v

theorem Fields.sampleWith_length (n : String) (v : Value) : (fs : Fields) → (fs.sampleWith n v).length = fs.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.sampleWith, Fields.length, Fields.sampleWith_length n v fs]

theorem Fields.sampleWith_hasKey (n : String) (v : Value) (m : String) :
    (fs : Fields) → (fs.sampleWith n v).any (·.1 == m) = fs.hasKey m
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.sampleWith, Fields.hasKey, Fields.sampleWith_hasKey n v m fs]

theorem Fields.sampleWith_lookup (n : String) (v : Value) :
    (fs : Fields) → fs.hasKey n = true →
      ((fs.sampleWith n v).map fun p => (p.1, p.2.widened)).lookup n = some v.widened
  | .nil, h => by simp [Fields.hasKey] at h
  | .cons k _ fs, h => by
    by_cases hk : k = n
    · subst hk; simp [Fields.sampleWith]
    · simp only [Fields.hasKey, Bool.or_eq_true, beq_iff_eq, hk, false_or] at h
      have hk' : (n == k) = false := beq_false_of_ne (Ne.symm hk)
      simp [Fields.sampleWith, List.lookup_cons, hk', Fields.sampleWith_lookup n v fs h]

theorem fields_sampleWith (n : String) (v : Value) :
    (fs : Fields) → fs.wf = true → (∀ t, (n, t) ∈ fs.toList → conforms v t = true) →
      allConform (fs.sampleWith n v) fs = true
  | .nil, _, _ => by simp [allConform]
  | .cons k t rest, hw, hv => by
    simp only [Fields.wf, Bool.and_eq_true, Bool.not_eq_true'] at hw
    have hx : conforms (if k == n then v else t.sample) t = true := by
      by_cases hk : k = n
      · subst hk; simpa using hv t (by simp [Fields.toList])
      · simpa [hk] using conforms_sample t hw.1.2
    simp only [Fields.sampleWith, allConform_cons, List.lookup_cons, beq_self_eq_true, Option.any_some, hx,
      Bool.true_and]
    rw [allConform_skip k _ _ rest hw.1.1]
    exact fields_sampleWith n v rest hw.2 fun u hu => hv u (by simp [Fields.toList, hu])

/-- A call of no profile's tag is no profile. -/
theorem tagWants_profile_other {n : String}
    (h : ¬(n = "bevel" ∨ n = "groove" ∨ n = "dome" ∨ n = "cylinder" ∨ n = "edge")) : tagWants .profile n = none := by
  simp only [not_or] at h
  simp [tagWants, h.1, h.2.1, h.2.2.1, h.2.2.2.1, h.2.2.2.2]

/-- A call of no travel's tag is no travel. -/
theorem tagWants_travel_other {n : String} (h : ¬(n = "vertical" ∨ n = "horizontal")) :
    tagWants .travel n = none := by
  simp only [not_or] at h
  simp [tagWants, h.1, h.2]

/-- A call of no motion's tag is no motion. -/
theorem tagWants_motion_other {n : String} (h : ¬n = "spring") : tagWants .motion n = none := by
  simp [tagWants, h]

theorem satisfiesCarve_eq : (fs : Fields) → satisfiesCarve fs = fs.toList.all fun p =>
    match carveWant p.1 with
    | some w => satisfies w p.2
    | none => false
  | .nil => by simp [satisfiesCarve, Fields.toList]
  | .cons k t fs => by
    rw [satisfiesCarve]
    cases hk : carveWant k <;> simp [Fields.toList, satisfiesCarve_eq fs, hk]

/-- A carve's field is read as its want reads it. -/
theorem carveField_accepts {k : String} {w : Want} (h : carveWant k = some w) (v : Value) :
    carveField k v.widened = accepts w v := by
  simp only [carveField, h]
  unfold carveWant at h
  repeat' split at h
  all_goals first
    | (cases h; simp [partReads, accepts, reads])
    | simp at h

/-- A record with a field a carve refuses is no carve. -/
theorem carveOne_bad {xs : List (String × Value)} {k : String} {x : Value} (hm : (k, x.widened) ∈ xs)
    (h : carveField k x.widened = false) : carveOne (.record xs) = false := by
  simp only [carveOne, Bool.and_eq_false_iff, List.all_eq_false]
  exact .inl ⟨_, hm, by simpa using h⟩

/-- Of a record type a carve refuses, a value no carve. -/
theorem carve_record_bad (fs : Fields) (hw : (Ty.record fs).wf = true)
    (h : (fs.hasKey "by" && satisfiesCarve fs) = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ v, conforms v (.record fs) = true ∧ carveOne v.widened = false := by
  have hfw : fs.wf = true := by simpa [Ty.wf] using hw
  cases hb : fs.hasKey "by"
  · refine ⟨_, conforms_sample _ hw, ?_⟩
    simp only [Ty.sample, Value.widened_record, carveOne, Bool.and_eq_false_iff, List.any_map,
      Function.comp_def]
    right
    have := Fields.sample_hasKey "by" fs
    rw [hb] at this
    simpa using this
  · simp only [hb, Bool.true_and, satisfiesCarve_eq, List.all_eq_false] at h
    obtain ⟨⟨k, t⟩, hm, hs⟩ := h
    have hkey : fs.hasKey k = true := by
      rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨(k, t), hm, by simp⟩
    have hn := Fields.nodup_of_wf fs hfw
    have htw : t.wf = true := Fields.wf_of_mem fs hfw hm
    -- A value of the type with `x` at the field `k`.
    have hwith : ∀ x, conforms x t = true → conforms (.record (fs.sampleWith k x)) (.record fs) = true := by
      intro x hx
      simp only [conforms, Fields.sampleWith_length, beq_self_eq_true, Bool.true_and]
      refine fields_sampleWith k x fs hfw fun u hu => ?_
      have h1 := lookup_of_mem _ hn _ hu
      have h2 := lookup_of_mem _ hn _ hm
      simp only at h1 h2
      rw [h1] at h2; cases h2; exact hx
    have hmem : ∀ x, (k, x.widened) ∈ (fs.sampleWith k x).map fun p => (p.1, p.2.widened) := fun x => by
      obtain ⟨l₁, l₂, he, _⟩ := List.lookup_eq_some_iff.1 (Fields.sampleWith_lookup k x fs hkey)
      rw [he]; simp
    cases hk : carveWant k with
    | none =>
      refine ⟨_, hwith _ (conforms_sample t htw), ?_⟩
      rw [Value.widened_record]
      exact carveOne_bad (hmem t.sample) (by simp [carveField, hk])
    | some w =>
      simp only [hk] at hs
      have := Fields.sizeOf_lt_of_mem fs hm
      obtain ⟨x, hx, ha⟩ := ih w t (by simp; omega) htw (by simpa using hs)
      refine ⟨_, hwith x hx, ?_⟩
      rw [Value.widened_record]
      exact carveOne_bad (hmem x) (by rw [carveField_accepts hk]; exact ha)

theorem carveMemberAll_false : (ts : Tys) → carveMemberAll ts = false → ∃ m ∈ ts.toList, carveMembers m = false
  | .nil, h => by simp [carveMemberAll] at h
  | .cons t ts, h => by
    rw [carveMemberAll] at h
    simp only [Bool.and_eq_false_iff] at h
    rcases h with h | h
    · exact ⟨t, by simp, h⟩
    · obtain ⟨m, hm, hm'⟩ := carveMemberAll_false ts h
      exact ⟨m, by simp [hm], hm'⟩

/-- Of a list's element type a carve's list refuses, a value no carve. -/
theorem carve_members_bad :
    (e : Ty) → e.wf = true → carveMembers e = false →
    (∀ (w : Want) (t : Ty), sizeOf t < sizeOf e → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) →
    ∃ x, conforms x e = true ∧ carveOne x.widened = false
  | .record fs, hw, h, ih => by
    rw [carveMembers] at h
    exact carve_record_bad fs hw h ih
  | .unknown, _, h, _ => by simp [carveMembers] at h
  | .either ts, hw, h, ih => by
    rw [carveMembers] at h
    obtain ⟨m, hm, hm'⟩ := carveMemberAll_false ts h
    have hmw : m.wf = true := by
      cases ts with
      | nil => simp at hm
      | cons u us => exact Tys.wf_of_mem _ (by simpa [Ty.wf] using hw) hm
    have hlt := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨x, hx, hb⟩ := carve_members_bad m hmw hm' fun w t ht => ih w t (by simp; omega)
    refine ⟨x, ?_, hb⟩
    simp only [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, hx⟩
  | .num u, hw, _, _ => ⟨_, conforms_sample _ hw, by cases u <;> simp [Ty.sample, carveOne]⟩
  | .int, hw, _, _ | .str, hw, _, _ | .bool, hw, _, _ | .colour, hw, _, _ | .finish, hw, _, _
  | .range, hw, _, _ | .list _, hw, _, _ | .ident _, hw, _, _ | .word, hw, _, _ | .tagged _ _, hw, _, _
  | .indexed, hw, _, _ | .material, hw, _, _ | .lit _, hw, _, _ =>
    ⟨_, conforms_sample _ hw, by simp [Ty.sample, carveOne]⟩
termination_by e => sizeOf e
decreasing_by all_goals (simp_wf; omega)

/-- **No false alarms.** Where the check pass refuses a type, some value of
it is one the reader refuses. -/
theorem no_false_alarm (w : Want) (t : Ty) (hw : t.wf = true) (h : satisfies w t = false) :
    ∃ v, conforms v t = true ∧ accepts w v = false := by
  cases t with
  | unknown => simp [satisfies] at h
  | either ts =>
    rw [satisfies, satisfiesAll_eq] at h
    simp only [List.all_eq_false] at h
    obtain ⟨m, hm, hs⟩ := h
    have hmw : m.wf = true := by
      cases ts with
      | nil => simp at hm
      | cons u us => exact Tys.wf_of_mem _ (by simpa [Ty.wf] using hw) hm
    have := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨v, hc, ha⟩ := no_false_alarm w m hmw (by simpa using hs)
    refine ⟨v, ?_, ha⟩
    simp only [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, hc⟩
  | list e =>
    have hew : e.wf = true := by simpa [Ty.wf] using hw
    cases w with
    | pair =>
      simp only [satisfies, listed, Bool.or_eq_false_iff] at h
      obtain ⟨v, hc, ha⟩ := no_false_alarm .dim e hew h.2
      exact ⟨.list [v, v], by simp [conforms, hc], by simp_all [accepts, reads]⟩
    | edges =>
      simp only [satisfies, listed] at h
      obtain ⟨v, hc, ha⟩ := no_false_alarm .length e hew h
      exact ⟨.list [v], by simp [conforms, hc], by simp_all [accepts, reads]⟩
    | corners =>
      simp only [satisfies, listed] at h
      obtain ⟨v, hc, ha⟩ := no_false_alarm .length e hew h
      exact ⟨.list [v, v, v, v], by simp [conforms, hc], by simp_all [accepts, reads]⟩
    | carve =>
      simp only [satisfies] at h
      obtain ⟨x, hx, hb⟩ := carve_members_bad e hew h fun w t ht htw hs => by
        have : sizeOf t < sizeOf (Ty.list e) := by simp; omega
        exact no_false_alarm w t htw hs
      exact ⟨.list [x], by simp [conforms, hx], by simp [accepts, reads, maxCarves, hb]⟩
    | _ => exact ⟨.list [], by simp [conforms], by simp_all [satisfies, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf]⟩
  | num u =>
    cases u <;> cases w <;> exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, listed, numberIn, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, Ty.sample, isPx, dimOf, Unit.isAngle, Unit.isTime]⟩
  | record fs =>
    cases w with
    | edges =>
      cases he : isEdges fs
      · exact ⟨_, conforms_sample _ hw, refused_edges_record fs he⟩
      simp only [satisfies, he, Bool.true_and, satisfiesFields_eq, List.all_eq_false] at h
      obtain ⟨⟨k, t⟩, hm, hs⟩ := h
      have hfw : fs.wf = true := by simpa [Ty.wf] using hw
      have := Fields.sizeOf_lt_of_mem fs hm
      obtain ⟨v, hc, ha⟩ := no_false_alarm .length t (Fields.wf_of_mem fs hfw hm) (by simpa using hs)
      have hn := Fields.nodup_of_wf fs hfw
      refine ⟨.record (fs.sampleWith k v), ?_, ?_⟩
      · simp only [conforms, Fields.sampleWith_length, beq_self_eq_true, Bool.true_and]
        refine fields_sampleWith k v fs hfw fun u hu => ?_
        have h1 := lookup_of_mem _ hn _ hu
        have h2 := lookup_of_mem _ hn _ hm
        simp only at h1 h2
        rw [h1] at h2; cases h2; exact hc
      · have hk := edge_of_isEdges he hm
        have hkey : fs.hasKey k = true := by
          rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨(k, t), hm, by simp⟩
        simp only [accepts, Value.widened_record, reads, Bool.and_eq_false_iff, List.all_eq_false]
        refine .inr ⟨k, hk, ?_⟩
        rw [Fields.sampleWith_lookup k v fs hkey]
        simpa [accepts, reads] using ha
    | carve =>
      simp only [satisfies] at h
      obtain ⟨v, hv, hb⟩ := carve_record_bad fs hw h fun w t ht htw hs => by
        have : sizeOf t < 1 + sizeOf fs := by simp at ht; omega
        exact no_false_alarm w t htw hs
      refine ⟨v, hv, ?_⟩
      cases v with
      | record xs => simpa [accepts, reads] using hb
      | _ => simp [conforms] at hv
    | _ => exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, listed, numberIn, accepts, reads, albedoOk, extentOk, Ty.sample, isPx, dimOf]⟩
  | tagged n ts =>
    cases w <;> exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, listed, numberIn, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, Ty.sample, isPx, dimOf, isForm,
        motionForms, profileForms, tagWants_profile_other, tagWants_motion_other, tagWants_travel_other]⟩
  | _ =>
    cases w <;> exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, satisfiesStr, listed, numberIn, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, Ty.sample, isPx, dimOf, Want.takesWord,
        Unit.isAngle, Unit.isTime, isForm, motionForms, profileForms]⟩
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

end Fairlight
