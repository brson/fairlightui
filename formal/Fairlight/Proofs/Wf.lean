import Fairlight.Expr
import Fairlight.Proofs.Held

/-!
# The check pass's types are well-formed

Of names whose types are well-formed (`Ty.wf`), every type the check pass
gives a plain expression is (`synth_wf`): a union has a member, a list of
known length has an element, and a record names each field once. That is
what holding a value as its type asks of the type (`heldAs_holds`), which
the evaluator does to what an `if`, an index, a field and a call make.
-/

namespace Fairlight

theorem Tys.wf_eq : (ts : Tys) → ts.wf = ts.toList.all Ty.wf
  | .nil => rfl
  | .cons t ts => by simp [Tys.wf, Tys.wf_eq ts]

theorem Tys.wf_iff (ts : Tys) : ts.wf = true ↔ ∀ t ∈ ts.toList, t.wf = true := by
  simp [Tys.wf_eq]

theorem Tys.toList_ne_nil {ts : Tys} (h : ts ≠ .nil) : ts.toList ≠ [] := by
  cases ts <;> simp_all

/-- A union is well-formed when it has a member and each is. -/
theorem Ty.wf_either (ts : Tys) : (Ty.either ts).wf = true ↔ ts.toList ≠ [] ∧ ∀ t ∈ ts.toList, t.wf = true := by
  cases ts <;> simp [Ty.wf, Tys.wf_iff]

theorem Ty.wf_tuple_iff (ts : Tys) : (Ty.tuple ts).wf = true ↔ ts.toList ≠ [] ∧ ∀ t ∈ ts.toList, t.wf = true := by
  cases ts <;> simp [Ty.wf, Tys.wf_iff]

theorem Ty.members_wf {t : Ty} (h : t.wf = true) : t.members.toList ≠ [] ∧ ∀ m ∈ t.members.toList, m.wf = true := by
  cases t with
  | either ts => exact (Ty.wf_either ts).1 h
  | _ => simp_all [Ty.members]

theorem Ty.union_wf {a b : Ty} (ha : a.wf = true) (hb : b.wf = true) : (Ty.either (a.union b)).wf = true := by
  obtain ⟨hna, hwa⟩ := Ty.members_wf ha
  obtain ⟨-, hwb⟩ := Ty.members_wf hb
  rw [Ty.wf_either]
  refine ⟨?_, fun m hm => ?_⟩
  · obtain ⟨m, hm⟩ := List.exists_mem_of_ne_nil _ hna
    exact List.ne_nil_of_mem ((Tys.mem_addAll m _ _).2 (.inl hm))
  · rcases (Tys.mem_addAll m _ _).1 hm with hm | hm
    · exact hwa m hm
    · exact hwb m hm

theorem Ty.joinRest_wf {a b : Ty} (ha : a.wf = true) (hb : b.wf = true) : (a.joinRest b).wf = true := by
  unfold Ty.joinRest
  split
  · rfl
  · split
    · exact Ty.union_wf ha hb
    · rfl

theorem Fields.joinWith_hasKey (k : String) (fb : Fields) : (fa : Fields) → (fa.joinWith fb).hasKey k = fa.hasKey k
  | .nil => rfl
  | .cons j _ fs => by simp [Fields.joinWith, Fields.hasKey, Fields.joinWith_hasKey k fb fs]

theorem Fields.lookup_wf {k : String} {u : Ty} : (fs : Fields) → fs.wf = true → fs.lookup k = some u → u.wf = true
  | .nil, _, h => by simp [Fields.lookup] at h
  | .cons j t fs, hw, h => by
    simp only [Fields.wf, Bool.and_eq_true] at hw
    simp only [Fields.lookup] at h
    split at h
    · cases h; exact hw.1.2
    · exact Fields.lookup_wf fs hw.2 h

theorem Tys.zipJoin_ne_nil {as bs : Tys} (ha : as.toList ≠ []) (hb : bs.toList ≠ []) :
    (as.zipJoin bs).toList ≠ [] := by
  cases as <;> cases bs <;> simp_all [Tys.zipJoin]

mutual

/-- **A join of well-formed types is well-formed.** -/
theorem Ty.join_wf (a b : Ty) (ha : a.wf = true) (hb : b.wf = true) : (a.join b).wf = true := by
  rw [Ty.join.eq_def]
  split
  · exact ha
  · split
    any_goals rfl
    · next a' b' _ => exact Ty.join_wf a' b' (by simpa [Ty.wf] using ha) (by simpa [Ty.wf] using hb)
    · next as bs _ =>
      split
      · rw [Ty.wf_tuple_iff] at ha hb ⊢
        exact ⟨Tys.zipJoin_ne_nil ha.1 hb.1, (Tys.wf_iff _).1 (Tys.zipJoin_wf as bs
          ((Tys.wf_iff _).2 ha.2) ((Tys.wf_iff _).2 hb.2))⟩
      · exact Ty.joinRest_wf ha hb
    · next fa fb _ =>
      split
      · exact Fields.joinWith_wf fa fb (by simpa [Ty.wf] using ha) (by simpa [Ty.wf] using hb)
      · exact Ty.union_wf ha hb
    · exact Ty.joinRest_wf ha hb

theorem Fields.joinWith_wf (fa fb : Fields) (ha : fa.wf = true) (hb : fb.wf = true) :
    (fa.joinWith fb).wf = true := by
  cases fa with
  | nil => rfl
  | cons k t rest =>
    simp only [Fields.wf, Bool.and_eq_true, Bool.not_eq_true'] at ha
    simp only [Fields.joinWith, Fields.wf, Fields.joinWith_hasKey, ha.1.1, Bool.not_false, Bool.true_and,
      Bool.and_eq_true]
    refine ⟨Ty.join_wf t _ ha.1.2 ?_, Fields.joinWith_wf rest fb ha.2 hb⟩
    cases hl : fb.lookup k with
    | none => rfl
    | some u => exact Fields.lookup_wf fb hb hl

theorem Tys.zipJoin_wf (as bs : Tys) (ha : as.wf = true) (hb : bs.wf = true) : (as.zipJoin bs).wf = true := by
  cases as with
  | nil => rfl
  | cons a as =>
    cases bs with
    | nil => rfl
    | cons b bs =>
      simp only [Tys.wf, Bool.and_eq_true] at ha hb
      simp only [Tys.zipJoin, Tys.wf, Bool.and_eq_true]
      exact ⟨Ty.join_wf a b ha.1 hb.1, Tys.zipJoin_wf as bs ha.2 hb.2⟩

end

theorem Ty.foldl_join_wf : (ts : List Ty) → (acc : Ty) → acc.wf = true → (∀ t ∈ ts, t.wf = true) →
    (ts.foldl Ty.join acc).wf = true
  | [], _, h, _ => h
  | t :: ts, acc, h, hts => by
    simp only [List.foldl_cons]
    exact Ty.foldl_join_wf ts _ (Ty.join_wf acc t h (hts t (by simp))) (fun u hu => hts u (by simp [hu]))

theorem Ty.joinAll_wf {ts : List Ty} (h : ∀ t ∈ ts, t.wf = true) : (Ty.joinAll ts).wf = true := by
  cases ts with
  | nil => rfl
  | cons t ts => exact Ty.foldl_join_wf ts t (h t (by simp)) (fun u hu => h u (by simp [hu]))

mutual

theorem Ty.elem_wf : (t : Ty) → t.wf = true → ∀ u, t.elem = some u → u.wf = true
  | .list e, hw, u, h => by simp only [Ty.elem, Option.some.injEq] at h; subst h; simpa [Ty.wf] using hw
  | .tuple ts, hw, u, h => by
    simp only [Ty.elem, Option.some.injEq] at h
    subst h
    exact Ty.joinAll_wf ((Ty.wf_tuple_iff ts).1 hw).2
  | .either ts, hw, u, h => by
    simp only [Ty.elem] at h
    split at h
    · rename_i e es hes
      simp only [Option.some.injEq] at h
      subst h
      exact Ty.joinAll_wf (Tys.elems_wf ts ((Tys.wf_iff ts).2 ((Ty.wf_either ts).1 hw).2) _ hes)
    · cases h
  | .num _, _, _, h | .int, _, _, h | .str, _, _, h | .bool, _, _, h | .colour, _, _, h | .finish, _, _, h
  | .range, _, _, h | .record _, _, _, h | .ident _, _, _, h | .word, _, _, h | .tagged _ _, _, _, h
  | .indexed, _, _, h | .material, _, _, h | .lit _, _, _, h | .unknown, _, _, h => by simp [Ty.elem] at h

theorem Tys.elems_wf : (ts : Tys) → ts.wf = true → ∀ es, Tys.elems ts = some es → ∀ e ∈ es, e.wf = true
  | .nil, _, es, h => by simp only [Tys.elems, Option.some.injEq] at h; subst h; simp
  | .cons t ts, hw, es, h => by
    simp only [Tys.wf, Bool.and_eq_true] at hw
    simp only [Tys.elems] at h
    split at h
    · rename_i e es' he hes
      simp only [Option.some.injEq] at h
      subst h
      intro x hx
      simp only [List.mem_cons] at hx
      rcases hx with rfl | hx
      · exact Ty.elem_wf t hw.1 _ he
      · exact Tys.elems_wf ts hw.2 _ hes x hx
    · cases h

end

theorem Tys.fieldOf_wf (k : String) : (ts : Tys) → (∀ t ∈ ts.toList, t.wf = true) → ∀ us, ts.fieldOf k = some us →
    ∀ u ∈ us, u.wf = true
  | .nil, _, us, h => by simp only [Tys.fieldOf, Option.some.injEq] at h; subst h; simp
  | .cons t ts, hw, us, h => by
    cases t with
    | record fs =>
      simp only [Tys.fieldOf, Option.bind_eq_bind] at h
      cases hl : fs.lookup k with
      | none => simp [hl] at h
      | some u =>
        cases hr : ts.fieldOf k with
        | none => simp [hl, hr] at h
        | some us' =>
          simp only [hl, hr, Option.bind_some, Option.pure_def, Option.some.injEq] at h
          subst h
          intro x hx
          simp only [List.mem_cons] at hx
          rcases hx with rfl | hx
          · exact Fields.lookup_wf fs (by simpa [Ty.wf] using hw _ List.mem_cons_self) hl
          · exact Tys.fieldOf_wf k ts (fun t ht => hw t (List.mem_cons_of_mem _ ht)) us' hr x hx
    | _ => simp [Tys.fieldOf] at h

theorem albedo_wf : Ty.albedo.wf = true := by decide

theorem fieldTy_wf {t : Ty} {k : String} (hw : t.wf = true) : (fieldTy t k).1.wf = true := by
  cases t with
  | record fs =>
    simp only [fieldTy]
    split
    · rename_i u hu; exact Fields.lookup_wf _ (by simpa [Ty.wf] using hw) hu
    · rfl
  | either ts =>
    simp only [fieldTy]
    split
    · rename_i u us h
      have hall := Tys.fieldOf_wf k ts ((Ty.wf_either ts).1 hw).2 _ h
      exact Ty.foldl_join_wf us u (hall u List.mem_cons_self) (fun x hx => hall x (List.mem_cons_of_mem _ hx))
    · rfl
  | finish => simp only [fieldTy]; repeat' split
              all_goals first | rfl | exact albedo_wf
  | material | range => simp only [fieldTy]; split <;> rfl
  | num u => cases u <;> rfl
  | _ => rfl

theorem indexTy_wf {t i : Ty} (hw : t.wf = true) : (indexTy t i).1.wf = true := by
  unfold indexTy
  split
  · rename_i u hu; exact Ty.elem_wf t hw u hu
  · split <;> rfl

theorem funTy_wf {f : String} {tys : List Ty} (hw : ∀ t ∈ tys, t.wf = true) : (funTy f tys).1.wf = true := by
  unfold funTy
  dsimp only
  repeat' split
  all_goals first | rfl | skip
  cases tys with
  | nil => rfl
  | cons t ts => simpa [Ty.wf] using hw t List.mem_cons_self

theorem unaryTy_wf (op : String) (t : Ty) : (unaryTy op t).1.wf = true := by
  unfold unaryTy
  split <;> (try split) <;> (try split) <;> rfl

theorem numericTy_wf (op : String) (x y : Ty) (ux uy : UnitOf) : (numericTy op x y ux uy).1.wf = true := by
  unfold numericTy
  dsimp only
  repeat' split
  all_goals rfl

theorem ite_wf {c : Prop} [Decidable c] {a b : Ty × Bool} (ha : c → a.1.wf = true) (hb : ¬c → b.1.wf = true) :
    (if c then a else b).1.wf = true := by
  split
  · exact ha ‹_›
  · exact hb ‹_›

theorem binTy_wf {op : String} {x y : Ty} : (binTy op x y).1.wf = true := by
  unfold binTy
  refine ite_wf (fun _ => rfl) fun _ => ite_wf (fun _ => rfl) fun _ => ite_wf (fun _ => ?_) fun _ =>
    ite_wf (fun _ => by decide) fun _ => ite_wf (fun _ => albedo_wf) fun _ => ite_wf (fun _ => rfl) fun _ =>
    ite_wf (fun h => ?_) fun _ => ?_
  · dsimp only; split <;> rfl
  · simp only [Bool.and_eq_true] at h
    cases y <;> simp_all [Ty.wf, Tys.wf]
  · split
    · exact numericTy_wf _ _ _ _ _
    · dsimp only
      have hty : (if ordering op = true then Ty.bool else Ty.unknown).wf = true := by split <;> rfl
      repeat' split
      all_goals first | exact hty | rfl

theorem boundTy_wf (n : String) : (boundTy n).wf = true := by
  unfold boundTy
  repeat' split
  all_goals first | rfl | decide

theorem Fields.wf_ofList : (l : List (String × Ty)) →
    (Fields.ofList l).wf = true ↔ (l.map Prod.fst).Nodup ∧ ∀ p ∈ l, p.2.wf = true
  | [] => by simp [Fields.ofList, Fields.wf]
  | (k, t) :: l => by
    rw [Fields.ofList, Fields.wf, Bool.and_eq_true, Bool.and_eq_true, Fields.wf_ofList l, Fields.hasKey_eq,
      Fields.toList_ofList]
    simp only [Bool.not_eq_true', List.any_eq_false, beq_iff_eq, List.map_cons, List.nodup_cons, List.mem_map,
      List.mem_cons, forall_eq_or_imp]
    constructor
    · rintro ⟨⟨hk, ht⟩, hn, hl⟩
      exact ⟨⟨fun ⟨p, hp, he⟩ => hk p hp he, hn⟩, ht, hl⟩
    · rintro ⟨⟨hk, hn⟩, ht, hl⟩
      exact ⟨⟨fun p hp he => hk ⟨p, hp, he⟩, ht⟩, hn, hl⟩

theorem mapM_lookup_wf (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (f : String → String) :
    (ns : List String) → (ts : List Ty) → ns.mapM (fun m => tys.lookup (f m)) = some ts → ∀ t ∈ ts, t.wf = true
  | [], ts, h => by simp only [List.mapM_nil, Option.pure_def, Option.some.injEq] at h; subst h; simp
  | n :: ns, ts, h => by
    simp only [List.mapM_cons, Option.pure_def, Option.bind_eq_bind] at h
    cases hn : tys.lookup (f n) with
    | none => simp [hn] at h
    | some u =>
      cases hr : ns.mapM (fun m => tys.lookup (f m)) with
      | none => simp [hn, hr] at h
      | some us =>
        simp only [hn, hr, Option.bind_some, Option.some.injEq] at h
        subst h
        intro t ht
        simp only [List.mem_cons] at ht
        rcases ht with rfl | ht
        · exact htys _ _ hn
        · exact mapM_lookup_wf tys htys f ns us hr t ht

end Fairlight
