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
  | .tuple .nil => false
  | .tuple ts => ts.wf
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
  | .material => .material
  | .list _ => .list []
  | .tuple ts => .tuple ts.sample
  | .record fs => .record fs.sample
  | .ident n => .name n
  | .word => .name ""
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

theorem Ty.wf_tuple {ts : Tys} (h : (Ty.tuple ts).wf = true) : ts.wf = true := by
  cases ts <;> simp_all [Ty.wf]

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
  | num u => cases u <;> simp [Ty.sample, conforms]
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
  | tuple ts =>
    simp only [Ty.sample, conforms]
    exact args_sample ts (Ty.wf_tuple hw)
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
  simp only [accepts, reads, Fields.sample_length, Fields.sample_hasKey, Bool.and_eq_false_iff]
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
      (fs.sampleWith n v).lookup n = some v
  | .nil, h => by simp [Fields.hasKey] at h
  | .cons k _ fs, h => by
    by_cases hk : k = n
    · subst hk; simp [Fields.sampleWith]
    · simp only [Fields.hasKey, Bool.or_eq_true, beq_iff_eq, hk, false_or] at h
      have hk' : (n == k) = false := beq_false_of_ne (Ne.symm hk)
      simp [Fields.sampleWith, List.lookup_cons, hk', Fields.sampleWith_lookup n v fs h]

theorem Fields.mem_sampleWith (n : String) (v : Value) :
    (fs : Fields) → fs.hasKey n = true → (n, v) ∈ fs.sampleWith n v
  | .nil, h => by simp [Fields.hasKey] at h
  | .cons k _ fs, h => by
    by_cases hk : k = n
    · subst hk; simp [Fields.sampleWith]
    · simp only [Fields.hasKey, Bool.or_eq_true, beq_iff_eq, hk, false_or] at h
      simp [Fields.sampleWith, Fields.mem_sampleWith n v fs h]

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

/-! ## A place's want -/

/-- The wants a part of a form or a finish is held to. -/
def Want.part : Want → Bool
  | .length | .angle | .duration | .ratio | .oneOf _ | .edge | .colour | .albedo | .material | .extent => true
  | _ => false

theorem partReads_eq {w : Want} (hw : w.part = true) (v : Value) : partReads w v = reads w v := by
  cases w <;> simp [Want.part] at hw <;> cases v <;> rfl

theorem accepts_part {w : Want} (hw : w.part = true) (v : Value) : accepts w v = partReads w v := by
  rw [partReads_eq hw, accepts]

theorem tagWants_part {w : Want} {g : String} {ws : List Want} (h : tagWants w g = some ws) :
    ∀ aw ∈ ws, aw.part = true := by
  unfold tagWants at h
  repeat' split at h
  all_goals first | (cases h; decide) | simp at h

theorem finishWant_part {k : String} {fw : Want} (h : finishWant k = some fw) : fw.part = true := by
  unfold finishWant at h
  repeat' split at h
  all_goals first | (cases h; rfl) | simp at h

theorem satisfiesCarve_eq : (fs : Fields) → satisfiesCarve fs = fs.toList.all fun p =>
    match carveWant p.1 with
    | some w => satisfies w p.2
    | none => false
  | .nil => by simp [satisfiesCarve, Fields.toList]
  | .cons k t fs => by
    rw [satisfiesCarve]
    cases hk : carveWant k <;> simp [Fields.toList, satisfiesCarve_eq fs, hk]

/-- A carve's field is read as its want reads it: a carve is read with its
whole numbers whole, which only its `by` reads, an index. -/
theorem carveField_accepts {k : String} {w : Want} (h : carveWant k = some w) (v : Value) :
    carveField k v = accepts w v := by
  simp only [carveField, h]
  unfold carveWant at h
  repeat' split at h
  all_goals first
    | (cases h; simp [partReads, accepts, reads])
    | simp at h

/-- A record with a field a carve refuses is no carve. -/
theorem carveOne_bad {xs : List (String × Value)} {k : String} {x : Value} (hm : (k, x) ∈ xs)
    (h : carveField k x = false) : carveOne (.record xs) = false := by
  simp only [carveOne, Bool.and_eq_false_iff, List.all_eq_false]
  exact .inl ⟨_, hm, by simpa using h⟩

/-- Of a record type a carve refuses, a value no carve. -/
theorem carve_record_bad (fs : Fields) (hw : (Ty.record fs).wf = true)
    (h : (fs.hasKey "by" && satisfiesCarve fs) = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ v, conforms v (.record fs) = true ∧ carveOne v = false := by
  have hfw : fs.wf = true := by simpa [Ty.wf] using hw
  cases hb : fs.hasKey "by"
  · refine ⟨_, conforms_sample _ hw, ?_⟩
    simp only [Ty.sample, carveOne, Bool.and_eq_false_iff]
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
    have hmem : ∀ x, (k, x) ∈ fs.sampleWith k x := fun x => Fields.mem_sampleWith k x fs hkey
    cases hk : carveWant k with
    | none =>
      refine ⟨_, hwith _ (conforms_sample t htw), ?_⟩
      exact carveOne_bad (hmem t.sample) (by simp [carveField, hk])
    | some w =>
      simp only [hk] at hs
      have := Fields.sizeOf_lt_of_mem fs hm
      obtain ⟨x, hx, ha⟩ := ih w t (by simp; omega) htw (by simpa using hs)
      refine ⟨_, hwith x hx, ?_⟩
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
    ∃ x, conforms x e = true ∧ carveOne x = false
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
  | .list _, hw, _, _ | .tuple _, hw, _, _ | .ident _, hw, _, _ | .word, hw, _, _ | .tagged _ _, hw, _, _
  | .material, hw, _, _ | .lit _, hw, _, _ =>
    ⟨_, conforms_sample _ hw, by simp [Ty.sample, carveOne]⟩
termination_by e => sizeOf e
decreasing_by all_goals (simp_wf; omega)

theorem Tys.allNameOne_false : (ts : Tys) → Tys.allNameOne ts = false → ∃ m ∈ ts.toList, m.namesOne = false
  | .nil, h => by simp [Tys.allNameOne] at h
  | .cons t ts, h => by
    simp only [Tys.allNameOne, Bool.and_eq_false_iff] at h
    rcases h with h | h
    · exact ⟨t, by simp, h⟩
    · obtain ⟨m, hm, hm'⟩ := Tys.allNameOne_false ts h
      exact ⟨m, by simp [hm], hm'⟩

/-- Of a type that does not name an id, a value that names none, whatever
index is beside it. -/
theorem namesOne_bad : (n : Ty) → n.wf = true → n.namesOne = false →
    ∃ v, conforms v n = true ∧ ∀ x, idOk (.tuple [v, x]) = false
  | .either ts, hw, h => by
    obtain ⟨m, hm, hm'⟩ := Tys.allNameOne_false ts (by simpa [Ty.namesOne] using h)
    have hmw : m.wf = true := by
      cases ts with
      | nil => simp at hm
      | cons u us => exact Tys.wf_of_mem _ (by simpa [Ty.wf] using hw) hm
    have := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨v, hv, hb⟩ := namesOne_bad m hmw hm'
    refine ⟨v, ?_, hb⟩
    simp only [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, hv⟩
  | .num u, hw, _ => ⟨_, conforms_sample _ hw, fun x => by cases u <;> simp [Ty.sample, idOk]⟩
  | .int, hw, _ | .bool, hw, _ | .colour, hw, _ | .finish, hw, _ | .list _, hw, _
  | .tuple _, hw, _ | .record _, hw, _ | .tagged _ _, hw, _ | .material, hw, _ =>
    ⟨_, conforms_sample _ hw, fun x => by simp [Ty.sample, idOk]⟩
  | .ident _, _, h | .word, _, h | .str, _, h | .lit _, _, h | .unknown, _, h => by simp [Ty.namesOne] at h
termination_by n => sizeOf n
decreasing_by all_goals (simp_wf; omega)

/-! ### A value refused for a part -/

/-- Arguments of their types, one refused at its place's want, where `ih`
gives a refused value of an argument's type. -/
theorem args_bad : (ws : List Want) → (ts : Tys) → ts.wf = true → satisfiesArgs ws ts = false →
    (∀ (w : Want) (t : Ty), t ∈ ts.toList → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) →
    ∃ vs, argsConform vs ts = true ∧ ∃ p ∈ vs.zip ws, accepts p.2 p.1 = false
  | w :: ws, .cons t ts, hw, h, ih => by
    simp only [Tys.wf, Bool.and_eq_true] at hw
    rw [satisfiesArgs] at h
    simp only [Bool.and_eq_false_iff] at h
    by_cases ht : satisfies w t = false
    · obtain ⟨x, hx, ha⟩ := ih w t (by simp) hw.1 ht
      exact ⟨x :: ts.sample, by simp [argsConform, hx, args_sample ts hw.2], (x, w), by simp, ha⟩
    · have hs : satisfiesArgs ws ts = false := by simpa [ht] using h
      obtain ⟨vs, hvs, q, hq, ha⟩ := args_bad ws ts hw.2 hs fun w u hu => ih w u (by simp [hu])
      exact ⟨t.sample :: vs, by simp [argsConform, conforms_sample t hw.1, hvs], q, by simp [hq], ha⟩
  | [], _, _, h, _ => by simp [satisfiesArgs] at h
  | _ :: _, .nil, _, h, _ => by simp [satisfiesArgs] at h

/-- A form's arguments with one its reader refuses at its place: refused. -/
theorem formOk_bad {g : String} {ws : List Want} (hp : ∀ w ∈ ws, w.part = true) {vs : List Value}
    (h : ∃ p ∈ vs.zip ws, accepts p.2 p.1 = false) : formOk g ws vs = false := by
  obtain ⟨⟨x, w⟩, hm, ha⟩ := h
  simp only [formOk, Bool.and_eq_false_iff, List.all_eq_false]
  right
  refine ⟨(x, w), hm, ?_⟩
  rw [accepts_part (hp w (List.of_mem_zip hm).2)] at ha
  simpa using ha

/-- A record of a type with `x` at its field `k`. -/
theorem record_with (fs : Fields) (hw : fs.wf = true) {k : String} {t : Ty} (hm : (k, t) ∈ fs.toList) {x : Value}
    (hx : conforms x t = true) :
    conforms (.record (fs.sampleWith k x)) (.record fs) = true ∧
      (k, x) ∈ fs.sampleWith k x := by
  have hn := Fields.nodup_of_wf fs hw
  have hkey : fs.hasKey k = true := by
    rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨(k, t), hm, by simp⟩
  refine ⟨?_, ?_⟩
  · simp only [conforms, Fields.sampleWith_length, beq_self_eq_true, Bool.true_and]
    refine fields_sampleWith k x fs hw fun u hu => ?_
    have h1 := lookup_of_mem _ hn _ hu
    have h2 := lookup_of_mem _ hn _ hm
    simp only at h1 h2
    rw [h1] at h2; cases h2; exact hx
  · exact Fields.mem_sampleWith k x fs hkey

/-- Of a type an edge's measure is not, a value no length nor percentage. -/
theorem measure_bad : (t : Ty) → t.wf = true → satisfiesMeasure t = false →
    ∃ x, conforms x t = true ∧ x.isMeasure = false
  | .either ts, hw, h => by
    rw [satisfiesMeasure] at h
    obtain ⟨m, hm, hm'⟩ := measure_all ts h
    have hmw : m.wf = true := by
      cases ts with
      | nil => simp at hm
      | cons u us => exact Tys.wf_of_mem _ (by simpa [Ty.wf] using hw) hm
    have := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨x, hx, hb⟩ := measure_bad m hmw hm'
    refine ⟨x, ?_, hb⟩
    simp only [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, hx⟩
  | .num u, hw, h => ⟨_, conforms_sample _ hw, by
      have h' : numberIn [.px, .pct] (.num u) = false := by simpa [satisfiesMeasure] using h
      cases u with
      | unknown => simp [numberIn] at h'
      | known u => cases u <;> simp_all [numberIn, Ty.sample, Value.isMeasure]⟩
  | .unknown, _, h => by simp [satisfiesMeasure] at h
  | .int, hw, _ | .str, hw, _ | .bool, hw, _ | .colour, hw, _ | .finish, hw, _ | .list _, hw, _
  | .tuple _, hw, _
  | .record _, hw, _ | .ident _, hw, _ | .word, hw, _ | .tagged _ _, hw, _ | .material, hw, _
  | .lit _, hw, _ => ⟨_, conforms_sample _ hw, by simp [Ty.sample, Value.isMeasure]⟩
termination_by t => sizeOf t
decreasing_by simp_wf; omega
where
  measure_all : (ts : Tys) → satisfiesMeasureAll ts = false → ∃ m ∈ ts.toList, satisfiesMeasure m = false
    | .nil, h => by simp [satisfiesMeasureAll] at h
    | .cons t ts, h => by
      rw [satisfiesMeasureAll] at h
      simp only [Bool.and_eq_false_iff] at h
      rcases h with h | h
      · exact ⟨t, by simp, h⟩
      · obtain ⟨m, hm, h'⟩ := measure_all ts h
        exact ⟨m, by simp [hm], h'⟩

theorem satisfiesFinish_eq : (fs : Fields) → satisfiesFinish fs = fs.toList.all fun p =>
    match finishWant p.1 with
    | some w => satisfies w p.2
    | none => false
  | .nil => by simp [satisfiesFinish, Fields.toList]
  | .cons k t fs => by
    rw [satisfiesFinish]
    cases hk : finishWant k <;> simp [Fields.toList, satisfiesFinish_eq fs, hk]

theorem satisfiesEdge_eq : (fs : Fields) → satisfiesEdge fs = fs.toList.all fun p =>
    if edgeMeasure p.1 then satisfiesMeasure p.2
    else if p.1 == "angle" then satisfies .angle p.2
    else if p.1 == "plateau_radius" then satisfies .length p.2
    else false
  | .nil => by simp [satisfiesEdge, Fields.toList]
  | .cons k t fs => by
    rw [satisfiesEdge]
    simp [Fields.toList, satisfiesEdge_eq fs]

/-- Of a record type a finish refuses, a value no finish. -/
theorem finish_record_bad (fs : Fields) (hw : (Ty.record fs).wf = true) (h : satisfiesFinish fs = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ v, conforms v (.record fs) = true ∧ accepts .finish v = false := by
  have hfw : fs.wf = true := by simpa [Ty.wf] using hw
  rw [satisfiesFinish_eq, List.all_eq_false] at h
  obtain ⟨⟨k, t⟩, hm, hs⟩ := h
  have htw := Fields.wf_of_mem fs hfw hm
  have hbad : ∀ x, conforms x t = true → finishField k x = false →
      ∃ v, conforms v (.record fs) = true ∧ accepts .finish v = false := fun x hx hf => by
    obtain ⟨hc, hmem⟩ := record_with fs hfw hm hx
    refine ⟨_, hc, ?_⟩
    simp only [accepts, reads, finishReads, List.all_eq_false]
    exact ⟨(k, x), hmem, by simpa using hf⟩
  cases hk : finishWant k with
  | none => exact hbad t.sample (conforms_sample t htw) (by simp [finishField, hk])
  | some w =>
    simp only [hk] at hs
    have := Fields.sizeOf_lt_of_mem fs hm
    obtain ⟨x, hx, ha⟩ := ih w t (by simp; omega) htw (by simpa using hs)
    refine hbad x hx ?_
    rw [accepts_part (finishWant_part hk)] at ha
    simpa [finishField, hk] using ha

/-- Of a record type an edge's side refuses, a value no side. -/
theorem edge_record_bad (fs : Fields) (hw : (Ty.record fs).wf = true)
    (h : (satisfiesEdge fs && ["cove", "round", "meet"].all fs.hasKey) = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ v, conforms v (.record fs) = true ∧ accepts .edge v = false := by
  have hfw : fs.wf = true := by simpa [Ty.wf] using hw
  simp only [Bool.and_eq_false_iff] at h
  rcases h with h | h
  · rw [satisfiesEdge_eq, List.all_eq_false] at h
    obtain ⟨⟨k, t⟩, hm, hs⟩ := h
    have htw := Fields.wf_of_mem fs hfw hm
    have hbad : ∀ x, conforms x t = true → edgeField k x = false →
        ∃ v, conforms v (.record fs) = true ∧ accepts .edge v = false := fun x hx hf => by
      obtain ⟨hc, hmem⟩ := record_with fs hfw hm hx
      refine ⟨_, hc, ?_⟩
      simp only [accepts, reads, edgeSide, Bool.and_eq_false_iff, List.all_eq_false]
      exact .inl ⟨(k, x), hmem, by simpa using hf⟩
    have := Fields.sizeOf_lt_of_mem fs hm
    by_cases hme : edgeMeasure k = true
    · simp only [hme, ite_true] at hs
      obtain ⟨x, hx, hb⟩ := measure_bad t htw (by simpa using hs)
      exact hbad x hx (by simp [edgeField, hme, hb])
    · have hme' : edgeMeasure k = false := by simpa using hme
      simp only [hme, Bool.false_eq_true, ite_false] at hs
      by_cases ha : k = "angle"
      · subst ha
        simp only [beq_self_eq_true, ite_true] at hs
        obtain ⟨x, hx, hx'⟩ := ih .angle t (by simp; omega) htw (by simpa using hs)
        exact hbad x hx (by simpa [edgeField, edgeMeasure, accepts, reads, Value.isAngle] using hx')
      · by_cases hr : k = "plateau_radius"
        · subst hr
          simp only [beq_self_eq_true, ite_true, show ("plateau_radius" == "angle") = false from rfl,
            Bool.false_eq_true, ite_false] at hs
          obtain ⟨x, hx, hx'⟩ := ih .length t (by simp; omega) htw (by simpa using hs)
          exact hbad x hx (by simpa [edgeField, edgeMeasure, accepts, reads, isPx] using hx')
        · exact hbad t.sample (conforms_sample t htw) (by simp [edgeField, hme', ha, hr])
  · obtain ⟨k, hk, hno⟩ : ∃ k ∈ ["cove", "round", "meet"], fs.hasKey k = false := by
      simp only [List.all_eq_false] at h
      obtain ⟨k, hk, hno⟩ := h
      exact ⟨k, hk, by simpa using hno⟩
    refine ⟨_, conforms_sample _ hw, ?_⟩
    simp only [Ty.sample, accepts, reads, edgeSide, Bool.and_eq_false_iff, List.all_eq_false]
    right
    refine ⟨k, hk, ?_⟩
    have := Fields.sample_hasKey k fs
    rw [hno] at this
    simp only [List.any_eq_false, beq_iff_eq, Prod.forall] at this
    simpa [List.any_map, Function.comp_def] using fun x hx => this k x hx rfl

theorem Tys.sample_length : (ts : Tys) → ts.sample.length = ts.length
  | .nil => rfl
  | .cons _ ts => by simp [Tys.sample, Tys.length, Tys.sample_length ts]

/-- Of a form's type the want refuses, a call of the form's tag its reader
refuses, its arguments of their types. -/
theorem form_bad {w : Want} {forms : List String × List String} {n : String} {ts : Tys} (hw : ts.wf = true)
    (h : satisfiesForm w forms (.tagged n ts) = false) (hc : forms.2.contains n = false → tagWants w n = none)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ vs, argsConform vs ts = true ∧ (tagWants w n).any (formOk n · vs) = false := by
  cases hk : tagWants w n with
  | none => exact ⟨ts.sample, args_sample ts hw, rfl⟩
  | some ws =>
    unfold satisfiesForm at h
    simp only [hk, Bool.and_eq_false_iff] at h
    have hin : forms.2.contains n = true := by
      cases hcn : forms.2.contains n
      · simp [hc hcn] at hk
      · rfl
    simp only [hin] at h
    simp only [Option.any_some]
    by_cases ha : satisfiesArgs ws ts = false
    · obtain ⟨vs, hvs, hb⟩ := args_bad ws ts hw ha ih
      exact ⟨vs, hvs, formOk_bad (tagWants_part hk) hb⟩
    · refine ⟨ts.sample, args_sample ts hw, ?_⟩
      have hl : ts.sample.length = ts.length := by simp [Tys.sample_length]
      have hne : ts.sample.isEmpty = (ts.length == 0) := by
        cases ts <;> simp [Tys.sample, Tys.length]
      simp only [Bool.not_eq_false] at ha
      simp only [ha] at h
      unfold formOk
      rw [hl, hne]
      simp at h ⊢
      intro h1 h2 h3
      exfalso
      rcases h with (h | h) | ⟨he, h'⟩
      · exact h1 h
      · omega
      · rcases h3 with h3 | ⟨h4, h5⟩
        · exact h3 he
        · exact h5 (h' h4)

/-- Of a gradient's type the want refuses, a gradient its reader refuses. -/
theorem gradient_bad {ts : Tys} (hw : ts.wf = true) (h : satisfiesGradient ts = false)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.wf = true → satisfies w t = false →
      ∃ v, conforms v t = true ∧ accepts w v = false) :
    ∃ vs, argsConform vs ts = true ∧ albedoOk.gradientArgs vs = false := by
  match ts, hw, h, ih with
  | .cons a (.cons f (.cons t .nil)), hw, h, ih =>
    simp only [Tys.wf, Bool.and_eq_true] at hw
    rw [satisfiesGradient] at h
    simp only [Bool.and_eq_false_iff] at h
    rcases h with (h | h) | h
    · obtain ⟨x, hx, hb⟩ := ih .angle a (by simp) hw.1 h
      refine ⟨[x, f.sample, t.sample], by simp [argsConform, hx, conforms_sample, hw], ?_⟩
      simp [albedoOk.gradientArgs, accepts, reads, Value.isAngle] at hb ⊢
      cases x <;> simp_all
    · obtain ⟨x, hx, hb⟩ := ih .colour f (by simp) hw.2.1 h
      refine ⟨[a.sample, x, t.sample], by simp [argsConform, hx, conforms_sample, hw], ?_⟩
      simp [albedoOk.gradientArgs, accepts, reads] at hb ⊢
      cases x <;> simp_all
    · obtain ⟨x, hx, hb⟩ := ih .colour t (by simp) hw.2.2.1 h
      refine ⟨[a.sample, f.sample, x], by simp [argsConform, hx, conforms_sample, hw], ?_⟩
      simp [albedoOk.gradientArgs, accepts, reads] at hb ⊢
      cases x <;> simp_all
  | .nil, hw, _, _ | .cons _ .nil, hw, _, _ | .cons _ (.cons _ .nil), hw, _, _
  | .cons _ (.cons _ (.cons _ (.cons _ _))), hw, _, _ =>
    exact ⟨_, args_sample _ hw, by simp [Tys.sample, albedoOk.gradientArgs]⟩

/-- A list where a pair, edges or corners are wanted, an element of which
its reader refuses, or of a length it refuses: refused. -/
theorem listed_bad {w : Want} (hl : w.isListed = true) {as : List Value}
    (h : (∃ a ∈ as, accepts w.each a = false) ∨ w.counts.contains as.length = false) :
    accepts w (.tuple as) = false := by
  cases w <;> simp [Want.isListed] at hl
  case pair =>
    simp only [accepts, reads]
    match as, h with
    | [x, y], h =>
      simp only [Bool.and_eq_false_iff]
      rcases h with ⟨a, ha, hb⟩ | h
      · simp only [List.mem_cons, List.not_mem_nil, or_false] at ha
        simp only [Want.each, accepts, reads] at hb
        rcases ha with rfl | rfl <;> simp [hb]
      · simp [Want.counts] at h
    | [], _ | [_], _ | _ :: _ :: _ :: _, _ => simp
  case edges =>
    simp only [accepts, reads, Bool.and_eq_false_iff, List.all_eq_false]
    rcases h with ⟨a, ha, hb⟩ | h
    · simp only [Want.each, accepts, reads] at hb
      exact .inl ⟨a, ha, by simpa using hb⟩
    · exact .inr (by simpa [Want.counts] using h)
  case corners =>
    simp only [accepts, reads, Bool.and_eq_false_iff, List.all_eq_false]
    rcases h with ⟨a, ha, hb⟩ | h
    · simp only [Want.each, accepts, reads] at hb
      exact .inr ⟨a, ha, by simpa using hb⟩
    · exact .inl (by simpa [Want.counts] using h)

/-- A tuple's value with `x` in the place of a member `t`, the plainest
elsewhere. -/
theorem Tys.sample_with : (ts : Tys) → ts.wf = true → {t : Ty} → t ∈ ts.toList → {x : Value} →
    conforms x t = true → ∃ vs, argsConform vs ts = true ∧ x ∈ vs
  | .nil, _, _, ht, _, _ => by simp at ht
  | .cons u us, hw, t, ht, x, hx => by
    simp only [Tys.wf, Bool.and_eq_true] at hw
    simp only [Tys.toList_cons, List.mem_cons] at ht
    rcases ht with rfl | ht
    · exact ⟨x :: us.sample, by simp [argsConform, hx, args_sample us hw.2], by simp⟩
    · obtain ⟨vs, hvs, hm⟩ := Tys.sample_with us hw.2 ht hx
      exact ⟨u.sample :: vs, by simp [argsConform, conforms_sample u hw.1, hvs], by simp [hm]⟩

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
    | carve =>
      simp only [satisfies] at h
      obtain ⟨x, hx, hb⟩ := carve_members_bad e hew h fun w t ht htw hs => by
        have : sizeOf t < sizeOf (Ty.list e) := by simp; omega
        exact no_false_alarm w t htw hs
      exact ⟨.list [x], by simp [conforms, hx], by simp [accepts, reads, maxCarves, hb]⟩
    | _ => exact ⟨.list [], by simp [conforms], by simp_all [satisfies, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf, idOk]⟩
  | tuple ts =>
    have htw : ts.wf = true := Ty.wf_tuple hw
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.wf = true → satisfies w t = false →
        ∃ v, conforms v t = true ∧ accepts w v = false := fun w t hm htw hs => by
      have := Tys.sizeOf_lt_of_mem ts hm
      exact no_false_alarm w t htw hs
    have hsample : conforms (.tuple ts.sample) (.tuple ts) = true := by simpa [conforms] using args_sample ts htw
    -- Of as many as the want holds, a value with one refused in its place;
    -- else the plainest, of the wrong length.
    have hlisted : ∀ w, w.isListed = true → listed w (.tuple ts) = false →
        ∃ v, conforms v (.tuple ts) = true ∧ accepts w v = false := fun w hl h => by
      simp only [listed, Bool.and_eq_false_iff, satisfiesAll_eq, List.all_eq_false] at h
      rcases h with hc | ⟨t, ht, hs⟩
      · exact ⟨_, hsample, listed_bad hl (.inr (by simpa [Tys.sample_length] using hc))⟩
      · obtain ⟨x, hx, ha⟩ := ih _ t ht (Tys.wf_of_mem _ htw ht) (by simpa using hs)
        obtain ⟨vs, hvs, hm⟩ := Tys.sample_with ts htw ht hx
        exact ⟨.tuple vs, by simpa [conforms] using hvs, listed_bad hl (.inl ⟨x, hm, ha⟩)⟩
    cases w
    case pair => exact hlisted .pair rfl (by simpa [satisfies] using h)
    case edges => exact hlisted .edges rfl (by simpa [satisfies] using h)
    case corners => exact hlisted .corners rfl (by simpa [satisfies] using h)
    case outline =>
      match ts, htw, ih, h with
      | .cons a (.cons f .nil), htw, ih, h =>
        simp only [Tys.wf, Bool.and_eq_true] at htw
        simp only [satisfies, Bool.and_eq_false_iff] at h
        rcases h with h | h
        · obtain ⟨x, hx, ha⟩ := ih .length a (by simp) htw.1 h
          exact ⟨.tuple [x, f.sample], by simp [conforms, argsConform, hx, conforms_sample f htw.2.1],
            by simp_all [accepts, reads]⟩
        · obtain ⟨x, hx, ha⟩ := ih .finish f (by simp) htw.2.1 h
          exact ⟨.tuple [a.sample, x], by simp [conforms, argsConform, hx, conforms_sample a htw.1],
            by simp_all [accepts, reads]⟩
      | .nil, htw, _, _ | .cons _ .nil, htw, _, _ | .cons _ (.cons _ (.cons _ _)), htw, _, _ =>
        exact ⟨.tuple (Tys.sample _), by simpa [conforms] using args_sample _ htw, by simp [accepts, reads, Tys.sample]⟩
    -- An id of a name and an index: a value of the first that names none,
    -- or of the second that is no whole number.
    case ident =>
      match ts, htw, ih, h with
      | .cons n (.cons i .nil), htw, ih, h =>
        simp only [Tys.wf, Bool.and_eq_true] at htw
        simp only [satisfies, Bool.and_eq_false_iff] at h
        rcases h with h | h
        · obtain ⟨v, hv, hb⟩ := namesOne_bad n htw.1 h
          exact ⟨.tuple [v, i.sample], by simp [conforms, argsConform, hv, conforms_sample i htw.2.1],
            by simpa [accepts, reads] using hb i.sample⟩
        · obtain ⟨x, hx, ha⟩ := ih .int i (by simp) htw.2.1 h
          exact ⟨.tuple [n.sample, x], by simp [conforms, argsConform, hx, conforms_sample n htw.1],
            by simp only [accepts, reads] at ha ⊢; cases x <;> simp [idOk] at ha ⊢⟩
      | .nil, htw, _, _ | .cons _ .nil, htw, _, _ | .cons _ (.cons _ (.cons _ _)), htw, _, _ =>
        exact ⟨.tuple (Tys.sample _), by simpa [conforms] using args_sample _ htw, by simp [accepts, reads, idOk, Tys.sample]⟩
    all_goals
      clear ih hlisted
      exact ⟨_, hsample, by
        simp_all [satisfies, numberIn, accepts, reads, edgeSide, finishReads, extentOk,
          albedoOk, isPx, dimOf, satisfiesForm, carveOne]⟩
  | num u =>
    cases u <;> cases w <;> exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, listed, numberIn, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, Ty.sample, isPx, dimOf, idOk]⟩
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
        simp only [accepts, reads, Bool.and_eq_false_iff, List.all_eq_false]
        refine .inr ⟨k, hk, ?_⟩
        rw [Fields.sampleWith_lookup k v fs hkey]
        simpa [accepts, reads] using ha
    | finish =>
      simp only [satisfies] at h
      exact finish_record_bad fs hw h fun w t ht htw hs => by
        have : sizeOf t < 1 + sizeOf fs := by simp at ht; omega
        exact no_false_alarm w t htw hs
    | edge =>
      simp only [satisfies] at h
      exact edge_record_bad fs hw h fun w t ht htw hs => by
        have : sizeOf t < 1 + sizeOf fs := by simp at ht; omega
        exact no_false_alarm w t htw hs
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
      simp_all [satisfies, listed, numberIn, accepts, reads, albedoOk, extentOk, Ty.sample, isPx, dimOf, idOk]⟩
  | tagged n ts =>
    have htw : ts.wf = true := by simpa [Ty.wf] using hw
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.wf = true → satisfies w t = false →
        ∃ v, conforms v t = true ∧ accepts w v = false := fun w t hm htw hs => by
      have := Tys.sizeOf_lt_of_mem ts hm
      exact no_false_alarm w t htw hs
    have hcall : ∀ vs, argsConform vs ts = true → conforms (.call n vs) (.tagged n ts) = true := fun vs h => by
      simp [conforms, h]
    cases w
    case motion =>
      obtain ⟨vs, hvs, hb⟩ := form_bad htw (by simpa [satisfies, motionForms] using h)
        (fun h => tagWants_motion_other (by simpa using h)) ih
      exact ⟨_, hcall vs hvs, by simpa [accepts, reads] using hb⟩
    case profile =>
      obtain ⟨vs, hvs, hb⟩ := form_bad htw (by simpa [satisfies, profileForms] using h)
        (fun h => tagWants_profile_other (by simpa using h)) ih
      exact ⟨_, hcall vs hvs, by simpa [accepts, reads] using hb⟩
    case travel =>
      obtain ⟨vs, hvs, hb⟩ := form_bad htw (by simpa [satisfies] using h)
        (fun h => tagWants_travel_other (by simpa using h)) ih
      exact ⟨_, hcall vs hvs, by simpa [accepts, reads] using hb⟩
    case albedo =>
      by_cases hl : n = "linear"
      · subst hl
        obtain ⟨vs, hvs, hb⟩ := gradient_bad htw (by simpa [satisfies] using h) ih
        exact ⟨_, hcall vs hvs, by simpa [accepts, reads, albedoOk] using hb⟩
      · exact ⟨_, conforms_sample _ hw, by simp [accepts, reads, albedoOk, Ty.sample, hl]⟩
    case extent =>
      -- `own` of one argument that is no length is `own` of a value that
      -- is none; of any other number of arguments, or another name, the
      -- plainest value is refused.
      by_cases hn : n = "own"
      · subst hn
        cases ts with
        | nil => exact ⟨_, conforms_sample _ hw, by simp [accepts, reads, extentOk, Ty.sample, Tys.sample]⟩
        | cons a rest =>
          cases rest with
          | cons b bs => exact ⟨_, conforms_sample _ hw, by simp [accepts, reads, extentOk, Ty.sample, Tys.sample]⟩
          | nil =>
            have ha : satisfies .length a = false := by simpa [satisfies] using h
            have haw : a.wf = true := by simpa [Tys.wf] using htw
            obtain ⟨v, hv, hb⟩ := ih .length a (by simp) haw ha
            refine ⟨.call "own" [v], hcall [v] (by simp [argsConform, hv]), ?_⟩
            have hp : isPx v = false := by simpa [accepts, reads] using hb
            have : extentOk (.call "own" [v]) = false := by
              cases v with
              | num u => cases u <;> simp_all [extentOk, isPx]
              | _ => simp [extentOk]
            simpa [accepts, reads] using this
      · exact ⟨_, conforms_sample _ hw, by simp [accepts, reads, extentOk, Ty.sample, hn]⟩
    all_goals
      clear ih hcall
      exact ⟨_, conforms_sample _ hw, by
        simp_all [satisfies, listed, numberIn, accepts, reads, edgeSide, finishReads, carveOne,
          Ty.sample, isPx, dimOf, idOk]⟩
  | _ =>
    cases w <;> exact ⟨_, conforms_sample _ hw, by
      simp_all [satisfies, satisfiesStr, listed, numberIn, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne, Ty.sample, isPx, dimOf, Want.takesWord, idOk, motionForms, profileForms, satisfiesForm]⟩
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

end Fairlight
