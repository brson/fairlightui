import Fairlight.Proofs.Expr
import Fairlight.Proofs.Fits

/-!
# A bare number made

Where a plain expression's type has a bare number at some place -- itself,
an element of a list, a field of a record -- some run makes a value with a
bare number there, and not a whole number (`expr_bare`). A name typed a
bare number holds no whole number, so the only whole numbers a bare
number's type has are those a join of a whole and a bare number lets in,
and the run that takes the bare side makes the bare one.
-/

namespace Fairlight

/-- A step into a type or a value: to an element of a list, to the element
in a place of a list of known length, or to a field of a record. -/
inductive Step where
  | elem
  | nth (i : Nat)
  | field (k : String)

/-- The type at a place in a type, if the type has the place. -/
def Ty.at : Ty → List Step → Option Ty
  | t, [] => some t
  | .list e, .elem :: p => e.at p
  | .tuple ts, .nth i :: p => match ts.toList[i]? with
    | some u => u.at p
    | none => none
  | .record fs, .field k :: p => match fs.lookup k with
    | some u => u.at p
    | none => none
  | _, _ :: _ => none

/-- Whether a value has a bare number at a place: an element of a list there
has one, for a step to an element. -/
def Value.BareAt : Value → List Step → Prop
  | v, [] => v = .num .none
  | v, .elem :: p => ∃ xs, v = .list xs ∧ ∃ x ∈ xs, x.BareAt p
  | v, .nth i :: p => ∃ xs x, v = .list xs ∧ xs[i]? = some x ∧ x.BareAt p
  | v, .field k :: p => ∃ fs x, v = .record fs ∧ fs.lookup k = some x ∧ x.BareAt p

@[simp] theorem Ty.at_nil (t : Ty) : t.at [] = some t := by cases t <;> rfl

/-- A type that is no list and no record has a bare number only as itself. -/
theorem at_scalar {t : Ty} {p : List Step} (hl : ∀ e, t ≠ .list e) (hr : ∀ fs, t ≠ .record fs)
    (ht : ∀ ts, t ≠ .tuple ts) (h : t.at p = some (.num (.known .none))) : p = [] ∧ t = .num (.known .none) := by
  cases p with
  | nil => simpa using h
  | cons s p =>
    exfalso
    cases t <;> cases s <;> simp_all [Ty.at]

theorem unknown_at (p : List Step) : Ty.unknown.at p ≠ some (.num (.known .none)) := by
  cases p <;> simp [Ty.at]

/-- The element of a tuple's value at a place of its type, held as its type. -/
theorem argsHold_get? : (xs : List Value) → (ts : Tys) → argsHold xs ts = true → {i : Nat} → {u : Ty} →
    ts.toList[i]? = some u → ∃ x, xs[i]? = some x ∧ holds x u = true
  | x :: _, .cons t _, h, 0, _, hu => by
    simp only [argsHold, Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.getElem?_cons_zero, Option.some.injEq] at hu
    subst hu; exact ⟨x, rfl, h.1⟩
  | _ :: xs, .cons _ ts, h, _ + 1, _, hu => by
    simp only [argsHold, Bool.and_eq_true] at h
    simp only [Tys.toList_cons, List.getElem?_cons_succ] at hu ⊢
    exact argsHold_get? xs ts h.2 hu
  | [], .nil, _, _, _, hu | _ :: _, .nil, _, _, _, hu => by simp at hu
  | [], .cons _ _, h, _, _, _ => by simp [argsHold] at h

/-- Of a held value, a bare number wherever its type has one. -/
theorem holds_bareAt : (p : List Step) → {v : Value} → {t : Ty} → holds v t = true → v.Full →
    t.at p = some (.num (.known .none)) → v.BareAt p
  | [], v, t, hv, _, ht => by
    simp only [Ty.at_nil, Option.some.injEq] at ht
    subst ht
    cases v with
    | num u => cases u <;> simp_all [holds, Unit.sameQuantity, Unit.quantity, Value.BareAt]
    | _ => simp [holds] at hv
  | .elem :: p, v, t, hv, hf, ht => by
    cases t <;> simp only [Ty.at, reduceCtorEq] at ht
    rename_i e
    cases v <;> simp only [holds, Bool.false_eq_true] at hv
    rename_i xs
    simp only [List.all_eq_true] at hv
    cases hf with
    | list hne hall =>
      obtain ⟨x, hx⟩ := List.exists_mem_of_ne_nil xs hne
      exact ⟨xs, rfl, x, hx, holds_bareAt p (hv x hx) (hall x hx) ht⟩
    | other h => simp [Value.isCompound] at h
  | .nth i :: p, v, t, hv, hf, ht => by
    cases t <;> simp only [Ty.at, reduceCtorEq] at ht
    rename_i ts
    cases hu : ts.toList[i]? with
    | none => simp [hu] at ht
    | some u =>
      simp only [hu] at ht
      cases v <;> simp only [holds, Bool.false_eq_true] at hv
      rename_i xs
      obtain ⟨x, hx, hxh⟩ := argsHold_get? xs ts hv hu
      have hxf : x.Full := by
        cases hf with
        | list _ hall => exact hall x (List.mem_of_getElem? hx)
        | other h => simp [Value.isCompound] at h
      exact ⟨xs, x, rfl, hx, holds_bareAt p hxh hxf ht⟩
  | .field k :: p, v, t, hv, hf, ht => by
    cases t <;> simp only [Ty.at, reduceCtorEq] at ht
    rename_i fs
    cases hl : fs.lookup k with
    | none => simp [hl] at ht
    | some u =>
      simp only [hl] at ht
      cases v <;> simp only [holds, Bool.false_eq_true] at hv
      rename_i ys
      simp only [Bool.and_eq_true, allHold_eq, List.all_eq_true] at hv
      have := hv.2 _ (Fields.mem_of_lookup fs hl)
      cases hy : ys.lookup k with
      | none => simp [hy] at this
      | some y =>
        simp only [hy, Option.any_some] at this
        have hyf : y.Full := by
          cases hf with
          | record hall => exact hall _ (mem_of_lookup hy)
          | other h => simp [Value.isCompound] at h
        exact ⟨ys, y, rfl, hy, holds_bareAt p this hyf ht⟩

theorem Fields.joinWith_lookup (k : String) (fb : Fields) : (fa : Fields) →
    (fa.joinWith fb).lookup k = (fa.lookup k).map fun t => t.join ((fb.lookup k).getD .unknown)
  | .nil => rfl
  | .cons j t rest => by
    simp only [Fields.joinWith, Fields.lookup]
    split <;> simp_all [Fields.joinWith_lookup k fb rest]

theorem joinRest_at {a b : Ty} {p : List Step} : (a.joinRest b).at p ≠ some (.num (.known .none)) := by
  unfold Ty.joinRest
  split
  · cases p <;> simp [Ty.at]
  · split
    · cases p <;> simp [Ty.at]
    · exact unknown_at p

/-- A join has a bare number only where one side does. -/
theorem join_at : (p : List Step) → (a b : Ty) → (a.join b).at p = some (.num (.known .none)) →
    a.at p = some (.num (.known .none)) ∨ b.at p = some (.num (.known .none))
  | p, a, b, h => by
    rw [Ty.join.eq_def] at h
    split at h
    · exact .inl h
    · split at h
      all_goals first
        | exact absurd h joinRest_at
        | (left; cases p <;> simp_all [Ty.at]; done)
        | (right; cases p <;> simp_all [Ty.at]; done)
        | (cases p <;> simp [Ty.at] at h; done)
        | (cases p with
            | nil => simp at h
            | cons s p =>
              cases s with
              | field _ | nth _ => simp [Ty.at] at h
              | elem =>
                simp only [Ty.at] at h ⊢
                exact join_at p _ _ h)
        | (rename_i as bs _
           split at h
           · cases p with
             | nil => simp at h
             | cons s p =>
               cases s with
               | elem | field _ => simp [Ty.at] at h
               | nth i =>
                 simp only [Ty.at] at h ⊢
                 cases hz : (as.zipJoin bs).toList[i]? with
                 | none => simp [hz] at h
                 | some u =>
                   simp only [hz] at h
                   obtain ⟨a, b, ha, hb, rfl⟩ := Tys.zipJoin_get? as bs hz
                   rcases join_at p a b h with h | h
                   · exact .inl (by simp [ha, h])
                   · exact .inr (by simp [hb, h])
           · exact absurd h joinRest_at)
        | (rename_i fa fb _
           split at h
           · cases p with
             | nil => simp at h
             | cons s p =>
               cases s with
               | elem | nth _ => simp [Ty.at] at h
               | field k =>
                 simp only [Ty.at, Fields.joinWith_lookup] at h ⊢
                 cases ha : fa.lookup k with
                 | none => simp [ha] at h
                 | some t =>
                   simp only [ha, Option.map_some] at h
                   rcases join_at p t _ h with h | h
                   · exact .inl h
                   · cases hb : fb.lookup k with
                     | none => simp [hb] at h; exact absurd h (unknown_at p)
                     | some u => simp [hb] at h; exact .inr h
           · cases p <;> simp [Ty.at] at h)
termination_by p => p.length

theorem foldl_join_at (p : List Step) : (ts : List Ty) → (acc : Ty) →
    (ts.foldl Ty.join acc).at p = some (.num (.known .none)) →
    acc.at p = some (.num (.known .none)) ∨ ∃ t ∈ ts, t.at p = some (.num (.known .none))
  | [], acc, h => .inl h
  | t :: ts, acc, h => by
    rcases foldl_join_at p ts (acc.join t) h with h | ⟨u, hu, h⟩
    · rcases join_at p acc t h with h | h
      · exact .inl h
      · exact .inr ⟨t, List.mem_cons_self, h⟩
    · exact .inr ⟨u, List.mem_cons_of_mem _ hu, h⟩

theorem joinAll_at {p : List Step} {ts : List Ty} (h : (Ty.joinAll ts).at p = some (.num (.known .none))) :
    ∃ t ∈ ts, t.at p = some (.num (.known .none)) := by
  cases ts with
  | nil => exact absurd h (unknown_at p)
  | cons t ts =>
    rcases foldl_join_at p ts t h with h | h
    · exact ⟨t, List.mem_cons_self, h⟩
    · obtain ⟨u, hu, h⟩ := h
      exact ⟨u, List.mem_cons_of_mem _ hu, h⟩

/-! ## Of each construct -/

theorem conforms_bare {v : Value} (h : conforms v (.num (.known .none)) = true) : v = .num .none ∨ v = .int := by
  cases v with
  | num u => cases u <;> simp_all [conforms, Unit.sameQuantity, Unit.quantity]
  | int => exact .inr rfl
  | _ => simp [conforms] at h

/-- A type a part of which is at a step from it is a list or a record. -/
theorem at_compound {t : Ty} {s : Step} {p : List Step} {u : Ty} (h : t.at (s :: p) = some u) :
    (∃ e, t = .list e) ∨ (∃ fs, t = .record fs) ∨ ∃ ts, t = .tuple ts := by
  cases t <;> cases s <;> simp_all [Ty.at]

/-- Whether `x op y`, the check pass saying it is a bare number, is one of
these values, a value of a bare number's type being one. -/
def bareOpAt (op : String) (x y : Ty) (a b : Value) : Bool :=
  !(binTy op x y == (.num (.known .none), false)) ||
    (x == .num (.known .none) && !(a matches .num .none)) ||
    (y == .num (.known .none) && !(b matches .num .none)) ||
    (match evalBin op a b with
      | some (.num .none) => true
      | _ => false)

/-- An operator of numbers the check pass types a bare number makes one,
of operands whose values typed a bare number are. -/
theorem ab_binary_bare (op : String) (hop : op ∈ arithOps) (x y : Ty) (a b : Value)
    (hx : x.ab = true) (hy : y.ab = true) (hb : binTy op x y = (.num (.known .none), false))
    (ha : conforms a x = true) (hb' : conforms b y = true)
    (hfa : x = .num (.known .none) → a = .num .none) (hfb : y = .num (.known .none) → b = .num .none) :
    evalBin op a b = some (.num .none) := by
  have h : bareOpAt op x y a b = true := by
    simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
    rcases ab_value hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
    rcases ab_value hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨q, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
    rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    decide +kernel
  simp only [bareOpAt, hb, beq_self_eq_true, Bool.not_true, Bool.false_or, Bool.or_eq_true] at h
  rcases h with (h | h) | h
  · cases a <;> simp_all
  · cases b <;> simp_all
  · split at h
    · assumption
    · simp at h

/-- Of the functions, only these make a whole number: `min`, `max`, `abs`
and `clamp` of whole numbers, and `floor` and `round`. -/
theorem Value.isInt_iff {v : Value} : v.isInt = true ↔ v = .int := by
  cases v <;> simp [Value.isInt]

theorem funVal_int {f : String} {vs : List Value} (h : .ok .int ∈ funVal f vs) :
    ((f = "min" ∨ f = "max" ∨ f = "abs" ∨ f = "clamp") ∧ ∀ v ∈ vs, v = .int) ∨ f = "floor" ∨ f = "round" := by
  simp only [funVal] at h
  repeat' split at h
  all_goals simp_all [Value.isInt_iff, or_assoc]
  all_goals first
    | (obtain ⟨a, _, ha⟩ := h; cases a <;> simp at ha)
    | grind

theorem funTy_floor_not_bare {f : String} {tys : List Ty} (hf : f = "floor" ∨ f = "round") :
    (funTy f tys).1 ≠ .num (.known .none) := by
  rcases hf with rfl | rfl <;> simp only [funTy] <;> (repeat' split) <;> simp_all
  all_goals
    cases tys with
    | nil => simp_all
    | cons t ts =>
      simp only [List.map_cons, List.head?_cons, Option.some.injEq] at *
      obtain ⟨a, rfl, ha⟩ := ‹∃ a, t = a ∧ a.asNum = _›
      have := asNum_quantity ha
      simp_all

theorem funTy_ints_not_bare {f : String} {tys : List Ty} (hf : f = "min" ∨ f = "max" ∨ f = "abs" ∨ f = "clamp")
    (ht : ∀ t ∈ tys, t = .int) : (funTy f tys).1 ≠ .num (.known .none) := by
  cases tys with
  | nil => rcases hf with rfl | rfl | rfl | rfl <;> simp [funTy, mixedTys]
  | cons t ts =>
    have hall : (t :: ts).all (· == .int) = true := by simpa using ht
    rcases hf with rfl | rfl | rfl | rfl <;> simp [funTy, hall]

/-- Of a function, only `fill` makes a list, of its first argument. -/
theorem funTy_at {f : String} {tys : List Ty} {s : Step} {p : List Step} {u : Ty}
    (h : (funTy f tys).1.at (s :: p) = some u) :
    f = "fill" ∧ s = .elem ∧ ∃ x, tys.head? = some x ∧ x.at p = some u := by
  simp only [funTy] at h
  repeat' split at h
  all_goals simp_all [Ty.at]
  cases hx : tys.head? with
  | none => simp [hx, Ty.at] at h
  | some x => cases s <;> simp_all [Ty.at]

theorem mem_of_lookup' {β} {l : List (String × β)} {k : String} {b : β} (h : l.lookup k = some b) :
    (k, b) ∈ l := by
  obtain ⟨l₁, l₂, rfl, _⟩ := List.lookup_eq_some_iff.1 h
  simp

/-- A whole number of a settled type a function's argument is is of a whole
number's type, or of a bare number's. -/
theorem int_settled {t : Ty} (hs : t.settled = true) (hc : conforms .int t = true) :
    t = .int ∨ t = .num (.known .none) := by
  cases t with
  | num u =>
    cases u with
    | known w => cases w <;> simp_all [conforms]
    | unknown => simp [Ty.settled] at hs
  | either _ | unknown => simp [Ty.settled] at hs
  | _ => simp_all [conforms]

theorem unaryTy_bare {op : String} {t u : Ty} {p : List Step} (hu : unaryTy op t = (u, false))
    (h : u.at p = some (.num (.known .none))) : p = [] ∧ op = "-" ∧ t = .num (.known .none) := by
  cases t <;> simp only [unaryTy] at hu <;> (try split at hu) <;> (try split at hu) <;>
    simp only [Prod.mk.injEq, reduceCtorEq, and_false] at hu
  all_goals
    obtain ⟨rfl, -⟩ := hu
    have := at_scalar (by simp) (by simp) (by simp) h
    simp_all

/-- **A bare number made.** Where the check pass says nothing of a plain
expression whose type has a bare number at a place, some run makes a value
with a bare number there. -/
theorem expr_bare (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) :
    (e : Expr) → e.plain tys = true → (synth tys e).2 = false → (p : List Step) →
    (synth tys e).1.at p = some (.num (.known .none)) → ∃ v, .ok v ∈ evalAll vals e ∧ v.BareAt p
  | .int, _, _, p, h => by
    simp only [synth] at h
    exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
  | .num u, _, _, p, h => by
    simp only [synth] at h
    obtain ⟨rfl, hu⟩ := at_scalar (by simp) (by simp) (by simp) h
    simp only [Ty.num.injEq, UnitOf.known.injEq] at hu
    subst hu
    exact ⟨.num .none, by simp [evalAll], by simp [Value.BareAt]⟩
  | .str _, _, _, p, h | .bool, _, _, p, h | .hex, _, _, p, h => by
    simp only [synth] at h
    exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
  | .var n, _, _, p, h => by
    simp only [synth] at h
    have he := henv n
    cases ht : tys.lookup n with
    | none =>
      simp only [ht, Option.getD_none] at h
      cases hv : vals.lookup n with
      | some v => simp [ht, hv] at he
      | none => exact ⟨boundVal n, by simp [evalAll, hv], holds_bareAt p (bound_holds n) (bound_full n) h⟩
    | some t =>
      simp only [ht, Option.getD_some] at h
      cases hv : vals.lookup n with
      | none => simp [ht, hv] at he
      | some v =>
        simp only [ht, hv] at he
        exact ⟨v, by simp [evalAll, hv], holds_bareAt p he (hfull n v hv) h⟩
  | .list es, hp, hr, p, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff, List.all_eq_true,
      List.mem_attach, forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    have hne : (List.map (fun x => synth tys x.val) es.attach).isEmpty = false := by simpa using hp.1
    simp only [hne, Bool.false_eq_true, ite_false, List.map_map] at h
    cases p with
    | nil => simp at h
    | cons s p =>
      cases s with
      | field _ | elem => simp [Ty.at] at h
      | nth i =>
        simp only [Ty.at, Tys.toList_ofList, List.getElem?_map] at h
        cases hai : es.attach[i]? with
        | none => simp [hai] at h
        | some y =>
          obtain ⟨e, he⟩ := y
          simp only [hai, Option.map_some, Function.comp_apply] at h
          obtain ⟨x, hx, hxb⟩ := expr_bare tys vals henv hfull e (hp.2 e he) (by simpa using hr e he) p h
          obtain ⟨as, has, hb⟩ := outcomesOfList_some
            (R := fun (y : {e // e ∈ es}) (a : Value) => y.1 = e → a.BareAt p)
            (fun x => evalAll vals x.1) es.attach
            (fun ⟨y, hy⟩ _ => by
              by_cases hye : y = e
              · subst hye; exact ⟨x, hx, fun _ => hxb⟩
              · obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull y (hp.2 y hy) (by simpa using hr y hy)
                exact ⟨v, hv, fun h => absurd h hye⟩)
          obtain ⟨a, ha, hab⟩ := hb.get? hai
          exact ⟨.list as, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, as, a, rfl, ha, hab rfl⟩
  | .record fs, hp, hr, p, h => by
    simp only [Expr.plain, Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, List.mem_attach,
      forall_const, Subtype.forall] at hp
    simp only [synth, List.any_map, List.any_eq_false, List.mem_attach, forall_const, Subtype.forall] at hr h
    cases p with
    | nil => simp at h
    | cons s p =>
      cases s with
      | elem | nth _ => simp [Ty.at] at h
      | field k =>
        simp only [Ty.at] at h
        split at h
        · rename_i u hu
          rw [Fields.lookup_eq, Fields.toList_ofList] at hu
          have hm := mem_of_lookup' hu
          simp only [List.map_map, List.mem_map, List.mem_attach, true_and, Subtype.exists,
            Function.comp_apply, Prod.mk.injEq] at hm
          obtain ⟨q, hq, rfl, rfl⟩ := hm
          obtain ⟨x, hx, hxb⟩ := expr_bare tys vals henv hfull q.2 (hp.2 q hq) (by simpa using hr q hq) p h
          obtain ⟨kvs, has, hb⟩ := outcomesOfList_some
            (R := fun (y : {p // p ∈ fs}) (kv : String × Value) => kv.1 = y.1.1 ∧ (y.1 = q → kv.2.BareAt p))
            (fun x => (evalAll vals x.1.2).map (·.map (x.1.1, ·))) fs.attach
            (fun ⟨y, hy⟩ _ => by
              by_cases hyq : y = q
              · subst hyq; exact ⟨(y.1, x), List.mem_map.2 ⟨_, hx, rfl⟩, rfl, fun _ => hxb⟩
              · obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull y.2 (hp.2 y hy) (by simpa using hr y hy)
                exact ⟨(y.1, v), List.mem_map.2 ⟨_, hv, rfl⟩, rfl, fun h => absurd h hyq⟩)
          obtain ⟨kv, hkv, hk, hkb⟩ := hb.left (x := ⟨q, hq⟩) (List.mem_attach _ _)
          have hkeys : kvs.map Prod.fst = fs.map Prod.fst := by
            rw [hb.map_eq (g := fun (y : {p // p ∈ fs}) => y.1.1) fun _ _ r => r.1]
            exact List.attach_map_val (l := fs) (f := Prod.fst)
          have hl := lookup_of_mem kvs (hkeys ▸ hp.1) kv hkv
          refine ⟨.record kvs, by simp only [evalAll, List.mem_map]; exact ⟨_, has, rfl⟩, kvs, kv.2, rfl, ?_, hkb rfl⟩
          rw [← hk]; exact hl
        · simp at h
  | .field e k, hp, hr, p, h => by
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
        have h' : (synth tys e).1.at (.field k :: p) = some (.num (.known .none)) := by
          simp [hse, Ty.at, hu, h]
        obtain ⟨v, hv, fs', x, rfl, hx, hxb⟩ := expr_bare tys vals henv hfull e hp.1 (by simp [hse]) _ h'
        exact ⟨x, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hv, by simp [fieldVal, hx]⟩, hxb⟩
      · simp at hft
    | range =>
      simp only [fieldTy] at hft
      split at hft
      · simp only [Prod.mk.injEq] at hft
        obtain ⟨rfl, -⟩ := hft
        obtain ⟨rfl, -⟩ := at_scalar (by simp) (by simp) (by simp) h
        obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull e hp.1 (by simp [hse])
        have hcv := good_ok (expr_sound tys vals henv e hp.1 (by simp [hse]) _ hv)
        rw [hse] at hcv
        cases v <;> simp only [conforms, Bool.false_eq_true] at hcv
        refine ⟨.num .none, ?_, rfl⟩
        simp only [evalAll, List.mem_flatMap]
        exact ⟨_, hv, by simp_all [fieldVal]⟩
      · simp at hft
    | material =>
      simp only [fieldTy] at hft
      split at hft <;> simp only [Prod.mk.injEq] at hft <;> obtain ⟨rfl, _⟩ := hft
      · exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
      · simp at *
    | finish =>
      simp only [fieldTy] at hft
      repeat' split at hft
      all_goals simp only [Prod.mk.injEq] at hft
      all_goals obtain ⟨rfl, _⟩ := hft
      all_goals (cases p <;> simp_all [Ty.at, Ty.albedo])
    | either _ | unknown => simp [Ty.settled] at hc
    | num w => cases w <;> simp_all [fieldTy, Ty.settled]
    | _ => simp_all [fieldTy]
  | .index e i, hp, hr, p, h => by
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
    obtain ⟨vi, hvi, _⟩ := expr_some tys vals henv hfull i hp.1.2 (by simp [hsi])
    have hci := good_ok (expr_sound tys vals henv i hp.1.2 (by simp [hsi]) _ hvi)
    rw [hsi] at hci
    have hint := index_int hc.2 (by simpa using hsnd.1) hci
    subst hint
    cases te with
    | list u' =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      have h' : (synth tys e).1.at (.elem :: p) = some (.num (.known .none)) := by simp [hse, Ty.at, h]
      obtain ⟨v, hv, xs, rfl, x, hx, hxb⟩ := expr_bare tys vals henv hfull e hp.1.1 (by simp [hse]) _ h'
      refine ⟨x, ?_, hxb⟩
      simp only [evalAll, List.mem_flatMap]
      exact ⟨_, hvi, by simp only [Outcome.bind_ok, List.mem_cons, List.mem_flatMap]; exact .inr ⟨_, hv, by simp [indexVal, hx]⟩⟩
    | tuple ts =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      obtain ⟨t, ht, htb⟩ := joinAll_at h
      obtain ⟨j, hj⟩ := List.mem_iff_getElem?.1 ht
      have h' : (synth tys e).1.at (.nth j :: p) = some (.num (.known .none)) := by simp [hse, Ty.at, hj, htb]
      obtain ⟨v, hv, xs, x, rfl, hx, hxb⟩ := expr_bare tys vals henv hfull e hp.1.1 (by simp [hse]) _ h'
      refine ⟨x, ?_, hxb⟩
      simp only [evalAll, List.mem_flatMap]
      exact ⟨_, hvi, by
        simp only [Outcome.bind_ok, List.mem_cons, List.mem_flatMap]
        exact .inr ⟨_, hv, by simp [indexVal, List.mem_of_getElem? hx]⟩⟩
    | ident _ | word =>
      simp only [indexTy, Ty.elem, Prod.mk.injEq] at hit
      obtain ⟨rfl, -⟩ := hit
      exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
    | either _ | unknown => simp [Ty.settled] at hc
    | num w => cases w <;> simp_all [indexTy, Ty.elem]
    | _ => simp_all [indexTy, Ty.elem]
  | .range a b, _, _, p, h => by
    simp only [synth] at h
    exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
  | .tag n args, _, _, p, h => by
    simp only [synth] at h
    exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
  | .call f args, hp, hr, p, h => by
    rw [plain_call] at hp
    rw [synth_call] at hr h
    simp only [Bool.and_eq_true, Bool.or_eq_true, List.all_eq_true, List.any_eq_true, Bool.or_eq_false_iff,
      List.any_eq_false] at hp hr
    have hok := hp.2.resolve_left (by simpa using hr.1)
    have hunseen : refusedUnseen f args.length = false := by
      have := unseen_of_arity (funTy_said hr.2).2
      simpa using this
    cases p with
    | nil =>
      simp only [Ty.at_nil, Option.some.injEq] at h
      obtain ⟨vs, hvs, hb⟩ := outcomesOfList_some
        (R := fun e a => Faith (synth tys e).1 a ∧ a.Full) (evalAll vals) args
        (fun e he => by
          have hre : (synth tys e).2 = false := by simpa using hr.1 e he
          by_cases hbare : (synth tys e).1 = .num (.known .none)
          · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull e (hp.1 e he) hre [] (by simp [hbare])
            simp only [Value.BareAt] at hvb
            subst hvb
            exact ⟨_, hv, ⟨by simp [hbare, conforms, Unit.sameQuantity], fun _ => rfl⟩, .other rfl⟩
          · obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull e (hp.1 e he) hre
            exact ⟨v, hv, ⟨good_ok (expr_sound tys vals henv e (hp.1 e he) hre _ hv), fun h => absurd h hbare⟩, hf⟩)
      have hbc : Both (fun t v => conforms v t = true) (args.map fun e => (synth tys e).1) vs :=
        Both.map_left (g := fun e => (synth tys e).1) (hb.imp fun _ _ h => h.1.1)
      obtain ⟨v, hv, _⟩ := fun_some hok hr.2 hbc (fun a ha => by obtain ⟨_, _, h⟩ := hb.right ha; exact h.2)
      have hg := good_ok (fun_sound hok hr.2 hbc _ hv)
      rw [h] at hg
      refine ⟨v, ?_, ?_⟩
      · rw [evalAll_call, ite_eq_right (by simp [hunseen])]
        exact List.mem_flatMap.2 ⟨_, hvs, by simpa using hv⟩
      · rcases conforms_bare hg with rfl | rfl
        · rfl
        · exfalso
          rcases funVal_int hv with ⟨hf, hall⟩ | hf
          · refine funTy_ints_not_bare hf (fun t ht => ?_) h
            simp only [List.mem_map] at ht
            obtain ⟨e, he, rfl⟩ := ht
            obtain ⟨a, ha, ⟨hca, hfa⟩, _⟩ := hb.left he
            have hai := hall a ha
            subst hai
            have hfo : f ≠ "format" := by rintro rfl; rcases hf with h | h | h | h <;> simp at h
            simp only [callOk, Bool.or_eq_true, beq_iff_eq, hfo, false_or, List.all_eq_true, List.mem_map,
              forall_exists_index, and_imp, forall_apply_eq_imp_iff₂] at hok
            rcases int_settled (hok e he) hca with h | h
            · exact h
            · cases hfa h
          · exact funTy_floor_not_bare hf h
    | cons s p =>
      obtain ⟨rfl, rfl, x, hx, hxp⟩ := funTy_at h
      have ha : args.length = 2 := by
        have := (funTy_said hr.2).2
        simpa [arityWrong] using this
      match hargs : args, hp, hr, hok, hx, ha with
      | [e0, e1], hp, hr, hok, hx, _ =>
        simp only [List.map_cons, List.map_nil, List.head?_cons, Option.some.injEq] at hx
        subst hx
        have hr0 : (synth tys e0).2 = false := by simpa using hr.1 e0 (by simp)
        have hr1 : (synth tys e1).2 = false := by simpa using hr.1 e1 (by simp)
        obtain ⟨x0, hx0, hxb⟩ := expr_bare tys vals henv hfull e0 (hp.1 e0 (by simp)) hr0 p hxp
        obtain ⟨x1, hx1, _⟩ := expr_some tys vals henv hfull e1 (hp.1 e1 (by simp)) hr1
        have hc1 := good_ok (expr_sound tys vals henv e1 (hp.1 e1 (by simp)) hr1 _ hx1)
        have hw := (funTy_said hr.2).1
        simp only [List.map_cons, List.map_nil, argsWrong, numericArg, wholeArg] at hw
        simp only [callOk, List.map_cons, List.map_nil] at hok
        have hs1 : (synth tys e1).1.settled = true := by simp_all
        have h1 := (count_int hs1 (by simp_all) (by simp_all) hc1).2
        subst h1
        refine ⟨.list [x0], ?_, [x0], rfl, x0, by simp, hxb⟩
        rw [evalAll_call, ite_eq_right (by simp [refusedUnseen])]
        refine List.mem_flatMap.2 ⟨.ok [x0, .int], ?_, by simp [funVal]⟩
        simp only [List.map_cons, List.map_nil, outcomesOfList, List.mem_flatMap]
        refine ⟨_, hx0, ?_⟩
        rw [Outcome.bind_ok]
        exact List.mem_map.2 ⟨.ok [.int], List.mem_flatMap.2 ⟨.ok .int, hx1, by simp⟩, rfl⟩
      | [], _, _, _, _, ha | [_], _, _, _, _, ha | _ :: _ :: _ :: _, _, _, _, _, ha => simp at ha
  | .unary op e, hp, hr, p, h => by
    rcases hse : synth tys e with ⟨te, re⟩
    rcases hut : unaryTy op te with ⟨u, ru⟩
    simp only [Expr.plain, hse, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hse, hut, Bool.or_eq_false_iff] at hr h
    obtain ⟨rfl, rfl⟩ := hr
    obtain ⟨rfl, rfl, rfl⟩ := unaryTy_bare hut h
    obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull e hp.1 (by simp [hse]) [] (by simp [hse])
    simp only [Value.BareAt] at hvb
    subst hvb
    refine ⟨.num .none, ?_, rfl⟩
    simp only [evalAll, List.mem_flatMap]
    exact ⟨_, hv, by simp [unaryVal]⟩
  | .binary op a b, hp, hr, p, h => by
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    rcases hbt : binTy op ta tb with ⟨t, rt⟩
    simp only [Expr.plain, hsa, hsb, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsa, hsb, hbt, Bool.or_eq_false_iff] at hr h
    obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hr
    obtain ⟨⟨hpa, hpb⟩, hc⟩ := hp
    obtain ⟨⟨hop, hta⟩, htb⟩ := hc.resolve_left (by simp)
    -- Each operand's run: a bare number where it is typed one.
    obtain ⟨va, hva, hca, hfa⟩ : ∃ v, .ok v ∈ evalAll vals a ∧ conforms v ta = true ∧
        (ta = .num (.known .none) → v = .num .none) := by
      by_cases hbare : ta = .num (.known .none)
      · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull a hpa (by simp [hsa]) [] (by simp [hsa, hbare])
        simp only [Value.BareAt] at hvb
        subst hvb hbare
        exact ⟨_, hv, by simp [conforms, Unit.sameQuantity], fun _ => rfl⟩
      · obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull a hpa (by simp [hsa])
        have hcv := good_ok (expr_sound tys vals henv a hpa (by simp [hsa]) _ hv)
        rw [hsa] at hcv
        exact ⟨v, hv, hcv, fun h => absurd h hbare⟩
    obtain ⟨vb, hvb, hcb, hfb⟩ : ∃ v, .ok v ∈ evalAll vals b ∧ conforms v tb = true ∧
        (tb = .num (.known .none) → v = .num .none) := by
      by_cases hbare : tb = .num (.known .none)
      · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull b hpb (by simp [hsb]) [] (by simp [hsb, hbare])
        simp only [Value.BareAt] at hvb
        subst hvb hbare
        exact ⟨_, hv, by simp [conforms, Unit.sameQuantity], fun _ => rfl⟩
      · obtain ⟨v, hv, _⟩ := expr_some tys vals henv hfull b hpb (by simp [hsb])
        have hcv := good_ok (expr_sound tys vals henv b hpb (by simp [hsb]) _ hv)
        rw [hsb] at hcv
        exact ⟨v, hv, hcv, fun h => absurd h hbare⟩
    by_cases hl : (op == "and" || op == "or") = true
    · have hb' : binTy op ta tb = (.bool, !ta.boolish || !tb.boolish) := by
        delta binTy; rw [ite_eq_left hl]
      rw [hbt] at hb'
      simp only [Prod.mk.injEq] at hb'
      obtain ⟨rfl, -⟩ := hb'
      exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
    · have hop' := op_of_plain hop hl
      obtain ⟨r, hr', _, hs⟩ := ab_binary_sound op hop' ta tb t va vb hta htb hbt hca hcb
      have hp0 : p = [] := by
        cases p with
        | nil => rfl
        | cons s p =>
          exfalso
          obtain ⟨_, hc, _⟩ := ab_binary_sound op hop' ta tb t va vb hta htb hbt hca hcb
          rcases at_compound h with ⟨e, rfl⟩ | ⟨fs, rfl⟩ | ⟨ts, rfl⟩ <;>
            cases r <;> simp_all [conforms, Value.isCompound]
      subst hp0
      simp only [Ty.at_nil, Option.some.injEq] at h
      subst h
      have hr'' := ab_binary_bare op hop' ta tb va vb hta htb hbt hca hcb hfa hfb
      refine ⟨.num .none, ?_, rfl⟩
      simp only [evalAll, List.mem_flatMap]
      refine ⟨_, hva, ?_⟩
      rw [Outcome.bind_ok, ite_eq_right hl, List.mem_flatMap]
      exact ⟨_, hvb, by simp [hr'']⟩
  | .cond c a b, hp, hr, p, h => by
    rcases hsc : synth tys c with ⟨tc, rc⟩
    rcases hsa : synth tys a with ⟨ta, ra⟩
    rcases hsb : synth tys b with ⟨tb, rb⟩
    simp only [Expr.plain, hsc, Bool.and_eq_true, Bool.or_eq_true] at hp
    simp only [synth, hsc, hsa, hsb, Bool.or_eq_false_iff, Bool.not_eq_false'] at hr h
    obtain ⟨⟨⟨rfl, rfl⟩, rfl⟩, hbool⟩ := hr
    obtain ⟨⟨⟨hpc, hpa⟩, hpb⟩, hc⟩ := hp
    have htc := hc.resolve_left (by simp)
    obtain ⟨vc, hvc, _⟩ := expr_some tys vals henv hfull c hpc (by simp [hsc])
    have hcc := good_ok (expr_sound tys vals henv c hpc (by simp [hsc]) _ hvc)
    rw [hsc] at hcc
    obtain ⟨rfl, rfl⟩ := boolish_ab htc hbool hcc
    rcases join_at p ta tb h with h | h
    · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull a hpa (by simp [hsa]) p (by simp [hsa, h])
      exact ⟨v, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hvc, by simp [hv]⟩, hvb⟩
    · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull b hpb (by simp [hsb]) p (by simp [hsb, h])
      exact ⟨v, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hvc, by simp [hv]⟩, hvb⟩
  | .entry root k, _, hr, p, h => by
    have he := henv (entryName root k)
    simp only [synth] at hr h
    cases ht : tys.lookup (entryName root k) with
    | none => simp [ht] at hr
    | some t =>
      simp only [ht] at h
      cases hv : vals.lookup (entryName root k) with
      | none => simp [ht, hv] at he
      | some v =>
        simp only [ht, hv] at he
        exact ⟨v, by simp [evalAll, hv], holds_bareAt p he (hfull _ v hv) h⟩
  | .slotAt i, hp, hr, p, h => by
    obtain ⟨s, t, hsi, ht, hst⟩ := slotAt_quiet hp hr
    rw [hst] at h
    have hpi := (slotAt_plain hp).1
    obtain ⟨v, hv, -⟩ := expr_some tys vals henv hfull i hpi (by simp [hsi])
    have hc := good_ok (expr_sound tys vals henv i hpi (by simp [hsi]) _ hv)
    rw [hsi] at hc
    obtain rfl := lit_value hc
    have he := henv (entryName "model" s)
    rw [ht] at he
    cases hw : vals.lookup (entryName "model" s) with
    | none => simp [hw] at he
    | some w =>
      simp only [hw] at he
      exact ⟨w, by simp only [evalAll, List.mem_flatMap]; exact ⟨_, hv, by simp [hw]⟩,
        holds_bareAt p he (hfull _ w hw) h⟩
  | .text hs, hp, _, p, h => by
    simp only [Expr.plain, Bool.and_eq_true, Bool.not_eq_true'] at hp
    rw [synth_text hp.2] at h
    exact absurd (at_scalar (by simp) (by simp) (by simp) h).2 (by simp)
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

/-- **A faithful run.** A plain part the check pass says nothing of has a
run that makes a value of its type, and a bare number where its type says
one. -/
theorem expr_faithful (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true)
    (hr : (synth tys e).2 = false) : ∃ v, .ok v ∈ evalAll vals e ∧ Faith (synth tys e).1 v ∧ v.Full := by
  by_cases hbare : (synth tys e).1 = .num (.known .none)
  · obtain ⟨v, hv, hvb⟩ := expr_bare tys vals henv hfull e hp hr [] (by simp [hbare])
    simp only [Value.BareAt] at hvb
    subst hvb
    exact ⟨_, hv, ⟨by simp [hbare, conforms, Unit.sameQuantity], fun _ => rfl⟩, .other rfl⟩
  · obtain ⟨v, hv, hf⟩ := expr_some tys vals henv hfull e hp hr
    exact ⟨v, hv, ⟨good_ok (expr_sound tys vals henv e hp hr _ hv), fun h => absurd h hbare⟩, hf⟩

end Fairlight
