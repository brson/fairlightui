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

/-- A finish's field's want, any where a finish has no such field, which
`satisfies` refuses. -/
def finishWantOr (k : String) : Want := (finishWant k).getD .colour

/-- An edge's field's want, as sure goes: a measure is a dimension's, an
`angle` an angle's and a `plateau_radius` a length's. -/
def edgeWant (k : String) : Want := if edgeMeasure k then .dim else if k == "angle" then .angle else .length

/-- A carve's field's want, as sure goes; a field a carve has not is refused
by `satisfies`, so which want it is given is nothing. -/
def carveWantOr (k : String) : Want := (carveWant k).getD .length

/-- Whether `satisfies w` is sure of a type: whether the type says all
the reader asks. It is not of an unknown or a number of unknown unit, which
it lets through where any of their values would do; nor of some word, but
where an id is, which every word names; nor of a string where its text is
matched against a setting's words; nor of a list where a carve is, whose
length no type says. A form, a gradient, and a finish's, an edge's or a
carve's record are sure where each argument's or field's type is of its
place's want, the record naming each field once; an edges record where each
edge's type is; a list of known length where each element's type is of its
place's want. -/
def Ty.sure (w : Want) : Ty → Bool
  | .unknown | .num .unknown => false
  | .word => w == .ident
  -- A number with no unit could be whole, or not.
  | .num (.known .none) => w != .int
  | .str => !w.isOneOf
  | .list _ => w != .carve
  | .tuple ts =>
    if w.isListed then ts.sure w.each
    else if w == .outline then ts.sureWith [.length, .finish]
    else if w == .ident then ts.sureWith [.ident, .int]
    else w != .carve
  | .record fs =>
    if w == .finish then decide (fs.toList.map Prod.fst).Nodup && fs.sureBy finishWantOr
    else if w == .edge then decide (fs.toList.map Prod.fst).Nodup && fs.sureBy edgeWant
    else if w == .carve then decide (fs.toList.map Prod.fst).Nodup && fs.sureBy carveWantOr
    else fs.sure
  | .tagged g ts =>
    if w == .motion || w == .profile || w == .travel then ts.sureWith ((tagWants w g).getD [])
    else if w == .albedo then ts.sureWith [.angle, .colour, .colour]
    else if w == .extent then ts.sureWith [.length]
    else true
  | .either ts => ts.sure w
  | _ => true

def Tys.sure (w : Want) : Tys → Bool
  | .nil => true
  | .cons t ts => t.sure w && ts.sure w

/-- Each argument's type sure of its place's want. -/
def Tys.sureWith : List Want → Tys → Bool
  | w :: ws, .cons t ts => t.sure w && Tys.sureWith ws ts
  | _, _ => true

/-- Each field's type sure of the want `f` gives its name. -/
def Fields.sureBy (f : String → Want) : Fields → Bool
  | .nil => true
  | .cons k t fs => t.sure (f k) && Fields.sureBy f fs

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
    (hf : ∀ k t x, (k, t) ∈ fs.toList → conforms x t = true → isPx x = true) :
    accepts .edges (.record xs) = true := by
  simp only [isEdges, Bool.and_eq_true, beq_iff_eq, List.all_eq_true] at he
  simp only [accepts, reads, Bool.and_eq_true, beq_iff_eq, List.all_eq_true]
  refine ⟨⟨by omega, fun n hn => key_of_exact ha (he.2 n hn)⟩, fun n hn => ?_⟩
  obtain ⟨u, hu⟩ := Fields.lookup_of_hasKey fs (he.2 n hn)
  have := allConform_lookup xs n u fs ha hu
  cases hx : xs.lookup n with
  | none => simp [hx] at this
  | some x =>
    simp only [hx, Option.any_some] at this
    simpa using hf n u x (Fields.mem_of_lookup fs hu) this

/-! ## A record of an exact type, a form's arguments -/

/-- Of a list as long as a list with no duplicates it contains: it has no
duplicates either, and is contained in it. -/
theorem cover {L K : List String} (hK : K.Nodup) (hl : L.length ≤ K.length) (hsub : K ⊆ L) :
    L.Nodup ∧ L ⊆ K := by
  have hne : ∀ a ∈ L, a ∉ K → False := fun a ha hk => by
    have hsub' : K ⊆ L.erase a := fun x hx => by
      have hxa : x ≠ a := fun h => hk (h ▸ hx)
      exact (List.mem_erase_of_ne hxa).2 (hsub hx)
    have := hK.length_le_of_subset hsub'
    rw [List.length_erase_of_mem ha] at this
    have := List.length_pos_of_mem ha
    omega
  refine ⟨?_, fun a ha => Classical.byContradiction fun hk => hne a ha hk⟩
  rw [List.nodup_iff_count]
  intro a
  refine Classical.byContradiction fun h => ?_
  have h2 : 2 ≤ L.count a := by omega
  have ha : a ∈ L := List.count_pos_iff.1 (by omega)
  have hsub' : K ⊆ L.erase a := fun x hx => by
    by_cases hxa : x = a
    · subst hxa
      rw [← List.count_pos_iff, List.count_erase_self]
      omega
    · exact (List.mem_erase_of_ne hxa).2 (hsub hx)
  have := hK.length_le_of_subset hsub'
  rw [List.length_erase_of_mem ha] at this
  have := List.length_pos_of_mem ha
  omega

/-- A record value of a record type naming each field once: each of its
fields is one of the type's, once, and of that field's type. -/
theorem exact_entries {xs : List (String × Value)} {fs : Fields} (hn : (fs.toList.map Prod.fst).Nodup)
    (hl : xs.length = fs.length) (ha : allConform xs fs = true) :
    ∀ p ∈ xs, ∃ t, (p.1, t) ∈ fs.toList ∧ conforms p.2 t = true := by
  have hsub : fs.toList.map Prod.fst ⊆ xs.map Prod.fst := fun k hk => by
    obtain ⟨⟨k', u⟩, hm, rfl⟩ := List.mem_map.1 hk
    have hkey : fs.hasKey k' = true := by
      rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨_, hm, by simp⟩
    obtain ⟨p, hp, he⟩ := List.any_eq_true.1 (key_of_exact ha hkey)
    exact List.mem_map.2 ⟨p, hp, by simpa using he⟩
  obtain ⟨hxn, hxs⟩ := cover hn (by simp [hl, Fields.length_eq]) hsub
  intro p hp
  obtain ⟨⟨k, t⟩, hm, hk⟩ := List.mem_map.1 (hxs (List.mem_map.2 ⟨p, hp, rfl⟩))
  simp only at hk
  subst hk
  have hfl : fs.lookup p.1 = some t := by
    rw [Fields.lookup_eq]; exact lookup_of_mem _ hn _ hm
  have hxl := allConform_lookup xs p.1 t fs ha hfl
  rw [lookup_of_mem xs hxn p hp] at hxl
  exact ⟨t, hm, by simpa using hxl⟩

theorem Fields.sureBy_of_mem {f : String → Want} {k : String} {t : Ty} : (fs : Fields) → fs.sureBy f = true →
    (k, t) ∈ fs.toList → t.sure (f k) = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hs, hm => by
    simp only [Fields.sureBy, Bool.and_eq_true] at hs
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hs.1
    · exact Fields.sureBy_of_mem us hs.2 hm

theorem part_ne {w : Want} (h : w.part = true) : w ≠ .int ∧ w ≠ .carve := by
  cases w <;> simp_all [Want.part]

/-- A part's want is no pair, edges, corners nor outline. -/
theorem part_unlisted {w : Want} (h : w.part = true) : (w.isListed || w == .outline) = false := by
  cases w <;> simp_all [Want.part, Want.isListed]

/-- A list where a pair, edges or corners are wanted, each element of which
its reader takes, of a length it takes: read. -/
theorem listed_good {w : Want} (hl : w.isListed = true) {as : List Value}
    (h : ∀ a ∈ as, accepts w.each a = true) (hc : w.counts.contains as.length = true) :
    accepts w (.tuple as) = true := by
  cases w <;> simp [Want.isListed] at hl
  case pair =>
    match as, h, hc with
    | [x, y], h, _ =>
      have hx := h x (by simp)
      have hy := h y (by simp)
      simp only [Want.each, accepts, reads] at hx hy
      simp [accepts, reads, hx, hy]
    | [], _, hc | [_], _, hc | _ :: _ :: _ :: _, _, hc => simp [Want.counts] at hc
  case edges =>
    simp only [accepts, reads, Bool.and_eq_true, List.all_eq_true]
    refine ⟨fun a ha => by simpa [Want.each, accepts, reads] using h a ha, by simpa [Want.counts] using hc⟩
  case corners =>
    simp only [accepts, reads, Bool.and_eq_true, List.all_eq_true, beq_iff_eq]
    refine ⟨by simpa [Want.counts] using hc, fun a ha => by simpa [Want.each, accepts, reads] using h a ha⟩

/-- An edge's measure, of a type it satisfies and is sure of, is read as
one. -/
theorem measure_sound : (t : Ty) → satisfiesMeasure t = true → t.sure .dim = true → ∀ x, conforms x t = true →
    x.isMeasure = true
  | .either ts, hs, hu, x, hx => by
    rw [satisfiesMeasure] at hs
    rw [conforms, anyConforms_eq, List.any_eq_true] at hx
    obtain ⟨m, hm, hx⟩ := hx
    have := Tys.sizeOf_lt_of_mem ts hm
    have hms : satisfiesMeasure m = true := measure_all ts hs m hm
    exact measure_sound m hms (Tys.sure_of_mem ts (by simpa [Ty.sure] using hu) hm) x hx
  | .num (.known u), hs, _, x, hx => by
    have h' : numberIn [.px, .pct] (.num (.known u)) = true := by simpa [satisfiesMeasure] using hs
    cases x with
    | num u' => cases u <;> cases u' <;> simp_all [numberIn, conforms, Value.isMeasure]
    | int => cases u <;> simp_all [numberIn, conforms]
    | _ => simp [conforms] at hx
  | .num .unknown, _, hu, _, _ | .unknown, _, hu, _, _ | .word, _, hu, _, _ => by simp [Ty.sure] at hu
  | .int, hs, _, _, _ | .str, hs, _, _, _ | .bool, hs, _, _, _ | .colour, hs, _, _, _ | .finish, hs, _, _, _
  | .list _, hs, _, _, _ | .tuple _, hs, _, _, _ | .record _, hs, _, _, _ | .ident _, hs, _, _, _
  | .tagged _ _, hs, _, _, _ | .material, hs, _, _, _ | .lit _, hs, _, _, _ => by
    simp [satisfiesMeasure, numberIn] at hs
termination_by t => sizeOf t
decreasing_by simp_wf; omega
where
  measure_all : (ts : Tys) → satisfiesMeasureAll ts = true → ∀ m ∈ ts.toList, satisfiesMeasure m = true
    | .nil, _, m, hm => by simp at hm
    | .cons t ts, h, m, hm => by
      rw [satisfiesMeasureAll] at h
      simp only [Bool.and_eq_true] at h
      simp only [Tys.toList_cons, List.mem_cons] at hm
      rcases hm with rfl | hm
      · exact h.1
      · exact measure_all ts h.2 m hm

/-- A form's arguments, each of a type its place's want lets through and
is sure of, are read by their wants. -/
theorem args_good : (ws : List Want) → (ts : Tys) → (vs : List Value) → argsConform vs ts = true →
    satisfiesArgs ws ts = true → ts.sureWith ws = true →
    (∀ (w : Want) (t : Ty), t ∈ ts.toList → t.sure w = true → satisfies w t = true →
      ∀ x, conforms x t = true → accepts w x = true) →
    ∀ p ∈ vs.zip ws, accepts p.2 p.1 = true
  | w :: ws, .cons t ts, v :: vs, hc, hs, hu, ih => by
    simp only [argsConform, Bool.and_eq_true] at hc
    rw [satisfiesArgs] at hs
    simp only [Bool.and_eq_true] at hs
    simp only [Tys.sureWith, Bool.and_eq_true] at hu
    intro p hp
    simp only [List.zip_cons_cons, List.mem_cons] at hp
    rcases hp with rfl | hp
    · exact ih w t (by simp) hu.1 hs.1 v hc.1
    · exact args_good ws ts vs hc.2 hs.2 hu.2 (fun w u hm => ih w u (by simp [hm])) p hp
  | [], _, _, _, _, _, _ => by simp
  | _ :: _, _, [], _, _, _, _ => by simp
  | _ :: _, .nil, _ :: _, hc, _, _, _ => by simp [argsConform] at hc

/-- A form of a type a form's want lets through and is sure of: read. -/
theorem form_good {w : Want} {forms : List String × List String} {n : String} {ts : Tys} {vs : List Value}
    (hs : satisfiesForm w forms (.tagged n ts) = true) (hu : ts.sureWith ((tagWants w n).getD []) = true)
    (hsome : forms.2.contains n = true → ∃ ws, tagWants w n = some ws) (hc : argsConform vs ts = true)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.sure w = true → satisfies w t = true →
      ∀ x, conforms x t = true → accepts w x = true) :
    (tagWants w n).any (formOk n · vs) = true := by
  unfold satisfiesForm at hs
  simp only [Bool.and_eq_true] at hs
  obtain ⟨ws, hk⟩ := hsome hs.1
  have hs2 := hs.2
  simp only [hk, Bool.and_eq_true] at hs2 hu
  obtain ⟨⟨⟨hne, hle⟩, hedge⟩, hargs⟩ := hs2
  have hl := argsConform_length vs ts hc
  have hgood := args_good ws ts vs hc hargs (by simpa using hu) ih
  rw [hk, Option.any_some]
  unfold formOk
  simp only [Bool.and_eq_true, hl]
  refine ⟨⟨⟨?_, hle⟩, hedge⟩, ?_⟩
  · cases vs with
    | nil => simp [← hl] at hne
    | cons => rfl
  · rw [List.all_eq_true]
    rintro ⟨x, aw⟩ hm
    have := hgood _ hm
    rw [accepts_part (tagWants_part hk aw (List.of_mem_zip hm).2)] at this
    exact this

/-- A gradient of a type an albedo lets through and is sure of: read. -/
theorem gradient_good {ts : Tys} {vs : List Value} (hs : satisfiesGradient ts = true)
    (hu : ts.sureWith [.angle, .colour, .colour] = true) (hc : argsConform vs ts = true)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.sure w = true → satisfies w t = true →
      ∀ x, conforms x t = true → accepts w x = true) :
    albedoOk.gradientArgs vs = true := by
  rcases ts with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [satisfiesGradient] at hs
  rcases vs with _ | ⟨x, _ | ⟨y, _ | ⟨z, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [argsConform] at hc
  simp only [Tys.sureWith, Bool.and_eq_true] at hu
  have hx := ih .angle a (by simp) hu.1 hs.1.1 x hc.1
  have hy := ih .colour f (by simp) hu.2.1 hs.1.2 y hc.2.1
  have hz := ih .colour t (by simp) hu.2.2.1 hs.2 z hc.2.2
  simp only [accepts, reads] at hx hy hz
  simp only [albedoOk.gradientArgs, Bool.and_eq_true]
  refine ⟨⟨?_, hy⟩, hz⟩
  cases x <;> simp_all [Value.isAngle]

/-- **`satisfies` is sound where it is sure.** Of a type it lets through and
is sure of, the reader takes every value. -/
theorem Tys.allNameOne_mem {t : Ty} : (ts : Tys) → Tys.allNameOne ts = true → t ∈ ts.toList → t.namesOne = true
  | .nil, _, hm => by simp at hm
  | .cons u us, h, hm => by
    simp only [Tys.allNameOne, Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact h.1
    · exact Tys.allNameOne_mem us h.2 hm

/-- Of a type that names an id and is sure of it, a value names one. -/
theorem names_sound : (n : Ty) → n.namesOne = true → n.sure .ident = true → (a : Value) → conforms a n = true →
    (a matches .name _ | .str _) = true
  | .either ts, hn, hu, a, hc => by
    rw [conforms, anyConforms_eq, List.any_eq_true] at hc
    obtain ⟨m, hm, hc⟩ := hc
    have := Tys.sizeOf_lt_of_mem ts hm
    exact names_sound m (Tys.allNameOne_mem ts (by simpa [Ty.namesOne] using hn) hm)
      (Tys.sure_of_mem ts (by simpa [Ty.sure] using hu) hm) a hc
  | .ident _, _, _, a, hc | .str, _, _, a, hc | .lit _, _, _, a, hc | .word, _, _, a, hc => by
    cases a <;> simp_all [conforms]
  | .unknown, _, hu, _, _ => by simp [Ty.sure] at hu
  | .num _, hn, _, _, _ | .int, hn, _, _, _ | .bool, hn, _, _, _ | .colour, hn, _, _, _ | .finish, hn, _, _, _
  | .list _, hn, _, _, _ | .tuple _, hn, _, _, _ | .record _, hn, _, _, _
  | .tagged _ _, hn, _, _, _ | .material, hn, _, _, _ => by simp [Ty.namesOne] at hn
termination_by n => sizeOf n
decreasing_by all_goals (simp_wf; omega)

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
    have ih : ∀ (w : Want) (t : Ty), (∃ k, (k, t) ∈ fs.toList) → t.sure w = true → satisfies w t = true →
        ∀ x, conforms x t = true → accepts w x = true := fun w t ⟨k, hm⟩ hu hs x hx => by
      have := Fields.sizeOf_lt_of_mem fs hm
      exact satisfies_sound w t hu hs x hx
    cases w
    -- A carve's record: each field read as its want reads it, and a `by`.
    case carve =>
      simp only [Ty.sure, show (Want.carve == Want.finish) = false from rfl,
        show (Want.carve == Want.edge) = false from rfl, show (Want.carve == Want.carve) = true from rfl,
        Bool.false_eq_true, ite_false, ite_true, Bool.and_eq_true, decide_eq_true_eq] at hu
      simp only [satisfies, Bool.and_eq_true, satisfiesCarve_eq, List.all_eq_true] at hs
      simp only [accepts, reads, carveOne, Bool.and_eq_true, List.all_eq_true]
      refine ⟨fun p hp => ?_, key_of_exact hc.2 hs.1⟩
      obtain ⟨t, hm, hct⟩ := exact_entries hu.1 hc.1 hc.2 p hp
      have hsk := hs.2 _ hm
      have hut := Fields.sureBy_of_mem fs hu.2 hm
      cases hk : carveWant p.1 with
      | none => simp [hk] at hsk
      | some cw =>
        simp only [hk] at hsk
        simp only [carveWantOr, hk, Option.getD_some] at hut
        have := ih cw t ⟨_, hm⟩ hut hsk p.2 hct
        have hpr : accepts cw p.2 = partReads cw p.2 := by
          unfold carveWant at hk
          repeat' split at hk
          all_goals first | (cases hk; rfl) | simp at hk
        simpa [carveField, hk, ← hpr] using this
    case finish =>
      simp only [Ty.sure, show (Want.finish == Want.finish) = true from rfl, ite_true, Bool.and_eq_true,
        decide_eq_true_eq] at hu
      simp only [satisfies, satisfiesFinish_eq, List.all_eq_true] at hs
      simp only [accepts, reads, finishReads, List.all_eq_true]
      intro p hp
      obtain ⟨t, hm, hct⟩ := exact_entries hu.1 hc.1 hc.2 p hp
      have hsk := hs _ hm
      cases hk : finishWant p.1 with
      | none => simp [hk] at hsk
      | some fw =>
        simp only [hk] at hsk
        have hut := Fields.sureBy_of_mem fs hu.2 hm
        simp only [finishWantOr, hk, Option.getD_some] at hut
        have := ih fw t ⟨_, hm⟩ hut hsk p.2 hct
        rw [accepts_part (finishWant_part hk)] at this
        simpa [finishField, hk] using this
    case edge =>
      simp only [Ty.sure, show (Want.edge == Want.finish) = false from rfl,
        show (Want.edge == Want.edge) = true from rfl, Bool.false_eq_true, ite_false, ite_true, Bool.and_eq_true,
        decide_eq_true_eq] at hu
      simp only [satisfies, Bool.and_eq_true, satisfiesEdge_eq, List.all_eq_true] at hs
      simp only [accepts, reads, edgeSide, Bool.and_eq_true, List.all_eq_true]
      refine ⟨?_, fun k hk => key_of_exact hc.2 (hs.2 k hk)⟩
      intro p hp
      obtain ⟨t, hm, hct⟩ := exact_entries hu.1 hc.1 hc.2 p hp
      have hsk := hs.1 _ hm
      have hut := Fields.sureBy_of_mem fs hu.2 hm
      by_cases hme : edgeMeasure p.1 = true
      · simp only [hme, ite_true] at hsk
        simp only [edgeWant, hme, ite_true] at hut
        simpa [edgeField, hme] using measure_sound t hsk hut p.2 hct
      · simp only [hme, Bool.false_eq_true, ite_false] at hsk
        simp only [edgeWant, hme, Bool.false_eq_true, ite_false] at hut
        by_cases ha : p.1 = "angle"
        · simp only [ha, beq_self_eq_true, ite_true] at hsk hut
          have := ih .angle t ⟨_, hm⟩ hut hsk p.2 hct
          simpa [edgeField, edgeMeasure, hme, ha, accepts, reads, Value.isAngle] using this
        · by_cases hr : p.1 = "plateau_radius"
          · simp only [hr, beq_self_eq_true, ite_true, show ("plateau_radius" == "angle") = false from rfl,
              Bool.false_eq_true, ite_false] at hsk hut
            have := ih .length t ⟨_, hm⟩ hut hsk p.2 hct
            simpa [edgeField, edgeMeasure, hme, hr, accepts, reads] using this
          · simp [ha, hr] at hsk
    all_goals simp only [satisfies, numberIn, listed, satisfiesForm, Bool.false_eq_true, reduceCtorEq,
      Bool.or_false, beq_iff_eq] at hs
    simp only [Bool.and_eq_true, satisfiesFields_eq, List.all_eq_true] at hs
    refine accepts_edges_record hs.1 hc.1 hc.2 fun k t x hm hx => ?_
    have := Fields.sizeOf_lt_of_mem fs hm
    have := satisfies_sound .length t (Fields.sure_of_mem fs (by simpa [Ty.sure] using hu) hm) (hs.2 _ hm) x hx
    simpa [accepts, reads] using this
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    cases w <;> simp_all [Ty.sure, satisfiesForm, satisfies, numberIn, listed, accepts, reads]
  | tuple ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    rename_i xs
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.sure w = true → satisfies w t = true →
        ∀ x, conforms x t = true → accepts w x = true := fun w t hm hu hs x hx => by
      have := Tys.sizeOf_lt_of_mem ts hm
      exact satisfies_sound w t hu hs x hx
    have hlisted : ∀ w, w.isListed = true → (Ty.tuple ts).sure w = true → listed w (.tuple ts) = true →
        accepts w (.tuple xs) = true := fun w hl hu hs => by
      simp only [listed, Bool.and_eq_true, satisfiesAll_eq, List.all_eq_true] at hs
      simp only [Ty.sure, hl, ite_true] at hu
      refine listed_good hl (fun x hx => ?_) (by rw [argsConform_length xs ts hc]; exact hs.1)
      obtain ⟨t, ht, hct⟩ := argsConform_mem xs ts hc x hx
      exact ih _ t ht (Tys.sure_of_mem ts hu ht) (hs.2 t ht) x hct
    cases w
    case pair => exact hlisted .pair rfl hu (by simpa [satisfies] using hs)
    case edges => exact hlisted .edges rfl hu (by simpa [satisfies] using hs)
    case corners => exact hlisted .corners rfl hu (by simpa [satisfies] using hs)
    case outline =>
      rcases ts with _ | ⟨a, _ | ⟨f, _ | ⟨_, _⟩⟩⟩ <;> simp [satisfies] at hs
      rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨_, _⟩⟩⟩ <;> simp [argsConform] at hc
      simp only [Ty.sure, Want.isListed, Bool.false_eq_true, ite_false, beq_self_eq_true, ite_true,
        Tys.sureWith, Bool.and_eq_true] at hu
      have hx := ih .length a (by simp) hu.1 hs.1 x hc.1
      have hy := ih .finish f (by simp) hu.2.1 hs.2 y hc.2
      simp_all [accepts, reads]
    case carve => simp [Ty.sure, Want.isListed] at hu
    -- An id: a first of a type sure to name one, and a whole number.
    case ident =>
      rcases ts with _ | ⟨a, _ | ⟨b, _ | ⟨_, _⟩⟩⟩ <;> simp [satisfies] at hs
      rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨_, _⟩⟩⟩ <;> simp [argsConform] at hc
      simp [Ty.sure, Want.isListed, Tys.sureWith] at hu
      have hy := ih .int b (by simp) hu.2 hs.2 y hc.2
      have hx := names_sound a hs.1 hu.1 x hc.1
      simp only [accepts, reads] at hy ⊢
      cases x <;> simp at hx <;> cases y <;> simp_all [idOk]
    all_goals
      clear ih hlisted
      simp_all [satisfies, satisfiesForm, numberIn]
  | num u =>
    cases u with
    | unknown => simp [Ty.sure] at hu
    | known u =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hc
      · rename_i u'
        cases u <;> cases u' <;> simp at hc <;>
          cases w <;> simp_all [satisfies, satisfiesForm, numberIn, listed, accepts, reads, extentOk, isPx, dimOf,
            Ty.sure]
      · simp only [beq_iff_eq] at hc; subst hc
        cases w <;> simp_all [satisfies, satisfiesForm, numberIn, listed, accepts, reads]
  | tagged n ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc
    rename_i g vs
    simp only [Bool.and_eq_true, beq_iff_eq] at hc
    obtain ⟨rfl, hc⟩ := hc
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.sure w = true → satisfies w t = true →
        ∀ x, conforms x t = true → accepts w x = true := fun w t hm hu hs x hx => by
      have := Tys.sizeOf_lt_of_mem ts hm
      exact satisfies_sound w t hu hs x hx
    cases w
    case motion =>
      simp only [satisfies] at hs
      have := form_good hs (by simpa [Ty.sure] using hu) (fun h => by
        simp only [motionForms, List.contains_cons, List.contains_nil, Bool.or_false, beq_iff_eq] at h
        subst h; exact ⟨_, rfl⟩) hc ih
      simpa [accepts, reads] using this
    case profile =>
      simp only [satisfies] at hs
      have := form_good hs (by simpa [Ty.sure] using hu) (fun h => by
        simp only [profileForms, List.contains_cons, List.contains_nil, Bool.or_false, Bool.or_eq_true,
          beq_iff_eq] at h
        rcases h with rfl | rfl | rfl | rfl | rfl <;> exact ⟨_, rfl⟩) hc ih
      simpa [accepts, reads] using this
    case travel =>
      simp only [satisfies] at hs
      have := form_good hs (by simpa [Ty.sure] using hu) (fun h => by
        simp only [List.contains_cons, List.contains_nil, Bool.or_false, Bool.or_eq_true, beq_iff_eq] at h
        rcases h with rfl | rfl <;> exact ⟨_, rfl⟩) hc ih
      simpa [accepts, reads] using this
    case albedo =>
      simp only [satisfies, Bool.and_eq_true, beq_iff_eq] at hs
      obtain ⟨rfl, hs⟩ := hs
      have := gradient_good hs (by simpa [Ty.sure] using hu) hc ih
      simpa [accepts, reads, albedoOk] using this
    -- `own` of one length, which is `own` less one.
    case extent =>
      by_cases hg : g = "own"
      case neg => simp [satisfies, hg, numberIn] at hs
      subst hg
      rcases ts with _ | ⟨a, _ | ⟨b, bs⟩⟩ <;> simp [satisfies, numberIn] at hs
      rcases vs with _ | ⟨x, _ | ⟨y, ys⟩⟩ <;> simp [argsConform] at hc
      have hx := ih .length a (by simp) (by simpa [Ty.sure, Tys.sureWith] using hu) hs x hc
      simp only [accepts, reads] at hx ⊢
      cases x with
      | num u => cases u <;> simp_all [extentOk, isPx]
      | _ => simp [isPx] at hx
    all_goals
      clear ih
      simp_all [Ty.sure, satisfies, numberIn, listed
        ]
  | _ =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hc <;>
      cases w <;> simp_all [Ty.sure, Want.isOneOf, satisfiesForm, motionForms, profileForms, satisfies, satisfiesStr,
        numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk,
        dimOf, idOk]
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
  | .tuple ts => ts.simple
  | .record fs => decide (fs.toList.map Prod.fst).Nodup && fs.simple
  | .tagged _ ts => ts.simple
  | _ => true

def Tys.simple : Tys → Bool
  | .nil => true
  | .cons t ts => t.simple && ts.simple

def Fields.simple : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.simple && fs.simple

end

theorem Tys.simple_of_mem {t : Ty} : (ts : Tys) → ts.simple = true → t ∈ ts.toList → t.simple = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hs, hm => by
    simp only [Tys.simple, Bool.and_eq_true] at hs
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hs.1
    · exact Tys.simple_of_mem us hs.2 hm

theorem Fields.simple_of_mem {k : String} {t : Ty} : (fs : Fields) → fs.simple = true → (k, t) ∈ fs.toList →
    t.simple = true
  | .nil, _, hm => by simp [Fields.toList] at hm
  | .cons j u us, hs, hm => by
    simp only [Fields.simple, Bool.and_eq_true] at hs
    simp only [Fields.toList, List.mem_cons, Prod.mk.injEq] at hm
    rcases hm with ⟨rfl, rfl⟩ | hm
    · exact hs.1
    · exact Fields.simple_of_mem us hs.2 hm

theorem allHold_cons (xs : List (String × Value)) (k : String) (t : Ty) (rest : Fields) :
    allConform xs (.cons k t rest) = ((xs.lookup k).any (conforms · t) && allConform xs rest) := by
  rw [allConform]; cases xs.lookup k <;> rfl

/-- A record a type holds has the field of each name the type has, held as
its type. -/
theorem allHold_lookup (xs : List (String × Value)) (k : String) (u : Ty) :
    (fb : Fields) → allConform xs fb = true → fb.lookup k = some u → (xs.lookup k).any (conforms · u) = true
  | .nil, _, hl => by simp [Fields.lookup] at hl
  | .cons j t rest, ha, hl => by
    simp only [allHold_cons, Bool.and_eq_true] at ha
    simp only [Fields.lookup] at hl
    split at hl
    · next hj =>
      simp only [beq_iff_eq] at hj
      cases hl; subst hj; exact ha.1
    · exact allHold_lookup xs k u rest ha.2 hl

/-- The field of `k` of a record a type holds, held as the type's field. -/
theorem allHold_field {xs : List (String × Value)} {fs : Fields} {k : String} {u : Ty} {x : Value}
    (ha : allConform xs fs = true) (hfl : fs.lookup k = some u) (hx : xs.lookup k = some x) : conforms x u = true := by
  simpa [hx] using allHold_lookup xs k u fs ha hfl

theorem argsHold_length : (xs : List Value) → (ts : Tys) → argsConform xs ts = true → xs.length = ts.length
  | [], .nil, _ => rfl
  | _ :: xs, .cons _ ts, h => by
    simp only [argsConform, Bool.and_eq_true] at h
    simp [Tys.length, argsHold_length xs ts h.2]
  | [], .cons _ _, h | _ :: _, .nil, h => by simp [argsConform] at h

/-- What a record a type holds conforms to of it. -/
theorem record_conforms {xs : List (String × Value)} {fs : Fields} (h : conforms (.record xs) (.record fs) = true) :
    xs.length = fs.length ∧ allConform xs fs = true := by
  simpa [conforms] using h

/-- Of a record type a carve refuses, with no union in it, every value is
no carve: the record's names are the type's, and each field is of its
type, `ih` being `satisfies_strict` of the fields. -/
theorem carve_strict (fs : Fields) (hn : (fs.toList.map Prod.fst).Nodup ∧ fs.simple = true)
    (h : (fs.hasKey "by" && satisfiesCarve fs) = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf (Ty.record fs) → t.simple = true → w ≠ .carve →
      (w.isListed || w == .outline) = false → satisfies w t = false → ∀ v, conforms v t = true → accepts w v = false)
    (xs : List (String × Value)) (hl : xs.length = fs.length) (ha : allConform xs fs = true)
    (hh : allConform xs fs = true) : carveOne (.record xs) = false := by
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
    simp only [carveOne, Bool.and_eq_false_iff]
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
    have hxl := allHold_lookup xs k t fs hh hfl
    cases hx : xs.lookup k with
    | none => simp [hx] at hxl
    | some x =>
      simp only [hx, Option.any_some] at hxl
      have hmem : (k, x) ∈ xs := mem_of_lookup hx
      cases hk : carveWant k with
      | none => exact carveOne_bad hmem (by simp [carveField, hk])
      | some w =>
        simp only [hk] at hs
        have hw : w ≠ .carve ∧ (w.isListed || w == .outline) = false := by
          unfold carveWant at hk; repeat' split at hk
          all_goals first | (cases hk; simp [Want.isListed]) | simp at hk
        have := Fields.sizeOf_lt_of_mem fs hm
        have ha' := ih w t (by simp; omega) (Fields.simple_of_mem fs hn.2 hm) hw.1 hw.2 (by simpa using hs) x hxl
        exact carveOne_bad hmem (by rw [carveField_accepts hk]; exact ha')

/-- Of a list's element type a carve's list refuses, with no union in it,
every value is no carve. -/
theorem carve_value_strict (e : Ty) (he : e.simple = true) (h : carveMembers e = false)
    (ih : ∀ (w : Want) (t : Ty), sizeOf t < sizeOf e → t.simple = true → w ≠ .carve →
      (w.isListed || w == .outline) = false → satisfies w t = false → ∀ v, conforms v t = true → accepts w v = false)
    (x : Value) (hx : conforms x e = true) : carveOne x = false := by
  cases e with
  | record fs =>
    rw [carveMembers] at h
    cases x with
    | record xs =>
      have hc := record_conforms hx
      simp only [conforms, Bool.and_eq_true] at hx
      simp only [Ty.simple, Bool.and_eq_true, decide_eq_true_eq] at he
      exact carve_strict fs he h ih xs hc.1 hc.2 hx.2
    | _ => simp [conforms] at hx
  | either _ => simp [Ty.simple] at he
  | unknown => simp [carveMembers] at h
  | num u => cases u <;> cases x <;> simp_all [conforms, carveOne]
  | _ => cases x <;> simp_all [conforms, carveOne]

/-- Of a simple type an edge's measure is not, no value is a measure. -/
theorem measure_strict (t : Ty) (hn : t.simple = true) (hs : satisfiesMeasure t = false) (x : Value)
    (hx : conforms x t = true) : x.isMeasure = false := by
  cases t with
  | either _ => simp [Ty.simple] at hn
  | unknown => simp [satisfiesMeasure] at hs
  | num u =>
    have h' : numberIn [.px, .pct] (.num u) = false := by simpa [satisfiesMeasure] using hs
    cases u with
    | unknown => simp [numberIn] at h'
    | known u =>
      cases x with
      | num u' => cases u <;> cases u' <;> simp_all [numberIn, conforms, Value.isMeasure]
      | int => simp [Value.isMeasure]
      | _ => simp [conforms] at hx
  | _ => cases x <;> simp_all [conforms, Value.isMeasure]

/-- A form's arguments, one of a simple type its place's want refuses: that
argument is refused by its want. -/
theorem args_strict : (ws : List Want) → (ts : Tys) → (vs : List Value) → argsConform vs ts = true →
    satisfiesArgs ws ts = false → ts.simple = true →
    (∀ (w : Want) (t : Ty), t ∈ ts.toList → t.simple = true → w ∈ ws → satisfies w t = false →
      ∀ x, conforms x t = true → accepts w x = false) →
    ∃ p ∈ vs.zip ws, accepts p.2 p.1 = false
  | w :: ws, .cons t ts, v :: vs, hc, hs, hn, ih => by
    simp only [argsConform, Bool.and_eq_true] at hc
    rw [satisfiesArgs] at hs
    simp only [Bool.and_eq_false_iff] at hs
    simp only [Tys.simple, Bool.and_eq_true] at hn
    rcases hs with hs | hs
    · exact ⟨(v, w), by simp, ih w t (by simp) hn.1 (by simp) hs v hc.1⟩
    · obtain ⟨p, hp, ha⟩ := args_strict ws ts vs hc.2 hs hn.2 fun w u hm hun hw => ih w u (by simp [hm]) hun (by simp [hw])
      exact ⟨p, by simp [hp], ha⟩
  | [], _, _, _, hs, _, _ => by simp [satisfiesArgs] at hs
  | _ :: _, .nil, _, _, hs, _, _ => by simp [satisfiesArgs] at hs
  | _ :: _, .cons _ _, [], hc, _, _, _ => by simp [argsConform] at hc

/-- Of a simple record type a finish refuses, every value: refused. -/
theorem finish_strict (fs : Fields) (hn : (fs.toList.map Prod.fst).Nodup ∧ fs.simple = true)
    (hs : satisfiesFinish fs = false)
    (ih : ∀ (w : Want) (t : Ty), (∃ k, (k, t) ∈ fs.toList) → t.simple = true → w.part = true →
      satisfies w t = false → ∀ x, conforms x t = true → accepts w x = false)
    (xs : List (String × Value)) (ha : allConform xs fs = true) : accepts .finish (.record xs) = false := by
  rw [satisfiesFinish_eq, List.all_eq_false] at hs
  obtain ⟨⟨k, t⟩, hm, hsk⟩ := hs
  have hfl : fs.lookup k = some t := by
    rw [Fields.lookup_eq]; exact lookup_of_mem _ hn.1 _ hm
  have hxl := allHold_lookup xs k t fs ha hfl
  cases hx : xs.lookup k with
  | none => simp [hx] at hxl
  | some x =>
    simp only [hx, Option.any_some] at hxl
    have hmem : (k, x) ∈ xs := by
      obtain ⟨l₁, l₂, he, _⟩ := List.lookup_eq_some_iff.1 hx
      rw [he]; simp
    simp only [accepts, reads, finishReads, List.all_eq_false]
    refine ⟨_, hmem, ?_⟩
    cases hk : finishWant k with
    | none => simp [finishField, hk]
    | some fw =>
      simp only [hk] at hsk
      have := ih fw t ⟨k, hm⟩ (Fields.simple_of_mem fs hn.2 hm) (finishWant_part hk) (by simpa using hsk) x hxl
      rw [accepts_part (finishWant_part hk)] at this
      simp [finishField, hk, this]

/-- Of a simple record type an edge's side refuses, every value: refused. -/
theorem edge_strict (fs : Fields) (hn : (fs.toList.map Prod.fst).Nodup ∧ fs.simple = true)
    (hs : (satisfiesEdge fs && ["cove", "round", "meet"].all fs.hasKey) = false)
    (ih : ∀ (w : Want) (t : Ty), (∃ k, (k, t) ∈ fs.toList) → t.simple = true → w.part = true →
      satisfies w t = false → ∀ x, conforms x t = true → accepts w x = false)
    (xs : List (String × Value)) (hl : xs.length = fs.length) (ha : allConform xs fs = true)
    (hh : allConform xs fs = true) : accepts .edge (.record xs) = false := by
  simp only [accepts, reads, edgeSide, Bool.and_eq_false_iff, List.all_eq_false]
  simp only [Bool.and_eq_false_iff] at hs
  rcases hs with hs | hs
  · rw [satisfiesEdge_eq, List.all_eq_false] at hs
    obtain ⟨⟨k, t⟩, hm, hsk⟩ := hs
    have hfl : fs.lookup k = some t := by
      rw [Fields.lookup_eq]; exact lookup_of_mem _ hn.1 _ hm
    cases hx : xs.lookup k with
    | none => simpa [hx] using allHold_lookup xs k t fs hh hfl
    | some x =>
      have hxl := allHold_field hh hfl hx
      have hmem : (k, x) ∈ xs := by
        obtain ⟨l₁, l₂, he, _⟩ := List.lookup_eq_some_iff.1 hx
        rw [he]; simp
      refine .inl ⟨_, hmem, ?_⟩
      have htn := Fields.simple_of_mem fs hn.2 hm
      by_cases hme : edgeMeasure k = true
      · simp only [hme, ite_true] at hsk
        simp [edgeField, hme, measure_strict t htn (by simpa using hsk) x (hxl)]
      · simp only [hme, Bool.false_eq_true, ite_false] at hsk
        by_cases hka : k = "angle"
        · subst hka
          simp only [beq_self_eq_true, ite_true] at hsk
          have := ih .angle t ⟨_, hm⟩ htn rfl (by simpa using hsk) x hxl
          simp only [accepts, reads] at this
          cases x <;> simp_all [edgeField, edgeMeasure, Value.isAngle]
        · by_cases hkr : k = "plateau_radius"
          · subst hkr
            simp only [beq_self_eq_true, ite_true, show ("plateau_radius" == "angle") = false from rfl,
              Bool.false_eq_true, ite_false] at hsk
            have := ih .length t ⟨_, hm⟩ htn rfl (by simpa using hsk) x hxl
            simp only [accepts, reads] at this
            simp [edgeField, edgeMeasure, this]
          · simp [edgeField, hme, hka, hkr]
  · simp only [List.all_eq_false] at hs
    obtain ⟨k, hk, hno⟩ := hs
    right
    refine ⟨k, hk, ?_⟩
    have hl' : fs.lookup k = none := by
      cases h' : fs.lookup k with
      | none => rfl
      | some u =>
        have h1 : fs.hasKey k = true := by
          rw [Fields.hasKey_eq, List.any_eq_true]; exact ⟨_, Fields.mem_of_lookup fs h', by simp⟩
        simp [h1] at hno
    have hx := lookup_none_of_exact hn.1 hl ha hl'
    have hno' : ∀ p ∈ xs, p.1 ≠ k := fun p hp hk' => by
      have := List.lookup_eq_none_iff.1 hx p hp
      simp_all
    simpa [List.any_map, Function.comp_def, List.any_eq_false] using fun x hx => hno' (k, x) hx rfl

/-- Of a simple form's type its want refuses, every call: refused. -/
theorem form_strict {w : Want} {forms : List String × List String} {n : String} {ts : Tys} {vs : List Value}
    (hs : satisfiesForm w forms (.tagged n ts) = false) (hn : ts.simple = true)
    (hnone : forms.2.contains n = false → tagWants w n = none) (hc : argsConform vs ts = true)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.simple = true → w.part = true → satisfies w t = false →
      ∀ x, conforms x t = true → accepts w x = false) :
    (tagWants w n).any (formOk n · vs) = false := by
  cases hk : tagWants w n with
  | none => rfl
  | some ws =>
    unfold satisfiesForm at hs
    simp only [hk, Bool.and_eq_false_iff] at hs
    have hin : forms.2.contains n = true := by
      cases hcn : forms.2.contains n
      · simp [hnone hcn] at hk
      · rfl
    simp only [hin] at hs
    simp only [Option.any_some]
    by_cases ha : satisfiesArgs ws ts = false
    · obtain ⟨p, hp, hb⟩ := args_strict ws ts vs hc ha hn fun w t hm htn hw hst x hx =>
        ih w t hm htn (tagWants_part hk w hw) hst x hx
      exact formOk_bad (tagWants_part hk) ⟨p, hp, hb⟩
    · have hl := argsHold_length vs ts hc
      simp only [Bool.not_eq_false] at ha
      simp only [ha] at hs
      unfold formOk
      simp only [hl]
      have hne : vs.isEmpty = (ts.length == 0) := by
        cases vs <;> simp at hl ⊢ <;> omega
      rw [hne]
      simp at hs ⊢
      intro h1 h2 h3
      exfalso
      rcases hs with (h | h) | ⟨he, h'⟩
      · exact h1 h
      · omega
      · rcases h3 with h3 | ⟨h4, h5⟩
        · exact h3 he
        · exact h5 (h' h4)

/-- Of a simple gradient's type an albedo refuses, every gradient: refused. -/
theorem gradient_strict {ts : Tys} {vs : List Value} (hs : satisfiesGradient ts = false) (hn : ts.simple = true)
    (hc : argsConform vs ts = true)
    (ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.simple = true → w.part = true → satisfies w t = false →
      ∀ x, conforms x t = true → accepts w x = false) :
    albedoOk.gradientArgs vs = false := by
  have hl := argsHold_length vs ts hc
  rcases ts with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | ⟨_, _⟩⟩⟩⟩
  all_goals try (rcases vs with _ | ⟨x, _ | ⟨y, _ | ⟨z, _ | ⟨_, _⟩⟩⟩⟩ <;> simp_all [Tys.length, albedoOk.gradientArgs]; done)
  rcases vs with _ | ⟨x, _ | ⟨y, _ | ⟨z, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [argsConform] at hc
  rw [satisfiesGradient] at hs
  simp only [Tys.simple, Bool.and_eq_true] at hn
  simp only [Bool.and_eq_false_iff] at hs
  simp only [albedoOk.gradientArgs, Bool.and_eq_false_iff]
  rcases hs with (h | h) | h
  · have := ih .angle a (by simp) hn.1 rfl h x hc.1
    simp only [accepts, reads] at this
    left; left
    cases x <;> simp_all [Value.isAngle]
  · have := ih .colour f (by simp) hn.2.1 rfl h y hc.2.1
    simp only [accepts, reads] at this
    left; right; simpa using this
  · have := ih .colour t (by simp) hn.2.2.1 rfl h z hc.2.2
    simp only [accepts, reads] at this
    right; simpa using this

/-- Of a simple type that names no id, a value held as it names none. -/
theorem names_strict {n : Ty} (hn : n.simple = true) (h : n.namesOne = false) {a : Value}
    (ha : conforms a n = true) : (a matches .name _ | .str _) = false := by
  cases n with
  | either _ => simp [Ty.simple] at hn
  | ident _ | word | str | lit _ | unknown => simp [Ty.namesOne] at h
  | num u => cases u <;> cases a <;> simp [conforms] at ha ⊢
  | _ => cases a <;> simp [conforms] at ha ⊢

/-- **`satisfies` refuses no value it need not.** Of a type with no union
in it that it refuses, the reader refuses every value a binding of the type
holds. -/
theorem satisfies_strict (w : Want) (t : Ty) (hn : t.simple = true)
    (hs : satisfies w t = false) (v : Value) (hh : conforms v t = true) (hne : w = .carve → v ≠ .list []) :
    accepts w v = false := by
  cases t with
  | either ts => simp [Ty.simple] at hn
  | record fs =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hh
    rename_i xs
    have hc := record_conforms (show conforms (.record xs) (.record fs) = true by simpa [conforms] using hh)
    simp only [Bool.and_eq_true, beq_iff_eq] at hh
    simp only [Ty.simple, Bool.and_eq_true, decide_eq_true_eq] at hn
    cases w
    case edges =>
      simp only [accepts, reads, Bool.and_eq_false_iff, List.all_eq_false,
        ]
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
        have hxl := allHold_lookup xs k u fs hh.2 hfl
        cases hx : xs.lookup k with
        | none => simp [hx] at hxl
        | some x =>
          simp only [hx, Option.any_some] at hxl
          have := Fields.sizeOf_lt_of_mem fs hm
          have ha := satisfies_strict .length u (Fields.simple_of_mem fs hn.2 hm)
            (by simpa using hsu) x hxl (by simp)
          refine .inr ⟨k, edge_of_isEdges he hm, ?_⟩
          simpa [hx, accepts, reads] using ha
    case finish =>
      simp only [satisfies] at hs
      exact finish_strict fs ⟨hn.1, hn.2⟩ hs (fun w t ⟨k, hm⟩ htn hw hst x hx => by
        have := Fields.sizeOf_lt_of_mem fs hm
        exact satisfies_strict w t htn hst x hx (fun h => absurd h (part_ne hw).2)) xs hh.2
    case edge =>
      simp only [satisfies] at hs
      exact edge_strict fs ⟨hn.1, hn.2⟩ hs (fun w t ⟨k, hm⟩ htn hw hst x hx => by
        have := Fields.sizeOf_lt_of_mem fs hm
        exact satisfies_strict w t htn hst x hx (fun h => absurd h (part_ne hw).2)) xs hc.1 hc.2 hh.2
    case carve =>
      simp only [satisfies] at hs
      simp only [accepts, reads]
      exact carve_strict fs ⟨hn.1, hn.2⟩ hs (fun w t hlt ht hwc hwl hst v hv => by
        have : sizeOf t < 1 + sizeOf fs := by simp at hlt; omega
        exact satisfies_strict w t ht hst v hv (fun h => absurd h hwc)) xs hc.1 hc.2 hh.2
    all_goals simp [accepts, reads, albedoOk, extentOk, isPx, dimOf, idOk]
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hh
    rename_i xs
    simp only [List.all_eq_true] at hh
    have he : e.simple = true := by simpa [Ty.simple] using hn
    cases w
    case list => simp [satisfies] at hs
    case pair | edges | corners | outline => simp only [accepts, reads]
    case carve =>
      simp only [satisfies] at hs
      match xs, hh, hne rfl with
      | [], _, h => exact absurd rfl h
      | a :: rest, hh, _ =>
        have hb := carve_value_strict e he hs (fun w t hlt ht hwc hwl hst v hv => by
          have : sizeOf t < 1 + sizeOf e := by omega
          exact satisfies_strict w t ht hst v hv (fun h => absurd h hwc)) a (hh a (by simp))
        simp [accepts, reads, hb]
    all_goals simp [accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf, idOk]
  | tuple ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hh
    rename_i xs
    have hts : ts.simple = true := by simpa [Ty.simple] using hn
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → w ≠ .carve →
        satisfies w t = false → ∀ x, conforms x t = true → accepts w x = false :=
      fun w t hm hwc hst x hx => by
        have := Tys.sizeOf_lt_of_mem ts hm
        exact satisfies_strict w t (Tys.simple_of_mem ts hts hm) hst x hx (fun h => absurd h hwc)
    have hlisted : ∀ w, w.isListed = true → listed w (.tuple ts) = false → accepts w (.tuple xs) = false :=
      fun w hwl hs => by
        simp only [listed, Bool.and_eq_false_iff, satisfiesAll_eq, List.all_eq_false] at hs
        rcases hs with hcnt | ⟨t, ht, hst⟩
        · exact listed_bad hwl (.inr (by rw [argsHold_length xs ts hh]; exact hcnt))
        · obtain ⟨i, hi⟩ := List.mem_iff_getElem?.1 ht
          obtain ⟨x, hx, hxc⟩ := argsHold_get? xs ts hh hi
          have hwe : w.each = .dim ∨ w.each = .length := by cases w <;> simp [Want.each]
          exact listed_bad hwl (.inl ⟨x, List.mem_of_getElem? hx,
            ih w.each t ht (by rcases hwe with h | h <;> simp [h]) (by simpa using hst) x hxc⟩)
    cases w
    case pair => exact hlisted .pair rfl (by simpa [satisfies] using hs)
    case edges => exact hlisted .edges rfl (by simpa [satisfies] using hs)
    case corners => exact hlisted .corners rfl (by simpa [satisfies] using hs)
    case outline =>
      rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨_, _⟩⟩⟩
      all_goals try (simp [accepts, reads]; done)
      rcases ts with _ | ⟨a, _ | ⟨f, _ | ⟨_, _⟩⟩⟩ <;> simp [argsConform] at hh
      simp only [satisfies, Bool.and_eq_false_iff] at hs
      rcases hs with h | h
      · have := ih .length a (by simp) (by simp) h x hh.1
        simp_all [accepts, reads]
      · have := ih .finish f (by simp) (by simp) h y hh.2
        simp_all [accepts, reads]
    -- An id: a first that names none, or a second that is no whole number.
    case ident =>
      rcases xs with _ | ⟨x, _ | ⟨y, _ | ⟨_, _⟩⟩⟩
      all_goals try (simp [accepts, reads, idOk]; done)
      rcases ts with _ | ⟨a, _ | ⟨b, _ | ⟨_, _⟩⟩⟩ <;> simp [argsConform] at hh
      simp only [satisfies, Bool.and_eq_false_iff] at hs
      simp only [accepts, reads]
      rcases hs with h | h
      · have := names_strict (Tys.simple_of_mem _ hts (by simp)) h hh.1
        cases x <;> simp_all [idOk]
      · have := ih .int b (by simp) (by simp) h y hh.2
        simp only [accepts, reads] at this
        cases y <;> simp_all [idOk]
    case carve => simp only [accepts, reads, carveOne]
    all_goals
      clear ih hlisted
      simp_all [satisfies, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, isPx, dimOf]
  | num u =>
    cases u with
    | unknown =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hh <;>
        cases w <;> simp_all [satisfies, satisfiesForm, numberIn, listed, accepts, reads, albedoOk, edgeSide,
          finishReads, carveOne, idOk]
    | known u =>
      cases v <;> simp only [conforms, Bool.false_eq_true] at hh
      · rename_i u'
        cases u <;> cases u' <;> simp at hh <;>
          cases w <;> simp_all [satisfies, satisfiesForm, numberIn, listed, accepts, reads, albedoOk, edgeSide,
            finishReads, extentOk, carveOne, isPx, dimOf, idOk]
      · cases u <;> simp at hh <;>
          cases w <;> simp_all [satisfies, satisfiesForm, numberIn, listed, accepts, reads, albedoOk, edgeSide,
            finishReads, extentOk, carveOne, isPx, dimOf, idOk]
  | tagged n ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hh
    rename_i g vs
    simp only [Bool.and_eq_true, beq_iff_eq] at hh
    obtain ⟨rfl, hc⟩ := hh
    have hts : ts.simple = true := by simpa [Ty.simple] using hn
    have ih : ∀ (w : Want) (t : Ty), t ∈ ts.toList → t.simple = true → w.part = true → satisfies w t = false →
        ∀ x, conforms x t = true → accepts w x = false := fun w t hm htn hw hst x hx => by
      have := Tys.sizeOf_lt_of_mem ts hm
      exact satisfies_strict w t htn hst x hx (fun h => absurd h (part_ne hw).2)
    cases w
    case motion =>
      simp only [satisfies] at hs
      have := form_strict hs hts (fun h => tagWants_motion_other (by simpa [motionForms] using h)) hc ih
      simpa [accepts, reads] using this
    case profile =>
      simp only [satisfies] at hs
      have := form_strict hs hts (fun h => tagWants_profile_other (by simpa [profileForms] using h)) hc ih
      simpa [accepts, reads] using this
    case travel =>
      simp only [satisfies] at hs
      have := form_strict hs hts (fun h => tagWants_travel_other (by simpa using h)) hc ih
      simpa [accepts, reads] using this
    case albedo =>
      simp only [satisfies, Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq] at hs
      by_cases hl : g = "linear"
      · subst hl
        have := gradient_strict (by simpa using hs) hts hc ih
        simpa [accepts, reads, albedoOk] using this
      · simp [accepts, reads, albedoOk, hl]
    -- `own` of anything but one length is no `own` less a length.
    case extent =>
      by_cases hg : g = "own"
      case neg => simp [accepts, reads, extentOk, hg]
      subst hg
      rcases vs with _ | ⟨x, _ | ⟨y, ys⟩⟩
      all_goals try (simp [accepts, reads, extentOk]; done)
      rcases ts with _ | ⟨a, _ | ⟨b, bs⟩⟩ <;> simp [argsConform] at hc
      have ha : satisfies .length a = false := by simpa [satisfies] using hs
      have := ih .length a (by simp) (Tys.simple_of_mem _ hts (by simp)) (by simp [Want.part]) ha x hc
      simp only [accepts, reads] at this ⊢
      cases x with
      | num u => cases u <;> simp_all [extentOk, isPx]
      | _ => simp [extentOk]
    all_goals
      clear ih
      simp_all [satisfies, numberIn, listed, accepts, reads,
        edgeSide, finishReads, carveOne, isPx, dimOf, idOk]
  | _ =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at hh <;>
      cases w <;> simp_all [Ty.simple, satisfiesForm, motionForms, profileForms, satisfies, satisfiesStr,
        numberIn, listed, accepts, reads, albedoOk, edgeSide, finishReads, extentOk, carveOne,
        Want.takesWord, isPx, dimOf, idOk]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-! ## At a property -/

/-- **T1 at a property.** Where the check pass says nothing of a plain
expression and is sure of its type at the property, every run is read by
the property's reader, or is refused for a magnitude. -/
theorem prop_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (e : Expr) (hp : e.plain tys = true) (h2 : (synth tys e).2 = false) (w : Want)
    (hu : (synth tys e).1.sure w = true) (hs : satisfies w (synth tys e).1 = true) :
    ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v = true := by
  intro o ho
  rcases expr_sound tys vals henv htys e hp h2 o ho with h | ⟨v, rfl, hc⟩
  · exact .inl h
  · exact .inr ⟨v, rfl, satisfies_sound w _ hu hs v (hc)⟩

/-- **T2 at a property.** Where the check pass says something of a plain
expression, or of its type at the property, some run is refused, or makes
a value the property's reader refuses. -/
theorem prop_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true) (w : Want)
    (hn : (synth tys e).1.simple = true)
    (h : (synth tys e).2 = true ∨ satisfies w (synth tys e).1 = false) :
    .refused ∈ evalAll vals e ∨ ∃ v, .ok v ∈ evalAll vals e ∧ accepts w v = false := by
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_eq_true, false_or] at h
    obtain ⟨v, hv, hh, hvf⟩ := expr_faithful tys vals henv htys hfull e hp h2
    exact .inr ⟨v, hv, satisfies_strict w _ hn h v hh (fun _ hv => by subst hv; cases hvf with
      | list hne _ => exact hne rfl
      | other h => simp [Value.isCompound] at h)⟩
  · exact .inl (expr_no_false_alarm tys vals henv htys hfull e hp h2)

end Fairlight
