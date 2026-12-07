import Fairlight.Proofs.Bare

/-!
# T2 of an expression

Where the check pass says something of a plain expression, some run is
refused: `expr_no_false_alarm`. Every run of a part is *faithful*
(`expr_faithful`): of a part typed a bare number, it makes a bare number
and not a whole one, so that a count or an index the check pass refuses
for being a bare number is refused when it runs.
-/

namespace Fairlight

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
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true)
    (h2 : (synth tys e).2 = true → .refused ∈ evalAll tys vals e) :
    (∃ v, .ok v ∈ evalAll tys vals e ∧ conforms v (synth tys e).1 = true ∧ v.Full) ∨ .refused ∈ evalAll tys vals e := by
  cases hr : (synth tys e).2
  · obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull e hp hr
    exact .inl ⟨v, hv, good_ok (expr_sound tys vals henv htys e hp hr _ hv), hf⟩
  · exact .inr (h2 hr)

theorem refused_flatMap {os : List (Outcome α)} {f : α → List (Outcome β)} (h : .refused ∈ os) :
    .refused ∈ os.flatMap (·.bind f) :=
  List.mem_flatMap.2 ⟨_, h, by simp⟩

theorem refused_heldAll {os : List (Outcome Value)} (t : Ty) (h : .refused ∈ os) : .refused ∈ heldAll t os :=
  List.mem_map.2 ⟨_, h, rfl⟩

theorem flatMap_ok {os : List (Outcome α)} {f : α → List (Outcome β)} {a : α} {o : Outcome β}
    (h : .ok a ∈ os) (ho : o ∈ f a) : o ∈ os.flatMap (·.bind f) :=
  List.mem_flatMap.2 ⟨_, h, by simpa using ho⟩

/-- **T2 of an expression.** Where the check pass says something of a plain
expression, its names holding values of their types and every list in them
an element, some run of the evaluator is refused for what a value is. -/
theorem expr_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = true → .refused ∈ evalAll tys vals e
  | .int, _, hr | .num _, _, hr | .str _, _, hr | .bool, _, hr | .hex, _, hr | .var _, _, hr => by
    simp [synth] at hr
  | .list es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll]
    refine refused_heldAll _ ?_
    simp only [List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll tys vals x.1) es.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv htys hfull e (hp.2 e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv htys hfull x (hp.2 x hx)
      (expr_no_false_alarm tys vals henv htys hfull x (hp.2 x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
  | .tuple es, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const,
      Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll tys vals x.1) es.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv htys hfull e (hp.2 e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv htys hfull x (hp.2 x hx)
      (expr_no_false_alarm tys vals henv htys hfull x (hp.2 x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
  | .record fs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨p, hpm, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => (evalAll tys vals x.1.2).map (·.map (x.1.1, ·))) fs.attach ?_
      ⟨⟨p, hpm⟩, List.mem_attach _ _,
        List.mem_map.2 ⟨_, expr_no_false_alarm tys vals henv htys hfull p.2 (hp.2 p hpm) hre, rfl⟩⟩, rfl⟩
    rintro ⟨q, hq⟩ _
    rcases expr_either tys vals henv htys hfull q.2 (hp.2 q hq)
      (expr_no_false_alarm tys vals henv htys hfull q.2 (hp.2 q hq)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨(q.1, v), List.mem_map.2 ⟨_, hv, rfl⟩⟩
    · exact .inr (List.mem_map.2 ⟨_, h, rfl⟩)
  | .tag n args, hp, hr => by
    simp only [Expr.plain, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_true, List.mem_attach, true_and, Subtype.exists,
      Function.comp_apply] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll tys vals x.1) args.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv htys hfull e (hp e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv htys hfull x (hp x hx)
      (expr_no_false_alarm tys vals henv htys hfull x (hp x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
  | .field e k, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, Bool.or_eq_true] at hr
    simp only [evalAll]
    refine refused_heldAll _ ?_
    cases hre : re
    · have hft : (fieldTy te k).2 = true := by simpa [hre] using hr
      have hc := hp.2.resolve_left (by simp [hre])
      obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e hp.1 (by simp [hse, hre])
      have hcv := good_ok (expr_sound tys vals henv htys e hp.1 (by simp [hse, hre]) _ hv)
      rw [hse] at hcv
      exact flatMap_ok hv (field_refuses hc.1 hc.2 hft hcv)
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull e hp.1 (by simp [hse, hre]))
  | .index e i, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hsi : synth tys i with ⟨ti, ri⟩
    simp only [Expr.plain, hse, hsi, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hsi, Bool.or_eq_true] at hr
    simp only [evalAll]
    refine refused_heldAll _ ?_
    cases hri : ri
    · obtain ⟨vi, hvi, hfa, _⟩ := expr_faithful tys vals henv htys hfull i hp.1.2 (by simp [hsi, hri])
      obtain ⟨hci, hfi⟩ := holds_faith hfa
      rw [hsi] at hci hfi
      refine flatMap_ok hvi ?_
      cases vi
      case int =>
        simp only [List.mem_cons, reduceCtorEq, false_or]
        have hn : ti ≠ .num (.known .none) := fun h => by cases hfi h
        cases hre : re
        · have hc := (hp.2.resolve_left (by simp [hre, hri]))
          have hit : (indexTy te ti).2 = true := by simpa [hre, hri] using hr
          rw [indexTy_snd, (index_whole hc.2 hn hci).2 rfl, Bool.false_or, Bool.not_eq_true'] at hit
          obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e hp.1.1 (by simp [hse, hre])
          have hcv := good_ok (expr_sound tys vals henv htys e hp.1.1 (by simp [hse, hre]) _ hv)
          rw [hse] at hcv
          exact flatMap_ok hv (index_refuses hit hcv)
        · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull e hp.1.1 (by simp [hse, hre]))
      all_goals simp
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull i hp.1.2 (by simp [hsi, hri]))
  | .range a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hra : ra
    · obtain ⟨va, hva, _⟩ := expr_some tys vals henv htys hfull a hp.1.1 (by simp [hsa, hra])
      refine flatMap_ok hva ?_
      cases hqa : va.quantity.isSome
      · simp
      · rw [ite_eq_left rfl]
        cases hrb : rb
        · obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv htys hfull b hp.1.2 (by simp [hsb, hrb])
          refine flatMap_ok hvb ?_
          cases hqb : vb.quantity.isSome
          · simp
          · exfalso
            have hc := hp.2.resolve_left (by simp [hra, hrb])
            have hca := good_ok (expr_sound tys vals henv htys a hp.1.1 (by simp [hsa, hra]) _ hva)
            have hcb := good_ok (expr_sound tys vals henv htys b hp.1.2 (by simp [hsb, hrb]) _ hvb)
            rw [hsa] at hca
            rw [hsb] at hcb
            rw [quantity_numberish hc.1 hca] at hqa
            rw [quantity_numberish hc.2 hcb] at hqb
            simp [hra, hrb, hqa, hqb] at hr
        · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull b hp.1.2 (by simp [hsb, hrb]))
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull a hp.1.1 (by simp [hsa, hra]))
  | .call f args, hp, hr => by
    rw [plain_call] at hp
    rw [synth_call] at hr
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.all_eq_true, List.any_eq_true] at hp hr
    rw [evalAll_call]
    refine refused_heldAll _ ?_
    split
    · simp
    rename_i hu
    by_cases hc : ∃ e ∈ args, (synth tys e).2 = true
    · obtain ⟨e, he, hre⟩ := hc
      refine refused_flatMap (outcomesOfList_refused (evalAll tys vals) args (fun x hx => ?_)
        ⟨e, he, expr_no_false_alarm tys vals henv htys hfull e (hp.1 e he) hre⟩)
      rcases expr_either tys vals henv htys hfull x (hp.1 x hx)
        (expr_no_false_alarm tys vals henv htys hfull x (hp.1 x hx)) with ⟨v, hv, _⟩ | h
      · exact .inl ⟨v, hv⟩
      · exact .inr h
    · have hok := hp.2.resolve_left hc
      have hrf := hr.resolve_left hc
      simp only [not_exists, not_and, Bool.not_eq_true] at hc
      obtain ⟨vs, hvs, hb⟩ := outcomesOfList_some
        (R := fun e a => Faith (synth tys e).1 a) (evalAll tys vals) args
        (fun e he => by
          obtain ⟨v, hv, hf, _⟩ := expr_faithful tys vals henv htys hfull e (hp.1 e he) (hc e he)
          exact ⟨v, hv, holds_faith hf⟩)
      refine flatMap_ok hvs (fun_refuses hok hrf (Both.map_left (g := fun e => (synth tys e).1) hb) ?_)
      rw [hb.length_eq]
      simpa using hu
  | .unary op e, hp, hr => by
    rcases hse : synth tys e with ⟨te, re⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, Bool.or_eq_true] at hr
    simp only [evalAll]
    cases hre : re
    · have hab := hp.2.resolve_left (by simp [hre])
      have hru : (unaryTy op te).2 = true := by simpa [hre] using hr
      obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull e hp.1 (by simp [hse, hre])
      have hcv := good_ok (expr_sound tys vals henv htys e hp.1 (by simp [hse, hre]) _ hv)
      rw [hse] at hcv
      exact flatMap_ok hv (by simp [unary_refuses hab hcv hru])
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull e hp.1 (by simp [hse, hre]))
  | .binary op a b, hp, hr => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, Bool.or_eq_true] at hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    simp only [evalAll]
    cases hra : ra
    · obtain ⟨va, hva, _⟩ := expr_some tys vals henv htys hfull a hpa (by simp [hsa, hra])
      have hca := good_ok (expr_sound tys vals henv htys a hpa (by simp [hsa, hra]) _ hva)
      rw [hsa] at hca
      refine flatMap_ok hva ?_
      cases hrb : rb
      · obtain ⟨vb, hvb, _⟩ := expr_some tys vals henv htys hfull b hpb (by simp [hsb, hrb])
        have hcb := good_ok (expr_sound tys vals henv htys b hpb (by simp [hsb, hrb]) _ hvb)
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
      · have hnb := expr_no_false_alarm tys vals henv htys hfull b hpb (by simp [hsb, hrb])
        by_cases hl : (op == "and" || op == "or") = true
        · rw [ite_eq_left hl]
          by_cases hv : va = .bool
          · subst hv
            simp only [ite_true, List.mem_cons, reduceCtorEq, false_or]
            exact refused_flatMap hnb
          · cases va <;> simp_all
        · rw [ite_eq_right hl]
          exact refused_flatMap hnb
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull a hpa (by simp [hsa, hra]))
  | .cond c a b, hp, hr => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_true] at hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    simp only [evalAll]
    refine refused_heldAll _ ?_
    cases hrc : rc
    · obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc, hrc])
      have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc, hrc]) _ hvc)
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
          exact .inr (expr_no_false_alarm tys vals henv htys hfull b hpb (by simp [hsb, hrb]))
        · exact .inl (expr_no_false_alarm tys vals henv htys hfull a hpa (by simp [hsa, hra]))
      · cases vc <;> simp_all
    · exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull c hpc (by simp [hsc, hrc]))
  | .entry root k, _, hr => by
    have he := henv (entryName root k)
    simp only [synth] at hr
    cases ht : tys.lookup (entryName root k) with
    | some t => simp [ht] at hr
    | none =>
      cases hv : vals.lookup (entryName root k) with
      | some v => simp [ht, hv] at he
      | none => simp [evalAll, hv]
  | .slotAt i, hp, hr => by
    obtain ⟨hpi, hc⟩ := slotAt_plain hp
    rcases hsi : synth tys i with ⟨ti, ri⟩
    rw [hsi] at hc
    simp only [evalAll]
    refine refused_heldAll _ ?_
    cases ri with
    | true => exact refused_flatMap (expr_no_false_alarm tys vals henv htys hfull i hpi (by simp [hsi]))
    | false =>
      rcases expr_either tys vals henv htys hfull i hpi (fun h => by simp [hsi] at h) with ⟨v, hv, hcv, -⟩ | hi
      · rw [hsi] at hcv
        refine flatMap_ok hv ?_
        rcases hc with h | ⟨s, h⟩ | ⟨h1, h2⟩
        · simp at h
        · simp only at h
          subst h
          obtain rfl := lit_value hcv
          rw [synth_slotAt_lit hsi] at hr
          cases ht : tys.lookup (entryName "model" s) with
          | some t => simp [ht] at hr
          | none =>
            have he := henv (entryName "model" s)
            cases hw : vals.lookup (entryName "model" s) with
            | some w => simp [ht, hw] at he
            | none => simp [hw]
        · simp only at h1 h2
          cases v with
          | str s => exact absurd (str_text h1 hcv) (by simp [h2])
          | _ => simp
      · exact refused_flatMap hi
  | .text hs, hp, hr => by
    simp only [Expr.plain, Bool.and_eq_true, List.all_eq_true, List.mem_attach, forall_const, Subtype.forall,
      Bool.not_eq_true'] at hp
    rw [synth_text hp.2] at hr
    simp only [List.any_eq_true, List.mem_attach, true_and, Subtype.exists] at hr
    obtain ⟨e, he, hre⟩ := hr
    simp only [evalAll, List.mem_map]
    refine ⟨.refused, outcomesOfList_refused (fun x => evalAll tys vals x.1) hs.attach ?_
      ⟨⟨e, he⟩, List.mem_attach _ _, expr_no_false_alarm tys vals henv htys hfull e (hp.1 e he) hre⟩, rfl⟩
    rintro ⟨x, hx⟩ _
    rcases expr_either tys vals henv htys hfull x (hp.1 x hx)
      (expr_no_false_alarm tys vals henv htys hfull x (hp.1 x hx)) with ⟨v, hv, _⟩ | h
    · exact .inl ⟨v, hv⟩
    · exact .inr h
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
