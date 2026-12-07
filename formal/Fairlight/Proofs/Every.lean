import Fairlight.Proofs.Union

/-!
# A union an expression makes

`prop_no_false_alarm_some` says that some values of the names make a run
the reader refuses, since a name of a union type holds one member's value,
which need not be the refused one's. Where no name's type has a union,
every union in an expression's type is one the expression makes -- both arms
of an `if`, unlike elements of a list, a finish's albedo -- and every run
the model has of it is a run of the same values. So the place
`satisfies_bad` finds is reached for every value of the names
(`expr_reaches_every`), and T2 at a property holds for every value
(`prop_no_false_alarm_every`), as `prop_no_false_alarm` has it of types
with no union.

A name includes the model's slots and the theme's entries, so a document
with a slot of a union type is `prop_no_false_alarm_some`'s.
-/

namespace Fairlight

/-- A name of a type without unions, holding a value, has a value of each
place's type there. -/
theorem name_reaches {tys : List (String × Ty)} {vals : List (String × Value)} (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full)
    (hun : ∀ n t, tys.lookup n = some t → t.unionless = true) {n : String} {t b : Ty} {q : List Pick}
    (ht : tys.lookup n = some t) (h : t.via q = some b) :
    ∃ v, vals.lookup n = some v ∧ v.Via q (Faith b) := by
  have he := henv n
  rw [ht] at he
  cases hv : vals.lookup n with
  | none => simp [hv] at he
  | some v =>
    simp only [hv] at he
    exact ⟨v, rfl, holds_via q (hun n t ht) he (hfull n v hv) h⟩

/-- **A place reached, of every value.** Where no name's type has a union
and the check pass says nothing of a plain expression, for every place in
its type, every value of the names makes a run with a value of the place's
type at the place. -/
theorem expr_reaches_every (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full)
    (hun : ∀ n t, tys.lookup n = some t → t.unionless = true) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false → (q : List Pick) → (b : Ty) →
    (synth tys e).1.via q = some b → ∃ v, .ok v ∈ evalAll tys vals e ∧ Made v q b
  | e, hp, hr, [], b, h => by
    simp only [Ty.via_nil, Option.some.injEq] at h
    subst h
    obtain ⟨v, hv, hf, -⟩ := expr_faithful tys vals henv htys hfull e hp hr
    exact ⟨v, hv, .of (holds_faith hf)⟩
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
      have hv : vals.lookup n = none := by
        have := henv n
        rw [ht] at this
        cases hv : vals.lookup n <;> simp_all
      exact ⟨boundVal n, by simp [evalAll, hv],
        .of (holds_via _ (bound_unionless n) (bound_holds n) (bound_full n) h)⟩
    | some t =>
      simp only [ht, Option.getD_some] at h
      obtain ⟨v, hn, hvia⟩ := name_reaches henv hfull hun ht h
      exact ⟨v, by simp [evalAll, hn], .of hvia⟩
  | .list es, hp, hr, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    cases s with
    | field _ | member _ | nth _ => simp [Ty.via] at h
    | elem =>
      simp only [Ty.via, List.map_map] at h
      have hne : es.attach.map ((fun x => x.1) ∘ fun x => synth tys x.val) ≠ [] := by simpa using hp.1
      obtain ⟨t, ht, q', b', hq', hcar⟩ := joinAll_via hne h
      simp only [List.mem_map, List.mem_attach, true_and, Subtype.exists, Function.comp_apply] at ht
      obtain ⟨e, he, rfl⟩ := ht
      obtain ⟨x, hx, hxv⟩ :=
        expr_reaches_every tys vals henv htys hfull hun e (hp.2 e he) (by simpa using hr e he) q' b' hq'
      obtain ⟨as, has, hb⟩ := outcomesOfList_some
        (R := fun (y : {e // e ∈ es}) (a : Value) => y.1 = e → Made a q' b')
        (fun x => evalAll tys vals x.1) es.attach
        (fun ⟨y, hy⟩ _ => by
          by_cases hye : y = e
          · subst hye; exact ⟨x, hx, fun _ => hxv⟩
          · obtain ⟨v, hv, _⟩ := expr_some tys vals henv htys hfull y (hp.2 y hy) (by simpa using hr y hy)
            exact ⟨v, hv, fun h => absurd h hye⟩)
      obtain ⟨a, ha, hab⟩ := hb.left (x := ⟨e, he⟩) (List.mem_attach _ _)
      obtain ⟨a', hw, hvia⟩ := hab rfl
      obtain ⟨i, hi⟩ := List.mem_iff_getElem?.1 ha
      obtain ⟨hset, hget⟩ := Value.WidensAll.set as hi hw
      have hm : Made (.list as) (.elem :: q) b :=
        ⟨.list (as.set i a'), .of_all hset, as.set i a', rfl, a', List.mem_of_getElem? hget, hcar a' hvia⟩
      exact ⟨_, by simp only [evalAll]; exact ok_heldAll _ (List.mem_map.2 ⟨_, has, rfl⟩), hm.held _⟩
  | .tuple es, hp, hr, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    simp only [List.map_map] at h
    cases s with
    | elem | field _ | member _ => simp [Ty.via] at h
    | nth i =>
      simp only [Ty.via, Tys.toList_ofList, List.getElem?_map] at h
      cases hai : es.attach[i]? with
      | none => simp [hai] at h
      | some y =>
        obtain ⟨e, he⟩ := y
        simp only [hai, Option.map_some, Function.comp_apply] at h
        obtain ⟨x, hx, hxv⟩ :=
          expr_reaches_every tys vals henv htys hfull hun e (hp.2 e he) (by simpa using hr e he) q b h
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
        exact ⟨.tuple as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩,
          .tuple (as.set i a'), .of_tuple hset, as.set i a', a', rfl, hget, hvia⟩
  | .record fs, hp, hr, s :: q, b, h => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    cases s with
    | elem | member _ | nth _ => simp [Ty.via] at h
    | field k =>
      simp only [Ty.via] at h
      split at h
      · rename_i u hu
        rw [Fields.lookup_eq, Fields.toList_ofList] at hu
        have hm := mem_of_lookup' hu
        simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists,
          Function.comp_apply, Prod.mk.injEq] at hm
        obtain ⟨pr, hpr, rfl, rfl⟩ := hm
        obtain ⟨x, hx, hxb⟩ :=
          expr_reaches_every tys vals henv htys hfull hun pr.2 (hp.2 pr hpr) (by simpa using hr pr hpr) q b h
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
        exact ⟨.record kvs, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩,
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
        obtain ⟨v, hv, v', hw, fs', x', rfl, hx', hxb⟩ :=
          expr_reaches_every tys vals henv htys hfull hun e hp.1 (by simp [hse]) _ _ h'
        obtain ⟨fs, rfl, hfs⟩ := Value.Widens.record_inv hw
        obtain ⟨x, hx, hxw⟩ := hfs.lookup fs' fs hx'
        exact ⟨_, by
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
        | elem | field _ | nth _ => simp [Ty.via, Ty.albedo] at h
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
                exact ⟨_, hrun _ (by simp [fieldVal]),
                  Made.held (.of (v := .colour) (by simp [Value.Via, Faith, conforms])) _⟩
            · cases q with
              | cons s q => cases s <;> simp [Ty.via, Ty.gradient] at h
              | nil =>
                simp only [Ty.via_nil, Option.some.injEq] at h
                subst h
                exact ⟨_, hrun (.call "linear" [.num .deg, .colour, .colour]) (by simp [fieldVal]),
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
    have hrun : ∀ v, .ok v ∈ evalAll tys vals e → ∀ x, .ok x ∈ indexVal v →
        .ok (heldAs x (synth tys (.index e i)).1) ∈ evalAll tys vals (.index e i) :=
      fun v hv x hx => by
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
      obtain ⟨v, hv, v', hw, xs', rfl, x', hx', hxb⟩ :=
        expr_reaches_every tys vals henv htys hfull hun e hp.1.1 (by simp [hse]) _ _ h'
      obtain ⟨xs, rfl, hxs⟩ := Value.Widens.list_inv hw
      obtain ⟨x, hx, hxw⟩ := hxs.mem hx'
      exact ⟨_, hrun _ hv x (by simp [indexVal, hx]), Made.held ⟨x', hxw, hxb⟩ _⟩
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
    obtain ⟨rfl, x, hx, rfl, hxq⟩ := funTy_via h
    have ha : args.length = 2 := by
      have := (funTy_said hr.2).2
      simpa [arityWrong] using this
    match hargs : args, hp, hr, hok, hx, ha with
    | [e0, e1], hp, hr, hok, hx, _ =>
      simp only [List.map_cons, List.map_nil, List.head?_cons, Option.some.injEq] at hx
      subst hx
      have hr0 : (synth tys e0).2 = false := by simpa using hr.1 e0 (by simp)
      have hr1 : (synth tys e1).2 = false := by simpa using hr.1 e1 (by simp)
      obtain ⟨x0, hx0, x0', hw0, hxb⟩ := expr_reaches_every tys vals henv htys hfull hun e0 (hp.1 e0 (by simp)) hr0 q b hxq
      obtain ⟨x1, hx1, _⟩ := expr_some tys vals henv htys hfull e1 (hp.1 e1 (by simp)) hr1
      have hc1 := good_ok (expr_sound tys vals henv htys e1 (hp.1 e1 (by simp)) hr1 _ hx1)
      have hw := (funTy_said hr.2).1
      simp only [List.map_cons, List.map_nil, argsWrong, numericArg, wholeArg] at hw
      simp only [callOk, List.map_cons, List.map_nil] at hok
      have hs1 : (synth tys e1).1.settled = true := by simp_all
      have h1 := (count_int hs1 (by simp_all) (by simp_all) hc1).2
      subst h1
      have hm : Made (.list [x0]) (.elem :: q) b :=
        ⟨.list [x0'], .of_all (by simp [Value.WidensAll, hw0]), [x0'], rfl, x0', by simp, hxb⟩
      refine ⟨_, ?_, hm.held (synth tys (.call "fill" [e0, e1])).1⟩
      rw [evalAll_call, ite_eq_right (by simp [refusedUnseen])]
      refine ok_heldAll _ (List.mem_flatMap.2 ⟨.ok [x0, .int], ?_, by simp [funVal]⟩)
      simp only [List.map_cons, List.map_nil, outcomesOfList, List.mem_flatMap]
      refine ⟨_, hx0, ?_⟩
      rw [Outcome.bind_ok]
      exact List.mem_map.2 ⟨.ok [.int], List.mem_flatMap.2 ⟨.ok .int, hx1, by simp⟩, rfl⟩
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
    obtain ⟨side, q', b', hs, hq', hcar⟩ := join_via _ ta tb b h
    rcases hs with rfl | rfl
    · obtain ⟨v, hv, hvb⟩ := expr_reaches_every tys vals henv htys hfull hun a hpa (by simp [hsa]) q' b' (by simp [hsa, hq'])
      obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc])
      have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc]) _ hvc)
      rw [hsc] at hcc
      obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
      obtain ⟨v', hw, hvb⟩ := hvb
      exact ⟨_, by
        simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hvc, by simp [hv]⟩),
        Made.held ⟨v', hw, hcar v' hvb⟩ _⟩
    · obtain ⟨v, hv, hvb⟩ := expr_reaches_every tys vals henv htys hfull hun d hpb (by simp [hsb]) q' b' (by simp [hsb, hq'])
      obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv htys hfull c hpc (by simp [hsc])
      have hcc := good_ok (expr_sound tys vals henv htys c hpc (by simp [hsc]) _ hvc)
      rw [hsc] at hcc
      obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
      obtain ⟨v', hw, hvb⟩ := hvb
      exact ⟨_, by
        simp only [evalAll]; exact ok_heldAll _ (List.mem_flatMap.2 ⟨_, hvc, by simp [hv]⟩),
        Made.held ⟨v', hw, hcar v' hvb⟩ _⟩
  | .entry root k, _, hr, s :: q, b, h => by
    simp only [synth] at hr h
    cases ht : tys.lookup (entryName root k) with
    | none => simp [ht] at hr
    | some t =>
      simp only [ht] at h
      obtain ⟨v, hn, hvia⟩ := name_reaches henv hfull hun ht h
      exact ⟨v, by simp [evalAll, hn], .of hvia⟩
  | .slotAt i, hp, hr, s :: q, b, h => by
    obtain ⟨str, t, hsi, ht, hst⟩ := slotAt_quiet hp hr
    rw [hst] at h
    have hpi := (slotAt_plain hp).1
    obtain ⟨v, hn, hvia⟩ := name_reaches henv hfull hun ht h
    obtain ⟨x, hx, -⟩ := expr_some tys vals henv htys hfull i hpi (by simp [hsi])
    have hc := good_ok (expr_sound tys vals henv htys i hpi (by simp [hsi]) _ hx)
    rw [hsi] at hc
    obtain rfl := lit_value hc
    exact ⟨_, by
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


/-- **T2 at a property, of every value.** Where no name's type has a union
and the check pass says something of a plain expression, or of its type at
the property, every value of the names makes a run that is refused, or that
makes a value the property's reader refuses. -/
theorem prop_no_false_alarm_every (tys : List (String × Ty)) (vals : List (String × Value))
    (henv : Holds tys vals) (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full)
    (hun : ∀ n t, tys.lookup n = some t → t.unionless = true)
    (e : Expr) (hp : e.plain tys = true) (w : Want) (hx : (synth tys e).1.exact = true)
    (h : (synth tys e).2 = true ∨ satisfies w (synth tys e).1 = false) :
    .refused ∈ evalAll tys vals e ∨ ∃ v, .ok v ∈ evalAll tys vals e ∧ accepts w v = false := by
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_eq_true, false_or] at h
    obtain ⟨q, b, hq, hb⟩ := satisfies_bad w _ hx (synth_wf tys htys e hp) h
    obtain ⟨v, hv, v', hw, hvb⟩ := expr_reaches_every tys vals henv htys hfull hun e hp h2 q b hq
    exact .inr ⟨v, hv, accepts_widens hw (hb v' hvb)⟩
  · exact .inl (expr_no_false_alarm tys vals henv htys hfull e hp h2)

end Fairlight
