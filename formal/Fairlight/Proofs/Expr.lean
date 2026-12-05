import Fairlight.Expr
import Fairlight.Proofs.Binary

/-!
# An expression the check pass types, the evaluator evaluates to its type

T1 and T2, for the expressions that compute numbers and truths, every part
of which is typed a number of a known unit, a whole number or true or false,
with each name holding a value of its type:

- where the check pass says nothing, every run of the evaluator gives a
  value, of the type the check pass gave the whole (`expr_sound`);
- where it says something, some run is refused (`expr_no_false_alarm`). Of
  these types a refused operator is refused of every value of its operands'
  types, not only of some, so the refusal is reached whatever the parts
  around it make.

"Every run": the model does not know whether a boolean is true, so
`evalAll` has both arms of every `if` and both ways of every `and` and
`or`; all of them succeed.

What it leaves out is what the operators' proof does, overflow, and the
parts whose types are not plain: a string, a list, an unknown, a union.
-/

namespace Fairlight

/-- A number of a known unit, a whole number, or true or false. -/
def Ty.ab (t : Ty) : Bool := t.arith || t == .bool

/-- Every part of the expression typed `ab`, and every operator one of the
arithmetic, the comparisons, `and` and `or`. -/
def Expr.ab (env : List (String × Ty)) : Expr → Bool
  | .int | .num _ | .bool => true
  | .var n => ((env.lookup n).getD .unknown).ab
  | .str _ | .list _ => false
  | .unary op e => (synth env (.unary op e)).1.ab && e.ab env
  | .binary op a b =>
    (arithOps.contains op || op == "and" || op == "or") && (synth env (.binary op a b)).1.ab
      && a.ab env && b.ab env
  | .cond c a b => (synth env (.cond c a b)).1.ab && c.ab env && a.ab env && b.ab env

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

/-- The operators' soundness, of numbers and booleans. -/
theorem ab_binary_sound (op : String) (hop : op ∈ arithOps) (x y t : Ty) (a b : Value)
    (hx : x.ab = true) (hy : y.ab = true) (hb : binTy op x y = (t, false))
    (ha : conforms a x = true) (hb' : conforms b y = true) :
    ∃ r, evalBin op a b = some r ∧ conforms r t = true := by
  apply soundAt_spec _ hb
  simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
  rcases ab_value hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
  (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
  rcases ab_value hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨q, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
  (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
  rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
  decide +kernel

/-- An `ab` expression is typed `ab`. -/
theorem Expr.ab_type {env : List (String × Ty)} : (e : Expr) → e.ab env = true → (synth env e).1.ab = true
  | .int, _ => by simp [synth, Ty.ab, Ty.arith]
  | .num _, _ => by simp [synth, Ty.ab, Ty.arith]
  | .bool, _ => by simp [synth, Ty.ab, Ty.arith]
  | .var n, h => by
    simp only [Expr.ab] at h
    simp only [synth]
    cases hl : env.lookup n with
    | none => simp [hl, Ty.ab, Ty.arith] at h
    | some t => simpa [hl] using h
  | .str _, h | .list _, h => by simp [Expr.ab] at h
  | .unary _ _, h => by simp only [Expr.ab, Bool.and_eq_true] at h; exact h.1
  | .binary _ _ _, h => by simp only [Expr.ab, Bool.and_eq_true] at h; exact h.1.1.2
  | .cond _ _ _, h => by simp only [Expr.ab, Bool.and_eq_true] at h; exact h.1.1.1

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

/-- A value of `bool` is the boolean. -/
theorem bool_value {v : Value} (h : conforms v .bool = true) : v = .bool := by
  cases v <;> simp_all [conforms]

/-- **T1 of an expression.** Every run of an `ab` expression the check pass
says nothing of, its names holding values of their types, gives a value of
the type the check pass gave it. -/
theorem expr_sound (tys : List (String × Ty)) (vals : List (String × Value))
    (henv : ∀ n t, tys.lookup n = some t → ∃ v, vals.lookup n = some v ∧ conforms v t = true) :
    (e : Expr) → e.ab tys = true → (synth tys e).2 = false →
    ∀ o ∈ evalAll vals e, ∃ v, o = some v ∧ conforms v (synth tys e).1 = true
  | .int, _, _ => by simp [evalAll, synth, conforms]
  | .num u, _, _ => by simp [evalAll, synth, conforms, Unit.sameQuantity]
  | .bool, _, _ => by simp [evalAll, synth, conforms]
  | .str _, h, _ | .list _, h, _ => by simp [Expr.ab] at h
  | .var n, h, _ => by
    intro o ho
    simp only [Expr.ab] at h
    cases hl : tys.lookup n with
    | none => simp [hl, Ty.ab, Ty.arith] at h
    | some t =>
      obtain ⟨v, hv, hc⟩ := henv n t hl
      simp only [evalAll, List.mem_singleton] at ho
      subst ho
      exact ⟨v, hv, by simpa [synth, hl] using hc⟩
  | .unary op e, h, hr => by
    intro o ho
    simp only [Expr.ab, Bool.and_eq_true] at h
    have hte := Expr.ab_type e h.2
    rcases hse : synth tys e with ⟨te, re⟩
    rw [hse] at hte
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr ⊢
    have ih := expr_sound tys vals henv e h.2 (by simp [hse, hr.1])
    simp only [evalAll, List.mem_map] at ho
    obtain ⟨oe, hoe, rfl⟩ := ho
    obtain ⟨v, rfl, hv⟩ := ih oe hoe
    rw [hse] at hv
    obtain ⟨r, hr', hc⟩ := unary_sound hte hv (by rw [hut, hr.2])
    exact ⟨r, by simpa using hr', hc⟩
  | .binary op a b, h, hr => by
    intro o ho
    simp only [Expr.ab, Bool.and_eq_true] at h
    obtain ⟨⟨⟨hop, _⟩, ha⟩, hb⟩ := h
    have hta := Expr.ab_type a ha
    have htb := Expr.ab_type b hb
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rw [hsa] at hta
    rw [hsb] at htb
    rcases hbt : binTy op ta tb with ⟨t, rt⟩
    simp only [synth, hsa, hsb, hbt, Bool.or_eq_false_iff] at hr ⊢
    have iha := expr_sound tys vals henv a ha (by simp [hsa, hr.1.1])
    have ihb := expr_sound tys vals henv b hb (by simp [hsb, hr.1.2])
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll, List.mem_flatMap] at ho
    obtain ⟨oa, hoa, ho⟩ := ho
    obtain ⟨va, rfl, hva⟩ := iha oa hoa
    simp only at ho
    by_cases hl : (op == "and" || op == "or") = true
    · -- Both sides are booleans, and so is the answer.
      have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, hbb⟩ := hb'
      rw [hr.2] at hbb
      simp only [Bool.false_eq, Bool.or_eq_false_iff, Bool.not_eq_false'] at hbb
      have hta' : ta = .bool := by
        rcases ab_value hta hva with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all [Ty.boolish]
      subst hta'
      rw [bool_value hva] at ho
      simp only [hl, ite_true, List.mem_cons, List.mem_map] at ho
      rcases ho with rfl | ⟨ob, hob, rfl⟩
      · exact ⟨.bool, rfl, by simp [conforms]⟩
      · obtain ⟨vb, rfl, hvb⟩ := ihb ob hob
        have htb' : tb = .bool := by
          rcases ab_value htb hvb with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all [Ty.boolish]
        subst htb'
        rw [bool_value hvb]
        exact ⟨.bool, rfl, by simp [conforms]⟩
    · have hop' : op ∈ arithOps := by
        simp only [Bool.or_eq_true, beq_iff_eq] at hop hl
        simp only [List.contains_iff_mem] at hop
        rcases hop with (hop | hop) | hop
        · exact hop
        all_goals simp_all
      rw [ite_eq_right hl] at ho
      simp only [List.mem_map] at ho
      obtain ⟨ob, hob, rfl⟩ := ho
      obtain ⟨vb, rfl, hvb⟩ := ihb ob hob
      exact ab_binary_sound op hop' ta tb t va vb hta htb (by rw [hbt, hr.2]) hva hvb
  | .cond c a b, h, hr => by
    intro o ho
    simp only [Expr.ab, Bool.and_eq_true] at h
    obtain ⟨⟨⟨_, hc⟩, ha⟩, hb⟩ := h
    have htc := Expr.ab_type c hc
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rw [hsc] at htc
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff] at hr ⊢
    obtain ⟨⟨⟨hrc, hra⟩, hrb⟩, hbool⟩ := hr
    have ihc := expr_sound tys vals henv c hc (by simp [hsc, hrc])
    have iha := expr_sound tys vals henv a ha (by simp [hsa, hra])
    have ihb := expr_sound tys vals henv b hb (by simp [hsb, hrb])
    rw [hsc] at ihc
    rw [hsa] at iha
    rw [hsb] at ihb
    simp only [evalAll, List.mem_flatMap] at ho
    obtain ⟨oc, hoc, ho⟩ := ho
    obtain ⟨vc, rfl, hvc⟩ := ihc oc hoc
    have htc' : tc = .bool := by
      rcases ab_value htc hvc with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all [Ty.boolish]
    subst htc'
    rw [bool_value hvc] at ho
    simp only [List.mem_append] at ho
    rcases ho with ho | ho
    · obtain ⟨v, rfl, hv⟩ := iha o ho
      exact ⟨v, rfl, conforms_join_left v ta tb hv⟩
    · obtain ⟨v, rfl, hv⟩ := ihb o ho
      exact ⟨v, rfl, conforms_join_right v ta tb hv⟩

/-! ## No false alarm -/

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

theorem unary_refuses {op : String} {x : Ty} {a : Value} (hx : x.ab = true) (ha : conforms a x = true)
    (hu : (unaryTy op x).2 = true) : unaryVal op a = none := by
  rcases ab_value hx ha with ⟨p, v, rfl, rfl, hv⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    by_cases h1 : op = "-" <;> by_cases h2 : op = "not" <;> simp_all [unaryTy, unaryVal]

theorem flatMap_ne_nil {α β} {l : List α} {f : α → List β} {x : α} (hx : x ∈ l) (h : f x ≠ []) :
    l.flatMap f ≠ [] := by
  intro hn
  rw [List.flatMap_eq_nil_iff] at hn
  exact h (hn x hx)

theorem outcomesOfList_ne_nil : (oss : List (List (Option Value))) → (∀ os ∈ oss, os ≠ []) →
    outcomesOfList oss ≠ []
  | [], _ => by simp [outcomesOfList]
  | os :: rest, h => by
    simp only [outcomesOfList]
    have hr := outcomesOfList_ne_nil rest (fun o ho => h o (List.mem_cons_of_mem _ ho))
    obtain ⟨acc, hacc⟩ := List.exists_mem_of_ne_nil _ hr
    exact flatMap_ne_nil hacc (by simpa using h os List.mem_cons_self)

/-- Every expression has an outcome, if only a refusal. -/
theorem evalAll_ne_nil (vals : List (String × Value)) : (e : Expr) → evalAll vals e ≠ []
  | .int | .num _ | .str _ | .bool | .var _ => by simp [evalAll]
  | .list es => by
    simp only [evalAll, ne_eq, List.map_eq_nil_iff]
    apply outcomesOfList_ne_nil
    intro os hos
    simp only [List.mem_map, List.mem_attach, true_and, Subtype.exists] at hos
    obtain ⟨e, he, rfl⟩ := hos
    have := List.sizeOf_lt_of_mem he
    exact evalAll_ne_nil vals e
  | .unary _ e => by simpa [evalAll] using evalAll_ne_nil vals e
  | .binary op a b => by
    simp only [evalAll]
    obtain ⟨oa, hoa⟩ := List.exists_mem_of_ne_nil _ (evalAll_ne_nil vals a)
    refine flatMap_ne_nil hoa ?_
    cases oa with
    | none => simp
    | some va =>
      simp only
      split
      · split <;> simp
      · simpa using evalAll_ne_nil vals b
  | .cond c a b => by
    simp only [evalAll]
    obtain ⟨oc, hoc⟩ := List.exists_mem_of_ne_nil _ (evalAll_ne_nil vals c)
    refine flatMap_ne_nil hoc ?_
    split
    · simp [evalAll_ne_nil vals a]
    · simp
termination_by e => sizeOf e
decreasing_by all_goals (simp_wf; first | omega | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega))

/-- A well-typed expression the check pass says nothing of has a value
among its outcomes. -/
theorem expr_some (tys : List (String × Ty)) (vals : List (String × Value))
    (henv : ∀ n t, tys.lookup n = some t → ∃ v, vals.lookup n = some v ∧ conforms v t = true)
    (e : Expr) (he : e.ab tys = true) (hr : (synth tys e).2 = false) :
    ∃ v, some v ∈ evalAll vals e ∧ conforms v (synth tys e).1 = true := by
  obtain ⟨o, ho⟩ := List.exists_mem_of_ne_nil _ (evalAll_ne_nil vals e)
  obtain ⟨v, rfl, hv⟩ := expr_sound tys vals henv e he hr o ho
  exact ⟨v, ho, hv⟩

/-- **T2 of an expression.** Where the check pass says something of an
`ab` expression, its names holding values of their types, some run of the
evaluator refuses it. -/
theorem expr_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value))
    (henv : ∀ n t, tys.lookup n = some t → ∃ v, vals.lookup n = some v ∧ conforms v t = true) :
    (e : Expr) → e.ab tys = true → (synth tys e).2 = true → none ∈ evalAll vals e
  | .int, _, hr | .num _, _, hr | .bool, _, hr | .var _, _, hr => by simp [synth] at hr
  | .str _, h, _ | .list _, h, _ => by simp [Expr.ab] at h
  | .unary op e, h, hr => by
    simp only [Expr.ab, Bool.and_eq_true] at h
    have hte := Expr.ab_type e h.2
    rcases hse : synth tys e with ⟨te, re⟩
    rw [hse] at hte
    simp only [synth, hse, Bool.or_eq_true] at hr
    simp only [evalAll, List.mem_map]
    cases hre : re
    · have hru : (unaryTy op te).2 = true := by simpa [hre] using hr
      obtain ⟨v, hv, hc⟩ := expr_some tys vals henv e h.2 (by simp [hse, hre])
      rw [hse] at hc
      exact ⟨some v, hv, by simp [unary_refuses hte hc hru]⟩
    · exact ⟨none, expr_no_false_alarm tys vals henv e h.2 (by simp [hse, hre]), rfl⟩
  | .binary op a b, h, hr => by
    simp only [Expr.ab, Bool.and_eq_true] at h
    obtain ⟨⟨⟨hop, _⟩, ha⟩, hb⟩ := h
    have hta := Expr.ab_type a ha
    have htb := Expr.ab_type b hb
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rw [hsa] at hta
    rw [hsb] at htb
    simp only [synth, hsa, hsb, Bool.or_eq_true] at hr
    simp only [evalAll, List.mem_flatMap]
    cases hra : ra
    · obtain ⟨va, hva, hca⟩ := expr_some tys vals henv a ha (by simp [hsa, hra])
      rw [hsa] at hca
      refine ⟨some va, hva, ?_⟩
      simp only
      cases hrb : rb
      · obtain ⟨vb, hvb, hcb⟩ := expr_some tys vals henv b hb (by simp [hsb, hrb])
        rw [hsb] at hcb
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
            simp only [ite_true, List.mem_cons, List.mem_map]
            right
            exact ⟨some vb, hvb, by cases vb <;> simp_all⟩
          · cases va <;> simp_all
        · have hop' : op ∈ arithOps := by
            simp only [Bool.or_eq_true, beq_iff_eq] at hop hl
            simp only [List.contains_iff_mem] at hop
            rcases hop with (hop | hop) | hop
            · exact hop
            all_goals simp_all
          rw [ite_eq_right hl]
          simp only [List.mem_map]
          exact ⟨some vb, hvb, by simp [ab_binary_refuses op hop' ta tb va vb hta htb hrt hca hcb]⟩
      · have hnb := expr_no_false_alarm tys vals henv b hb (by simp [hsb, hrb])
        by_cases hl : (op == "and" || op == "or") = true
        · rw [ite_eq_left hl]
          by_cases hv : va = .bool
          · subst hv
            simp only [ite_true, List.mem_cons, List.mem_map]
            exact .inr ⟨none, hnb, rfl⟩
          · cases va <;> simp_all
        · rw [ite_eq_right hl]
          simp only [List.mem_map]
          exact ⟨none, hnb, rfl⟩
    · exact ⟨none, expr_no_false_alarm tys vals henv a ha (by simp [hsa, hra]), by simp⟩
  | .cond c a b, h, hr => by
    simp only [Expr.ab, Bool.and_eq_true] at h
    obtain ⟨⟨⟨_, hc⟩, ha⟩, hb⟩ := h
    have htc := Expr.ab_type c hc
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rw [hsc] at htc
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_true] at hr
    simp only [evalAll, List.mem_flatMap]
    cases hrc : rc
    · obtain ⟨vc, hvc, hcc⟩ := expr_some tys vals henv c hc (by simp [hsc, hrc])
      rw [hsc] at hcc
      refine ⟨some vc, hvc, ?_⟩
      by_cases hbool : vc = .bool
      · subst hbool
        have htc' : tc = .bool := by
          rcases ab_value htc hcc with ⟨_, _, rfl, _⟩ | ⟨_, rfl, _⟩ | ⟨rfl, _⟩ | ⟨rfl, _⟩ <;> simp_all
        subst htc'
        simp only [List.mem_append]
        cases hra : ra
        · have hrb : rb = true := by simpa [hrc, hra, Ty.boolish] using hr
          exact .inr (expr_no_false_alarm tys vals henv b hb (by simp [hsb, hrb]))
        · exact .inl (expr_no_false_alarm tys vals henv a ha (by simp [hsa, hra]))
      · cases vc <;> simp_all
    · exact ⟨none, expr_no_false_alarm tys vals henv c hc (by simp [hsc, hrc]), by simp⟩

end Fairlight
