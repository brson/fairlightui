import Fairlight.Proofs.Lists

/-!
# Laws of the types

What `conforms` says of the check pass's types, and of what it does to
them:

- an unknown is silence (`satisfies_unknown`);
- widening a type keeps every value of it (`conforms_widened`);
- the join of two types has every value of either (`conforms_join_left`,
  `conforms_join_right`);
- every value is of its own type (`conforms_of`), given the names of each
  record in it are distinct.

The last is what a slot that holds the type it starts as stands on: the
host may write back what it read. It failed twice in the Rust before the
model was written, for an indexed name and for a list holding a list of
mixed elements.
-/

namespace Fairlight

theorem satisfies_unknown (w : Want) : satisfies w .unknown = true := by
  simp [satisfies]

/-- A value of a string type is a string. -/
theorem conforms_text {v : Value} (a : Ty) (ht : a.isText = true) (h : conforms v a = true) :
    ∃ s, v = .str s := by
  cases a with
  | str => cases v <;> simp_all [conforms]
  | lit _ => cases v <;> simp_all [conforms]
  | either ts =>
    simp only [Ty.isText, Tys.allText_eq, List.all_eq_true] at ht
    simp only [conforms, anyConforms_eq, List.any_eq_true] at h
    obtain ⟨m, hm, hc⟩ := h
    have := Tys.sizeOf_lt_of_mem ts hm
    exact conforms_text m (ht m hm) hc
  | _ => simp [Ty.isText] at ht
termination_by sizeOf a
decreasing_by all_goals (subst_vars; simp; omega)

/-- A value of a union of names is a name. -/
theorem conforms_idents {v : Value} (ts : Tys) (hi : ts.allIdent = true) (h : anyConforms v ts = true) :
    ∃ n, v = .name n := by
  simp only [Tys.allIdent_eq, List.all_eq_true] at hi
  simp only [anyConforms_eq, List.any_eq_true] at h
  obtain ⟨m, hm, hc⟩ := h
  have := hi m hm
  cases m <;> simp [Ty.isIdent] at this
  cases v <;> simp_all [conforms]

/-! ## The join -/

/-- A number of some unit is a number. -/
theorem conforms_unknown_of_num {v : Value} {u : UnitOf} (h : conforms v (.num u) = true) :
    conforms v (.num .unknown) = true := by
  cases v <;> cases u <;> simp_all [conforms]

/-- A whole number is a number. -/
theorem conforms_unknown_of_int {v : Value} (h : conforms v .int = true) :
    conforms v (.num .unknown) = true := by
  cases v <;> simp_all [conforms]

/-- A whole number is a bare one. -/
theorem conforms_bare_of_int {v : Value} (h : conforms v .int = true) :
    conforms v (.num (.known .none)) = true := by
  cases v <;> simp_all [conforms]

theorem conforms_union_left {v : Value} (a b : Ty) (h : conforms v a = true) :
    conforms v (.either (a.union b)) = true := by
  rw [conforms_members] at h
  simp only [List.any_eq_true] at h
  obtain ⟨m, hm, hc⟩ := h
  simp only [conforms, anyConforms_eq, List.any_eq_true, Ty.union]
  exact ⟨m, (Tys.mem_addAll m _ _).2 (.inl hm), hc⟩

theorem conforms_union_right {v : Value} (a b : Ty) (h : conforms v b = true) :
    conforms v (.either (a.union b)) = true := by
  rw [conforms_members] at h
  simp only [List.any_eq_true] at h
  obtain ⟨m, hm, hc⟩ := h
  simp only [conforms, anyConforms_eq, List.any_eq_true, Ty.union]
  exact ⟨m, (Tys.mem_addAll m _ _).2 (.inr hm), hc⟩

/-- What `join` makes of two types no rule of its own covers has every value
of either. -/
theorem conforms_join_rest {v : Value} (a b : Ty) (h : conforms v a = true ∨ conforms v b = true) :
    conforms v (a.joinRest b) = true := by
  rw [Ty.joinRest]
  split
  · next ht =>
    simp only [Bool.and_eq_true] at ht
    rcases h with h | h
    · obtain ⟨s, rfl⟩ := conforms_text a ht.1.1 h; simp [conforms]
    · obtain ⟨s, rfl⟩ := conforms_text b ht.1.2 h; simp [conforms]
  · split
    · rcases h with h | h
      · exact conforms_union_left a b h
      · exact conforms_union_right a b h
    · simp [conforms]

theorem allConform_cons (xs : List (String × Value)) (k : String) (t : Ty) (rest : Fields) :
    allConform xs (.cons k t rest) = ((xs.lookup k).any (conforms · t) && allConform xs rest) := by
  rw [allConform]; cases xs.lookup k <;> rfl

/-- A record of a type has the field of each name the type has, of its type. -/
theorem allConform_lookup (xs : List (String × Value)) (k : String) (u : Ty) :
    (fb : Fields) → allConform xs fb = true → fb.lookup k = some u → (xs.lookup k).any (conforms · u) = true
  | .nil, _, hl => by simp [Fields.lookup] at hl
  | .cons j t rest, ha, hl => by
    simp only [allConform_cons, Bool.and_eq_true] at ha
    simp only [Fields.lookup] at hl
    split at hl
    · next hj =>
      simp only [beq_iff_eq] at hj
      cases hl; subst hj; exact ha.1
    · exact allConform_lookup xs k u rest ha.2 hl

theorem Fields.lookup_of_hasKey {k : String} : (fs : Fields) → fs.hasKey k = true → ∃ u, fs.lookup k = some u
  | .nil, h => by simp [Fields.hasKey] at h
  | .cons j t rest, h => by
    simp only [Fields.hasKey, Bool.or_eq_true, beq_iff_eq] at h
    simp only [Fields.lookup]
    by_cases hj : j = k
    · simp [hj]
    · simp only [hj, false_or] at h
      simpa [hj] using Fields.lookup_of_hasKey rest h

mutual

theorem conforms_join_left (v : Value) (a b : Ty) (h : conforms v a = true) :
    conforms v (a.join b) = true := by
  rw [Ty.join.eq_def]
  split
  · exact h
  · split
    -- The numbers' rules, whole or not, each a number of some unit.
    any_goals first
      | exact h
      | exact conforms_unknown_of_num h
      | exact conforms_unknown_of_int h
      | exact conforms_bare_of_int h
    · next a' b' _ =>
      cases v with
      | list xs =>
        simp only [conforms, List.all_eq_true] at h ⊢
        exact fun x hx => conforms_join_left x a' b' (h x hx)
      | _ => simp [conforms] at h
    · next as bs _ =>
      split
      · next hl =>
        cases v with
        | tuple xs =>
          simp only [conforms] at h ⊢
          exact args_join_left xs as bs (by simpa using hl) h
        | _ => simp [conforms] at h
      · exact conforms_join_rest _ _ (.inl h)
    · next fa fb _ =>
      split
      · cases v with
        | record xs =>
          simp only [conforms, Bool.and_eq_true, Fields.joinWith_length] at h ⊢
          exact ⟨h.1, fields_join_left xs fa fb h.2⟩
        | _ => simp [conforms] at h
      · exact conforms_union_left _ _ h
    · exact conforms_join_rest _ _ (.inl h)

theorem fields_join_left (xs : List (String × Value)) (fa fb : Fields) (h : allConform xs fa = true) :
    allConform xs (fa.joinWith fb) = true := by
  cases fa with
  | nil => simp [Fields.joinWith, allConform]
  | cons k t rest =>
    simp only [allConform_cons, Fields.joinWith, Bool.and_eq_true] at h ⊢
    refine ⟨?_, fields_join_left xs rest fb h.2⟩
    obtain ⟨x, hx, hc⟩ := (Option.any_eq_true _ _).1 h.1
    exact (Option.any_eq_true _ _).2 ⟨x, hx, conforms_join_left x t _ hc⟩

theorem args_join_left : (xs : List Value) → (as bs : Tys) → as.length = bs.length →
    argsConform xs as = true → argsConform xs (as.zipJoin bs) = true
  | [], .nil, _, _, _ => by simp [Tys.zipJoin, argsConform]
  | x :: xs, .cons a as, .cons b bs, hl, h => by
    simp only [argsConform, Tys.zipJoin, Bool.and_eq_true, Tys.length] at h hl ⊢
    exact ⟨conforms_join_left x a b h.1, args_join_left xs as bs (by omega) h.2⟩
  | _ :: _, .cons _ _, .nil, hl, _ => by simp [Tys.length] at hl
  | [], .cons _ _, _, _, h | _ :: _, .nil, _, _, h => by simp [argsConform] at h

end

mutual

theorem conforms_join_right (v : Value) (a b : Ty) (h : conforms v b = true) :
    conforms v (a.join b) = true := by
  rw [Ty.join.eq_def]
  split
  · subst_vars; exact h
  · split
    any_goals first
      | exact h
      | exact conforms_unknown_of_num h
      | exact conforms_unknown_of_int h
      | exact conforms_bare_of_int h
    · next a' b' _ =>
      cases v with
      | list xs =>
        simp only [conforms, List.all_eq_true] at h ⊢
        exact fun x hx => conforms_join_right x a' b' (h x hx)
      | _ => simp [conforms] at h
    · next as bs _ =>
      split
      · next hl =>
        cases v with
        | tuple xs =>
          simp only [conforms] at h ⊢
          exact args_join_right xs as bs (by simpa using hl) h
        | _ => simp [conforms] at h
      · exact conforms_join_rest _ _ (.inr h)
    · next fa fb _ =>
      split
      · next hg =>
        simp only [Bool.and_eq_true] at hg
        cases v with
        | record xs =>
          simp only [conforms, Bool.and_eq_true, Fields.joinWith_length] at h ⊢
          simp only [beq_iff_eq] at hg h
          exact ⟨by rw [hg.1]; simpa using h.1, fields_join_right xs fa fb hg.2 h.2⟩
        | _ => simp [conforms] at h
      · exact conforms_union_right _ _ h
    · exact conforms_join_rest _ _ (.inr h)

theorem fields_join_right (xs : List (String × Value)) (fa fb : Fields) (hk : fa.keysIn fb = true)
    (h : allConform xs fb = true) : allConform xs (fa.joinWith fb) = true := by
  cases fa with
  | nil => simp [Fields.joinWith, allConform]
  | cons k t rest =>
    simp only [Fields.keysIn, Bool.and_eq_true] at hk
    simp only [allConform_cons, Fields.joinWith, Bool.and_eq_true]
    refine ⟨?_, fields_join_right xs rest fb hk.2 h⟩
    obtain ⟨u, hu⟩ := Fields.lookup_of_hasKey fb hk.1
    obtain ⟨x, hx, hc⟩ := (Option.any_eq_true _ _).1 (allConform_lookup xs k u fb h hu)
    rw [hu]
    exact (Option.any_eq_true _ _).2 ⟨x, hx, conforms_join_right x t u hc⟩

theorem args_join_right : (xs : List Value) → (as bs : Tys) → as.length = bs.length →
    argsConform xs bs = true → argsConform xs (as.zipJoin bs) = true
  | [], .nil, .nil, _, _ => by simp [Tys.zipJoin, argsConform]
  | x :: xs, .cons a as, .cons b bs, hl, h => by
    simp only [argsConform, Tys.zipJoin, Bool.and_eq_true, Tys.length] at h hl ⊢
    exact ⟨conforms_join_right x a b h.1, args_join_right xs as bs (by omega) h.2⟩
  | _, .nil, .cons _ _, hl, _ | _, .cons _ _, .nil, hl, _ => by simp [Tys.length] at hl
  | [], _, .cons _ _, _, h | _ :: _, _, .nil, _, h => by simp [argsConform] at h

end

/-! ## A value's own type -/

theorem conforms_foldl_join (v : Value) : (ts : List Ty) → (acc : Ty) →
    (conforms v acc = true ∨ ∃ t ∈ ts, conforms v t = true) → conforms v (ts.foldl Ty.join acc) = true
  | [], acc, h => by simpa using h
  | u :: us, acc, h => by
    simp only [List.foldl_cons]
    apply conforms_foldl_join v us
    rcases h with h | ⟨t, ht, hc⟩
    · exact .inl (conforms_join_left v acc u h)
    · simp only [List.mem_cons] at ht
      rcases ht with rfl | ht
      · exact .inl (conforms_join_right v acc t hc)
      · exact .inr ⟨t, ht, hc⟩

theorem conforms_joinAll {v : Value} {t : Ty} {ts : List Ty} (ht : t ∈ ts) (h : conforms v t = true) :
    conforms v (Ty.joinAll ts) = true := by
  cases ts with
  | nil => simp at ht
  | cons u us =>
    simp only [Ty.joinAll]
    simp only [List.mem_cons] at ht
    rcases ht with rfl | ht
    · exact conforms_foldl_join v us t (.inl h)
    · exact conforms_foldl_join v us u (.inr ⟨t, ht, h⟩)

mutual

theorem conforms_widened (v : Value) (t : Ty) (h : conforms v t = true) : conforms v t.widened = true := by
  cases t with
  | str | lit _ =>
    obtain ⟨s, rfl⟩ := conforms_text _ (by simp [Ty.isText]) h
    simp [Ty.widened, conforms]
  | ident _ => cases v <;> simp_all [Ty.widened, conforms]
  | either ts =>
    simp only [Ty.widened]
    split
    · obtain ⟨s, rfl⟩ := conforms_text (.either ts) (by simpa [Ty.isText]) h
      simp [conforms]
    · split
      · obtain ⟨n, rfl⟩ := conforms_idents ts ‹_› (by simpa [conforms] using h)
        simp [conforms]
      · exact h
  | list e =>
    cases v <;> simp_all [Ty.widened, conforms]
    intro x hx
    exact conforms_widened x e (h x hx)
  | record fs =>
    cases v with
    | record xs =>
      simp only [Ty.widened, conforms, Bool.and_eq_true, Fields.widened_length] at h ⊢
      exact ⟨h.1, fields_widened xs fs h.2⟩
    | _ => simp_all [conforms]
  | tuple ts =>
    cases v with
    | tuple xs =>
      simp only [Ty.widened, conforms] at h ⊢
      exact args_widened xs ts h
    | _ => simp [conforms] at h
  | int => cases v <;> simp_all [Ty.widened, conforms]
  | _ => simpa [Ty.widened] using h

theorem fields_widened (xs : List (String × Value)) (fs : Fields) (h : allConform xs fs = true) :
    allConform xs fs.widened = true := by
  cases fs with
  | nil => simp [Fields.widened, allConform]
  | cons k t rest =>
    simp only [allConform, Fields.widened, Bool.and_eq_true] at h ⊢
    refine ⟨?_, fields_widened xs rest h.2⟩
    have := h.1
    split at this
    · next x _ => simp_all [conforms_widened x t this]
    · simp at this

/-- Each element of a tuple's value is of some element type widened. -/
theorem args_widened : (xs : List Value) → (ts : Tys) → argsConform xs ts = true →
    argsConform xs (Tys.ofList (Tys.widened ts)) = true
  | [], .nil, _ => by simp [Tys.widened, Tys.ofList, argsConform]
  | x :: xs, .cons t ts, h => by
    simp only [argsConform, Bool.and_eq_true] at h
    simp only [Tys.widened, Tys.ofList, argsConform, Bool.and_eq_true]
    exact ⟨conforms_widened x t h.1, args_widened xs ts h.2⟩
  | [], .cons _ _, h | _ :: _, .nil, h => by simp [argsConform] at h

end

/-- Whether a value holds a list or a record, which are what `Value.WF`
says something of. -/
def Value.isCompound : Value → Bool
  | .list _ | .tuple _ | .record _ | .call _ _ => true
  | _ => false

/-- The names of each record in a value are distinct. A record the language
builds has them so; one a host writes may not. -/
inductive Value.WF : Value → Prop
  | list {xs : List Value} : (∀ x ∈ xs, WF x) → WF (.list xs)
  | tuple {xs : List Value} : (∀ x ∈ xs, WF x) → WF (.tuple xs)
  | record {fs : List (String × Value)} : (fs.map Prod.fst).Nodup → (∀ p ∈ fs, WF p.2) → WF (.record fs)
  | call {n : String} {xs : List Value} : (∀ x ∈ xs, WF x) → WF (.call n xs)
  | other {v : Value} : v.isCompound = false → WF v

theorem lookup_of_mem {α β} [BEq α] [LawfulBEq α] : (fs : List (α × β)) → (fs.map Prod.fst).Nodup →
    ∀ p ∈ fs, fs.lookup p.1 = some p.2
  | [], _, p, hp => by simp at hp
  | (k, b) :: qs, hn, p, hp => by
    simp only [List.map_cons, List.nodup_cons, List.mem_map] at hn
    simp only [List.mem_cons] at hp
    rcases hp with rfl | hp
    · simp
    · have hne : (p.1 == k) = false := beq_false_of_ne fun he => hn.1 ⟨p, hp, he⟩
      simp [List.lookup_cons, hne, lookup_of_mem qs hn.2 p hp]

/-- Each argument of its type, a call is of its arguments' types. -/
theorem argsConform_map (f : Value → Ty) : (xs : List Value) → (∀ x ∈ xs, conforms x (f x) = true) →
    argsConform xs (Tys.ofList (xs.map f)) = true
  | [], _ => by simp [argsConform, Tys.ofList]
  | x :: xs, h => by
    simp only [List.map_cons, Tys.ofList, argsConform, Bool.and_eq_true]
    exact ⟨h x List.mem_cons_self, argsConform_map f xs fun y hy => h y (List.mem_cons_of_mem _ hy)⟩

theorem conforms_of {v : Value} (h : v.WF) : conforms v (Ty.of v) = true := by
  induction h with
  | @list xs _ ih =>
    rw [Ty.of]
    simp only [conforms, List.all_eq_true]
    intro x hx
    apply conforms_widened
    apply conforms_joinAll (t := Ty.of x) _ (ih x hx)
    simp only [List.mem_map, List.mem_attach, true_and, Subtype.exists]
    exact ⟨x, hx, rfl⟩
  | @record fs hn _ ih =>
    rw [Ty.of]
    simp only [conforms, allConform_eq, Fields.toList_ofList, Fields.ofList_length, List.length_map,
      List.length_attach, beq_self_eq_true, Bool.true_and, List.all_eq_true, List.mem_map,
      List.mem_attach, true_and, Subtype.exists]
    rintro _ ⟨p, hp, rfl⟩
    rw [lookup_of_mem fs hn p hp]
    simpa using conforms_widened _ _ (ih p hp)
  | @tuple xs _ ih =>
    rw [Ty.of]
    simp only [conforms]
    have : (xs.attach.map fun ⟨x, _⟩ => (Ty.of x).widened) = xs.map fun x => (Ty.of x).widened := by
      simp
    rw [this]
    exact argsConform_map _ xs fun x hx => conforms_widened _ _ (ih x hx)
  | @call n xs _ ih =>
    rw [Ty.of]
    simp only [conforms, beq_self_eq_true, Bool.true_and]
    have : (xs.attach.map fun ⟨x, _⟩ => (Ty.of x).widened) = xs.map fun x => (Ty.of x).widened := by
      simp
    rw [this]
    exact argsConform_map _ xs fun x hx => conforms_widened _ _ (ih x hx)
  | other hc =>
    rename_i v
    cases v <;> simp_all [Value.isCompound, Ty.of, conforms, Unit.sameQuantity]

end Fairlight
