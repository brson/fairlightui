import Fairlight.Held
import Fairlight.Proofs.NoFalseAlarm

/-!
# What a binding holds

`holds` is `conforms` but that a whole number is no bare number:

- what a binding holds, an expression may make (`holds_conforms`);
- of a value with no whole number in it, the two agree (`conforms_holds`);
- of every value of a type, `heldAs` makes one a binding of it holds
  (`heldAs_holds`), given the type names each record's fields once and has
  a member in each union: so a slot or a prop takes whatever its type lets
  through, as it holds it.
-/

namespace Fairlight

theorem mem_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    (k, x) ∈ fs := by
  obtain ⟨l₁, l₂, rfl, _⟩ := List.lookup_eq_some_iff.1 h
  simp

theorem key_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    k ∈ fs.map Prod.fst :=
  List.mem_map.2 ⟨(k, x), mem_of_lookup h, rfl⟩

@[simp] theorem Value.holdsInt_list (xs : List Value) : (Value.list xs).holdsInt = xs.any Value.holdsInt := by
  rw [Value.holdsInt]; simp

@[simp] theorem Value.holdsInt_tuple (xs : List Value) : (Value.tuple xs).holdsInt = xs.any Value.holdsInt := by
  rw [Value.holdsInt]; simp

@[simp] theorem Value.holdsInt_record (fs : List (String × Value)) :
    (Value.record fs).holdsInt = fs.any (·.2.holdsInt) := by
  rw [Value.holdsInt, Bool.eq_iff_iff]
  simp

@[simp] theorem Value.holdsInt_call (n : String) (xs : List Value) :
    (Value.call n xs).holdsInt = xs.any Value.holdsInt := by
  rw [Value.holdsInt]; simp

theorem anyHolds_eq (v : Value) : (ts : Tys) → anyHolds v ts = ts.toList.any (holds v)
  | .nil => by simp [anyHolds]
  | .cons t ts => by simp [anyHolds, anyHolds_eq v ts]

theorem allHold_eq (fs : List (String × Value)) : (wanted : Fields) →
    allHold fs wanted = wanted.toList.all fun p => (fs.lookup p.1).any (holds · p.2)
  | .nil => by simp [allHold, Fields.toList]
  | .cons k t rest => by
    simp only [allHold, allHold_eq fs rest, Fields.toList, List.all_cons]
    cases fs.lookup k <;> simp

theorem argsConform_of_argsHold : (ts : Tys) → (∀ t ∈ ts.toList, ∀ x, holds x t = true → conforms x t = true) →
    (xs : List Value) → argsHold xs ts = true → argsConform xs ts = true
  | .nil, _, xs, h => by cases xs <;> simp_all [argsHold, argsConform]
  | .cons _ _, _, [], h => by simp [argsHold] at h
  | .cons t ts, ih, x :: xs, h => by
    simp only [argsHold, argsConform, Bool.and_eq_true] at h ⊢
    exact ⟨ih t (by simp) x h.1, argsConform_of_argsHold ts (fun u hu => ih u (by simp [hu])) xs h.2⟩

theorem argsHold_of_argsConform : (ts : Tys) → (∀ x, x.holdsInt = false → ∀ t ∈ ts.toList, conforms x t = true →
    holds x t = true) → (xs : List Value) → xs.any Value.holdsInt = false → argsConform xs ts = true →
      argsHold xs ts = true
  | .nil, _, xs, _, h => by cases xs <;> simp_all [argsHold, argsConform]
  | .cons _ _, _, [], _, h => by simp [argsConform] at h
  | .cons t ts, hn, x :: xs, hi, h => by
    simp only [argsHold, argsConform, Bool.and_eq_true, List.any_cons, Bool.or_eq_false_iff] at h hi ⊢
    exact ⟨hn x hi.1 t (by simp) h.1, argsHold_of_argsConform ts (fun y hy u hu => hn y hy u (by simp [hu])) xs hi.2 h.2⟩

theorem argsHold_heldAs : (ts : Tys) → (∀ t ∈ ts.toList, ∀ x, conforms x t = true → holds (heldAs x t) t = true) →
    (xs : List Value) → argsConform xs ts = true → argsHold (heldAsArgs xs ts) ts = true
  | .nil, _, xs, h => by cases xs <;> simp_all [argsHold, argsConform, heldAsArgs]
  | .cons _ _, _, [], h => by simp [argsConform] at h
  | .cons t ts, ih, x :: xs, h => by
    simp only [argsHold, argsConform, heldAsArgs, Bool.and_eq_true] at h ⊢
    exact ⟨ih t (by simp) x h.1, argsHold_heldAs ts (fun u hu => ih u (by simp [hu])) xs h.2⟩

/-- What a binding holds, an expression may make. -/
theorem holds_conforms (v : Value) (t : Ty) (h : holds v t = true) : conforms v t = true := by
  cases t with
  | either ts =>
    rw [holds, anyHolds_eq, List.any_eq_true] at h
    obtain ⟨m, hm, h⟩ := h
    have := Tys.sizeOf_lt_of_mem ts hm
    rw [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, holds_conforms v m h⟩
  | list e =>
    cases v <;> simp only [holds, Bool.false_eq_true] at h
    simp only [conforms, List.all_eq_true] at h ⊢
    exact fun x hx => holds_conforms x e (h x hx)
  | record wanted =>
    cases v <;> simp only [holds, Bool.false_eq_true] at h
    rename_i fs
    simp only [conforms, Bool.and_eq_true, allHold_eq, allConform_eq, List.all_eq_true] at h ⊢
    refine ⟨h.1, fun ⟨k, u⟩ hp => ?_⟩
    have := Fields.sizeOf_lt_of_mem wanted hp
    have h2 := h.2 _ hp
    cases hl : fs.lookup k with
    | none => simp [hl] at h2
    | some x =>
      simp only [hl, Option.any_some] at h2 ⊢
      exact holds_conforms x u h2
  | tagged g ts =>
    cases v <;> simp only [holds, Bool.false_eq_true] at h
    simp only [conforms, Bool.and_eq_true] at h ⊢
    exact ⟨h.1, argsConform_of_argsHold ts (fun t ht x hx => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact holds_conforms x t hx) _ h.2⟩
  | tuple ts =>
    cases v <;> simp only [holds, Bool.false_eq_true] at h
    simp only [conforms]
    exact argsConform_of_argsHold ts (fun t ht x hx => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact holds_conforms x t hx) _ h
  | num u => cases u <;> cases v <;> simp_all [holds, conforms]
  | _ => cases v <;> simp_all [holds, conforms]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-- Of a value with no whole number in it, `holds` is `conforms`. -/
theorem conforms_holds (v : Value) (t : Ty) (hn : v.holdsInt = false) (h : conforms v t = true) :
    holds v t = true := by
  cases t with
  | either ts =>
    rw [conforms, anyConforms_eq, List.any_eq_true] at h
    obtain ⟨m, hm, h⟩ := h
    have := Tys.sizeOf_lt_of_mem ts hm
    rw [holds, anyHolds_eq, List.any_eq_true]
    exact ⟨m, hm, conforms_holds v m hn h⟩
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    simp only [holds, List.all_eq_true] at h ⊢
    simp only [Value.holdsInt_list, List.any_eq_false, Bool.not_eq_true] at hn
    exact fun x hx => conforms_holds x e (hn x hx) (h x hx)
  | record wanted =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    rename_i fs
    simp only [holds, Bool.and_eq_true, allHold_eq, allConform_eq, List.all_eq_true] at h ⊢
    simp only [Value.holdsInt_record, List.any_eq_false, Bool.not_eq_true] at hn
    refine ⟨h.1, fun ⟨k, u⟩ hp => ?_⟩
    have := Fields.sizeOf_lt_of_mem wanted hp
    have h2 := h.2 _ hp
    cases hl : fs.lookup k with
    | none => simp [hl] at h2
    | some x =>
      simp only [hl, Option.any_some] at h2 ⊢
      exact conforms_holds x u (hn _ (mem_of_lookup hl)) h2
  | tagged g ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    simp only [holds, Bool.and_eq_true] at h ⊢
    simp only [Value.holdsInt_call] at hn
    exact ⟨h.1, argsHold_of_argsConform ts (fun x hx t ht hc => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact conforms_holds x t hx hc) _ hn h.2⟩
  | tuple ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    simp only [holds]
    simp only [Value.holdsInt_tuple] at hn
    exact argsHold_of_argsConform ts (fun x hx t ht hc => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact conforms_holds x t hx hc) _ (by simpa using hn) h
  | num u => cases u <;> cases v <;> simp_all [holds, conforms, Value.holdsInt]
  | _ => cases v <;> simp_all [holds, conforms]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

theorem heldAsAny_holds (v : Value) (whole : Ty) : (ts : Tys) → (∃ m ∈ ts.toList, holds (heldAs v m) whole = true) →
    ∃ w, heldAsAny v ts whole = some w ∧ holds w whole = true
  | .nil, ⟨_, hm, _⟩ => by simp at hm
  | .cons m ms, ⟨u, hu, h⟩ => by
    rw [heldAsAny]
    split
    · exact ⟨_, rfl, ‹_›⟩
    · simp only [Tys.toList_cons, List.mem_cons] at hu
      rcases hu with rfl | hu
      · contradiction
      · exact heldAsAny_holds v whole ms ⟨u, hu, h⟩

theorem lookup_map_with (g : String → Value → Value) (k : String) : (fs : List (String × Value)) →
    (fs.map fun p => (p.1, g p.1 p.2)).lookup k = (fs.lookup k).map (g k)
  | [] => rfl
  | (j, x) :: fs => by
    by_cases h : k = j
    · subst h; simp
    · have h' : (k == j) = false := beq_false_of_ne h
      simp [List.lookup_cons, h', lookup_map_with g k fs]

theorem heldAsField_of_lookup (x : Value) (k : String) : (wanted : Fields) → (u : Ty) → wanted.lookup k = some u →
    heldAsField x k wanted = heldAs x u
  | .nil, _, h => by simp [Fields.lookup] at h
  | .cons j t rest, u, h => by
    rw [heldAsField]
    simp only [Fields.lookup] at h
    split at h
    · simp_all
    · simp_all [heldAsField_of_lookup x k rest u h]

/-- **A binding takes every value of its type**, as it holds it. -/
theorem heldAs_holds (v : Value) (t : Ty) (hw : t.wf = true) (h : conforms v t = true) :
    holds (heldAs v t) t = true := by
  cases hi : v.holdsInt
  · rw [heldAs.eq_def]; simp only [hi, Bool.not_false, ite_true]; exact conforms_holds v t hi h
  cases t with
  | either ts =>
    rw [heldAs.eq_def]; simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false]
    split
    · rename_i hs; rw [holds]; exact hs
    · rw [conforms, anyConforms_eq, List.any_eq_true] at h
      obtain ⟨m, hm, hc⟩ := h
      have hmw : m.wf = true := by
        cases ts with
        | nil => simp at hm
        | cons u us => exact Tys.wf_of_mem _ (by simpa [Ty.wf] using hw) hm
      have := Tys.sizeOf_lt_of_mem ts hm
      have hh := heldAs_holds v m hmw hc
      obtain ⟨w, hw', hw''⟩ := heldAsAny_holds v (.either ts) ts
        ⟨m, hm, by rw [holds, anyHolds_eq, List.any_eq_true]; exact ⟨m, hm, hh⟩⟩
      simp [hw', hw'']
  | list e =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    rename_i xs
    rw [heldAs.eq_def]; simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false]
    simp only [holds, List.all_eq_true, List.mem_map, forall_exists_index, and_imp, forall_apply_eq_imp_iff₂]
    simp only [List.all_eq_true] at h
    exact fun x hx => heldAs_holds x e (by simpa [Ty.wf] using hw) (h x hx)
  | record wanted =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    rename_i fs
    have hfw : wanted.wf = true := by simpa [Ty.wf] using hw
    have hn := Fields.nodup_of_wf wanted hfw
    rw [heldAs.eq_def]; simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false]
    simp only [Bool.and_eq_true, beq_iff_eq, allConform_eq, List.all_eq_true] at h
    simp only [holds, Bool.and_eq_true, beq_iff_eq, List.length_map, allHold_eq, List.all_eq_true,
      lookup_map_with (fun k x => heldAsField x k wanted)]
    refine ⟨h.1, fun ⟨k, u⟩ hp => ?_⟩
    have := Fields.sizeOf_lt_of_mem wanted hp
    have h2 := h.2 _ hp
    have hl : wanted.lookup k = some u := by rw [Fields.lookup_eq]; exact lookup_of_mem _ hn _ hp
    cases hx : fs.lookup k with
    | none => simp [hx] at h2
    | some x =>
      simp only [hx, Option.any_some, Option.map_some] at h2 ⊢
      rw [heldAsField_of_lookup x k wanted u hl]
      exact heldAs_holds x u (Fields.wf_of_mem wanted hfw hp) h2
  | tagged g ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    rename_i f xs
    simp only [Bool.and_eq_true, beq_iff_eq] at h
    obtain ⟨rfl, h⟩ := h
    rw [heldAs.eq_def]; simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false, beq_self_eq_true,
      argsConform_length xs ts h, Bool.true_and, ite_true]
    simp only [holds, beq_self_eq_true, Bool.true_and]
    have htw : ts.wf = true := by simpa [Ty.wf] using hw
    exact argsHold_heldAs ts (fun t ht x hx => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact heldAs_holds x t (Tys.wf_of_mem ts htw ht) hx) xs h
  | tuple ts =>
    cases v <;> simp only [conforms, Bool.false_eq_true] at h
    rename_i xs
    rw [heldAs.eq_def]; simp only [hi, Bool.not_true, Bool.false_eq_true, ite_false,
      argsConform_length xs ts h, beq_self_eq_true, ite_true]
    simp only [holds]
    have htw : ts.wf = true := Ty.wf_tuple hw
    exact argsHold_heldAs ts (fun t ht x hx => by
      have := Tys.sizeOf_lt_of_mem ts ht
      exact heldAs_holds x t (Tys.wf_of_mem ts htw ht) hx) xs h
  | num u => cases u <;> cases v <;> simp_all [heldAs, holds, conforms, Unit.sameQuantity]
  | _ => cases v <;> simp_all [heldAs, holds, conforms]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)


/-! ## What holding a value changes -/

theorem heldAsArgs_map_widened : (xs : List Value) → (ts : Tys) → xs.length = ts.length →
    (∀ x ∈ xs, ∀ t, (heldAs x t).widened = x.widened) →
    (heldAsArgs xs ts).map Value.widened = xs.map Value.widened
  | [], .nil, _, _ => by simp [heldAsArgs]
  | x :: xs, .cons t ts, hl, h => by
    simp only [heldAsArgs, List.map_cons, h x List.mem_cons_self t, List.cons.injEq, true_and]
    exact heldAsArgs_map_widened xs ts (by simpa [Tys.length] using hl) (fun y hy => h y (List.mem_cons_of_mem _ hy))
  | [], .cons _ _, hl, _ | _ :: _, .nil, hl, _ => by simp [Tys.length] at hl

theorem heldAsAny_eq (v : Value) (whole : Ty) : (ts : Tys) → ∀ w, heldAsAny v ts whole = some w →
    ∃ m ∈ ts.toList, w = heldAs v m
  | .nil, _, h => by simp [heldAsAny] at h
  | .cons m ms, w, h => by
    rw [heldAsAny] at h
    split at h
    · cases h; exact ⟨m, by simp, rfl⟩
    · obtain ⟨u, hu, rfl⟩ := heldAsAny_eq v whole ms w h
      exact ⟨u, by simp [hu], rfl⟩

theorem heldAsField_eq (x : Value) (k : String) : (wanted : Fields) → heldAsField x k wanted = x ∨
    ∃ u, heldAsField x k wanted = heldAs x u
  | .nil => .inl rfl
  | .cons j u rest => by
    rw [heldAsField]
    split
    · exact .inr ⟨u, rfl⟩
    · exact heldAsField_eq x k rest

/-- **Holding a value only makes whole numbers bare**: widened, it is the
value it was. -/
theorem heldAs_widened (v : Value) (t : Ty) : (heldAs v t).widened = v.widened := by
  rw [heldAs.eq_def]
  split
  · rfl
  · split
    · simp
    · simp
    · split
      · rfl
      · cases h : heldAsAny v _ _ with
        | none => rfl
        | some w =>
          obtain ⟨m, hm, rfl⟩ := heldAsAny_eq v _ _ w h
          have := Tys.sizeOf_lt_of_mem _ hm
          simpa using heldAs_widened v m
    · rename_i xs e _
      simp only [Value.widened_list, List.map_map, Value.list.injEq]
      apply List.map_congr_left
      intro x hx
      have := List.sizeOf_lt_of_mem hx
      exact heldAs_widened x e
    · rename_i xs ts _
      split
      · rename_i hl
        simp only [Value.widened_tuple, Value.tuple.injEq]
        exact heldAsArgs_map_widened xs ts (by simpa using hl) fun x hx u => by
          have := List.sizeOf_lt_of_mem hx
          exact heldAs_widened x u
      · rfl
    · rename_i fs wanted _
      simp only [Value.widened_record, List.map_map, Value.record.injEq]
      apply List.map_congr_left
      intro p hp
      have := List.sizeOf_lt_of_mem hp
      simp only [Function.comp_apply, Prod.mk.injEq, true_and]
      rcases heldAsField_eq p.2 p.1 wanted with h | ⟨u, h⟩ <;> rw [h]
      have : sizeOf p.2 < sizeOf p := by cases p; simp; omega
      exact heldAs_widened p.2 u
    · rename_i f xs g ts _
      split
      · rename_i hl
        simp only [Bool.and_eq_true, beq_iff_eq] at hl
        simp only [Value.widened_call, Value.call.injEq, true_and]
        exact heldAsArgs_map_widened xs ts (by simpa using hl.2) fun x hx u => by
          have := List.sizeOf_lt_of_mem hx
          exact heldAs_widened x u
      · rfl
    · rfl
termination_by (sizeOf v, sizeOf t)
decreasing_by
  all_goals subst_vars
  all_goals simp_wf
  all_goals first
    | (apply Prod.Lex.left; omega)
    | (apply Prod.Lex.right; omega)
    | (apply Prod.Lex.left; simp_all; omega)
    | (apply Prod.Lex.right; simp_all; omega)

end Fairlight
