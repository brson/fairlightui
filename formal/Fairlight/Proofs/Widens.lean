import Fairlight.Proofs.Held

/-!
# A value with whole numbers made bare

What the evaluator makes of an `if`, an index, a field and a call is held as
its type (`heldAs`), which makes some whole numbers in it bare and nothing
else (`widens_heldAs`). `Widens v w` says `w` is `v` so: each whole number in
`v` whole or bare in `w`, everything else alike.

Every reader but a count's, an id's and a carve's takes a whole number as a
bare one (`reads_widened`), and those three are held to whole numbers made
bare as they are to any other value, so a value the reader refuses it
refuses with some whole numbers made bare too (`accepts_widens`). That is what lets T2 find, of a
run, a value of the place's type at the place in the value before it was
held, and say the run is refused.
-/

namespace Fairlight

mutual

/-- `w` is `v` with some of its whole numbers made bare. -/
def Value.Widens : Value → Value → Prop
  | .int, w => w = .int ∨ w = .num .none
  | .list xs, .list ys => Value.WidensAll xs ys
  | .tuple xs, .tuple ys => Value.WidensAll xs ys
  | .record fs, .record gs => Value.WidensFields fs gs
  | .call f xs, .call g ys => f = g ∧ Value.WidensAll xs ys
  | .list _, _ | .tuple _, _ | .record _, _ | .call _ _, _ => False
  | v, w => v = w

/-- Each of `ys` is the one of `xs` in its place, so made. -/
def Value.WidensAll : List Value → List Value → Prop
  | [], [] => True
  | x :: xs, y :: ys => x.Widens y ∧ Value.WidensAll xs ys
  | _, _ => False

/-- Each field of `gs` is the one of `fs` in its place, of its name, so
made. -/
def Value.WidensFields : List (String × Value) → List (String × Value) → Prop
  | [], [] => True
  | (k, x) :: fs, (j, y) :: gs => k = j ∧ x.Widens y ∧ Value.WidensFields fs gs
  | _, _ => False

end

mutual

theorem Value.Widens.refl : (v : Value) → v.Widens v
  | .int => .inl rfl
  | .list xs => Value.WidensAll.refl xs
  | .tuple xs => Value.WidensAll.refl xs
  | .record fs => Value.WidensFields.refl fs
  | .call _ xs => ⟨rfl, Value.WidensAll.refl xs⟩
  | .num _ | .str _ | .bool | .colour | .finish | .material | .name _ | .nil => rfl

theorem Value.WidensAll.refl : (xs : List Value) → Value.WidensAll xs xs
  | [] => trivial
  | x :: xs => ⟨Value.Widens.refl x, Value.WidensAll.refl xs⟩

theorem Value.WidensFields.refl : (fs : List (String × Value)) → Value.WidensFields fs fs
  | [] => trivial
  | (_, x) :: fs => ⟨rfl, Value.Widens.refl x, Value.WidensFields.refl fs⟩

end

theorem Value.widens_num {u : Unit} {w : Value} (h : (Value.num u).Widens w) : w = .num u := by
  simp only [Value.Widens] at h; exact h.symm

theorem Value.Widens.list_inv {xs : List Value} {w : Value} (h : (Value.list xs).Widens w) :
    ∃ ys, w = .list ys ∧ Value.WidensAll xs ys := by
  cases w <;> simp_all [Value.Widens]

theorem Value.Widens.tuple_inv {xs : List Value} {w : Value} (h : (Value.tuple xs).Widens w) :
    ∃ ys, w = .tuple ys ∧ Value.WidensAll xs ys := by
  cases w <;> simp_all [Value.Widens]

theorem Value.Widens.record_inv {fs : List (String × Value)} {w : Value} (h : (Value.record fs).Widens w) :
    ∃ gs, w = .record gs ∧ Value.WidensFields fs gs := by
  cases w <;> simp_all [Value.Widens]

theorem Value.Widens.call_inv {f : String} {xs : List Value} {w : Value} (h : (Value.call f xs).Widens w) :
    ∃ ys, w = .call f ys ∧ Value.WidensAll xs ys := by
  cases w <;> simp_all [Value.Widens]

mutual

theorem Value.Widens.trans : (u v w : Value) → u.Widens v → v.Widens w → u.Widens w
  | .int, v, w, h1, h2 => by
    simp only [Value.Widens] at h1 ⊢
    rcases h1 with rfl | rfl
    · simpa [Value.Widens] using h2
    · exact .inr (Value.widens_num h2)
  | .list xs, v, w, h1, h2 => by
    obtain ⟨ys, rfl, h1⟩ := Value.Widens.list_inv h1
    obtain ⟨zs, rfl, h2⟩ := Value.Widens.list_inv h2
    exact Value.WidensAll.trans xs ys zs h1 h2
  | .tuple xs, v, w, h1, h2 => by
    obtain ⟨ys, rfl, h1⟩ := Value.Widens.tuple_inv h1
    obtain ⟨zs, rfl, h2⟩ := Value.Widens.tuple_inv h2
    exact Value.WidensAll.trans xs ys zs h1 h2
  | .record fs, v, w, h1, h2 => by
    obtain ⟨gs, rfl, h1⟩ := Value.Widens.record_inv h1
    obtain ⟨hs, rfl, h2⟩ := Value.Widens.record_inv h2
    exact Value.WidensFields.trans fs gs hs h1 h2
  | .call f xs, v, w, h1, h2 => by
    obtain ⟨ys, rfl, h1'⟩ := Value.Widens.call_inv h1
    obtain ⟨zs, rfl, h2'⟩ := Value.Widens.call_inv h2
    exact ⟨rfl, Value.WidensAll.trans xs ys zs h1' h2'⟩
  | .num _, v, w, h1, h2 | .str _, v, w, h1, h2 | .bool, v, w, h1, h2 | .colour, v, w, h1, h2
  | .finish, v, w, h1, h2 | .material, v, w, h1, h2 | .name _, v, w, h1, h2
  | .nil, v, w, h1, h2 => by
    simp only [Value.Widens] at h1; subst h1; exact h2

theorem Value.WidensAll.trans : (xs ys zs : List Value) → Value.WidensAll xs ys → Value.WidensAll ys zs →
    Value.WidensAll xs zs
  | [], [], [], _, _ => trivial
  | x :: xs, y :: ys, z :: zs, h1, h2 => ⟨Value.Widens.trans x y z h1.1 h2.1, Value.WidensAll.trans xs ys zs h1.2 h2.2⟩
  | [], _ :: _, _, h1, _ | _ :: _, [], _, h1, _ => by simp [Value.WidensAll] at h1
  | [], [], _ :: _, _, h2 | _ :: _, _ :: _, [], _, h2 => by simp [Value.WidensAll] at h2

theorem Value.WidensFields.trans : (fs gs hs : List (String × Value)) → Value.WidensFields fs gs →
    Value.WidensFields gs hs → Value.WidensFields fs hs
  | [], [], [], _, _ => trivial
  | (k, x) :: fs, (j, y) :: gs, (i, z) :: hs, h1, h2 =>
    ⟨h1.1.trans h2.1, Value.Widens.trans x y z h1.2.1 h2.2.1, Value.WidensFields.trans fs gs hs h1.2.2 h2.2.2⟩
  | [], _ :: _, _, h1, _ | _ :: _, [], _, h1, _ => by simp [Value.WidensFields] at h1
  | [], [], _ :: _, _, h2 | _ :: _, _ :: _, [], _, h2 => by simp [Value.WidensFields] at h2

end

mutual

/-- Widened, a value and one with some whole numbers made bare are one. -/
theorem Value.Widens.widened : (v w : Value) → v.Widens w → v.widened = w.widened
  | .int, w, h => by rcases h with rfl | rfl <;> simp
  | .list xs, w, h => by
    obtain ⟨ys, rfl, h⟩ := Value.Widens.list_inv h
    simp [Value.WidensAll.widened xs ys h]
  | .tuple xs, w, h => by
    obtain ⟨ys, rfl, h⟩ := Value.Widens.tuple_inv h
    simp [Value.WidensAll.widened xs ys h]
  | .record fs, w, h => by
    obtain ⟨gs, rfl, h⟩ := Value.Widens.record_inv h
    simp [Value.WidensFields.widened fs gs h]
  | .call f xs, w, h => by
    obtain ⟨ys, rfl, h'⟩ := Value.Widens.call_inv h
    simp [Value.WidensAll.widened xs ys h']
  | .num _, w, h | .str _, w, h | .bool, w, h | .colour, w, h | .finish, w, h | .material, w, h
  | .name _, w, h | .nil, w, h => by simp only [Value.Widens] at h; subst h; rfl

theorem Value.WidensAll.widened : (xs ys : List Value) → Value.WidensAll xs ys →
    xs.map Value.widened = ys.map Value.widened
  | [], [], _ => rfl
  | x :: xs, y :: ys, h => by
    simp [Value.Widens.widened x y h.1, Value.WidensAll.widened xs ys h.2]
  | [], _ :: _, h | _ :: _, [], h => by simp [Value.WidensAll] at h

theorem Value.WidensFields.widened : (fs gs : List (String × Value)) → Value.WidensFields fs gs →
    fs.map (fun p => (p.1, p.2.widened)) = gs.map (fun p => (p.1, p.2.widened))
  | [], [], _ => rfl
  | (k, x) :: fs, (j, y) :: gs, h => by
    obtain ⟨rfl, hx, h⟩ := h
    simp [Value.Widens.widened x y hx, Value.WidensFields.widened fs gs h]
  | [], _ :: _, h | _ :: _, [], h => by simp [Value.WidensFields] at h

end

/-- A whole number a value was made into is one it was. -/
theorem Value.Widens.int {v : Value} (h : v.Widens .int) : v = .int := by
  cases v <;> simp_all [Value.Widens]

theorem Value.Widens.name {v : Value} {n : String} (h : v.Widens (.name n)) : v = .name n := by
  cases v <;> simp_all [Value.Widens]

theorem Value.Widens.str {v : Value} {s : String} (h : v.Widens (.str s)) : v = .str s := by
  cases v <;> simp_all [Value.Widens]

theorem Value.Widens.to_list {v : Value} {ys : List Value} (h : v.Widens (.list ys)) :
    ∃ xs, v = .list xs ∧ Value.WidensAll xs ys := by
  cases v <;> simp_all [Value.Widens]

theorem Value.Widens.to_tuple {v : Value} {ys : List Value} (h : v.Widens (.tuple ys)) :
    ∃ xs, v = .tuple xs ∧ Value.WidensAll xs ys := by
  cases v <;> simp_all [Value.Widens]

theorem Value.Widens.to_record {v : Value} {gs : List (String × Value)} (h : v.Widens (.record gs)) :
    ∃ fs, v = .record fs ∧ Value.WidensFields fs gs := by
  cases v <;> simp_all [Value.Widens]

theorem idOk_tuple {ys : List Value} (h : idOk (.tuple ys) = true) :
    ∃ c, ys = [c, .int] ∧ (c matches .name _ | .str _) = true := by
  match ys, h with
  | [c, d], h => cases c <;> cases d <;> simp [idOk] at h ⊢
  | [], h | [_], h | _ :: _ :: _ :: _, h => simp [idOk] at h

/-- An id made of a value is an id made of it with no whole number made
bare: its index is whole, and nothing else in it is a number. -/
theorem idOk_widens {v u : Value} (h : v.Widens u) (hu : idOk u = true) : idOk v = true := by
  cases u with
  | name n => rw [Value.Widens.name h]; rfl
  | str s => rw [Value.Widens.str h]; rfl
  | tuple ys =>
    obtain ⟨c, rfl, hc⟩ := idOk_tuple hu
    obtain ⟨xs, rfl, hxs⟩ := Value.Widens.to_tuple h
    match xs, hxs with
    | [a, b], ⟨ha, hb, _⟩ =>
      rw [Value.Widens.int hb]
      cases c <;> simp at hc
      all_goals first | (obtain rfl := Value.Widens.str ha; rfl) | (obtain rfl := Value.Widens.name ha; rfl)
    | [], hxs | [_], hxs | _ :: _ :: _ :: _, hxs => simp [Value.WidensAll] at hxs
  | _ => simp [idOk] at hu

theorem carveField_widens {k : String} {x y : Value} (h : x.Widens y) (hy : carveField k y = true) :
    carveField k x = true := by
  by_cases hk : k = "by"
  · subst hk
    simp only [carveField, carveWant, partReads] at hy ⊢
    exact idOk_widens h hy
  · rw [← carveField_widened hk, Value.Widens.widened x y h, carveField_widened hk]; exact hy

theorem carveFields_widens : (fs gs : List (String × Value)) → Value.WidensFields fs gs →
    gs.all (fun p => carveField p.1 p.2) = true →
      fs.all (fun p => carveField p.1 p.2) = true ∧ fs.any (·.1 == "by") = gs.any (·.1 == "by")
  | [], [], _, _ => ⟨rfl, rfl⟩
  | (k, x) :: fs, (j, y) :: gs, h, hg => by
    obtain ⟨rfl, hx, h⟩ := h
    simp only [List.all_cons, Bool.and_eq_true] at hg
    obtain ⟨ih1, ih2⟩ := carveFields_widens fs gs h hg.2
    simp only [List.all_cons, List.any_cons, carveField_widens hx hg.1, ih1, ih2, Bool.true_and, and_self]
  | [], _ :: _, h, _ | _ :: _, [], h, _ => by simp [Value.WidensFields] at h

theorem carveOne_widens {v u : Value} (h : v.Widens u) (hu : carveOne u = true) : carveOne v = true := by
  cases u with
  | record gs =>
    obtain ⟨fs, rfl, hfs⟩ := Value.Widens.to_record h
    simp only [carveOne, Bool.and_eq_true] at hu ⊢
    obtain ⟨h1, h2⟩ := carveFields_widens fs gs hfs hu.1
    exact ⟨h1, h2 ▸ hu.2⟩
  | _ => simp [carveOne] at hu

theorem carveAll_widens : (xs ys : List Value) → Value.WidensAll xs ys →
    ys.all carveOne = true → xs.all carveOne = true ∧ xs.length = ys.length
  | [], [], _, _ => ⟨rfl, rfl⟩
  | x :: xs, y :: ys, h, hy => by
    obtain ⟨hx, h⟩ := h
    simp only [List.all_cons, Bool.and_eq_true] at hy
    obtain ⟨ih1, ih2⟩ := carveAll_widens xs ys h hy.2
    simp only [List.all_cons, carveOne_widens hx hy.1, ih1, Bool.true_and, List.length_cons, ih2, and_self]
  | [], _ :: _, h, _ | _ :: _, [], h, _ => by simp [Value.WidensAll] at h

/-- A carve, or a list of them, made of a value is one made of it with no
whole number made bare. -/
theorem reads_carve_widens {v u : Value} (h : v.Widens u) (hu : reads .carve u = true) : reads .carve v = true := by
  cases u with
  | list ys =>
    obtain ⟨xs, rfl, hxs⟩ := Value.Widens.to_list h
    simp only [reads, Bool.and_eq_true, decide_eq_true_eq] at hu ⊢
    obtain ⟨h1, h2⟩ := carveAll_widens xs ys hxs hu.2
    exact ⟨h2 ▸ hu.1, h1⟩
  | record gs =>
    obtain ⟨fs, rfl, _⟩ := Value.Widens.to_record h
    simp only [reads] at hu ⊢
    exact carveOne_widens h hu
  | _ => simp [reads, carveOne] at hu

/-- Every reader but a count's, an id's and a carve's reads a value with
its whole numbers made bare, so reads one so made as it reads it. -/
theorem accepts_eq_widens {w : Want} {v u : Value} (h : v.Widens u) (hw : ¬(w = .int ∨ w = .ident ∨ w = .carve)) :
    accepts w v = accepts w u := by
  have hw' : w ≠ .int ∧ w ≠ .ident ∧ w ≠ .carve :=
    ⟨fun e => hw (.inl e), fun e => hw (.inr (.inl e)), fun e => hw (.inr (.inr e))⟩
  simp only [accepts]
  rw [← reads_widened hw' v, Value.Widens.widened v u h, reads_widened hw' u]

/-- **What the reader refuses, it refuses with whole numbers made bare.** -/
theorem accepts_widens {w : Want} {v u : Value} (h : v.Widens u) (ha : accepts w v = false) :
    accepts w u = false := by
  cases w
  case int =>
    simp only [accepts, reads] at ha ⊢
    cases u <;> simp_all
    exact absurd (Value.Widens.int h) (by intro e; subst e; simp at ha)
  case ident =>
    simp only [accepts] at ha ⊢
    cases hu : reads .ident u
    · rfl
    · simp only [reads] at hu ha; rw [idOk_widens h hu] at ha; exact ha
  case carve =>
    simp only [accepts] at ha ⊢
    cases hu : reads .carve u
    · rfl
    · rw [reads_carve_widens h hu] at ha; exact ha
  all_goals rwa [← accepts_eq_widens h (by simp)]

/-! ## Into a value -/

theorem Value.WidensAll.get? : (xs ys : List Value) → Value.WidensAll xs ys → {i : Nat} → {x : Value} →
    xs[i]? = some x → ∃ y, ys[i]? = some y ∧ x.Widens y
  | x :: _, y :: _, h, 0, _, hx => by
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hx ⊢
    subst hx; exact ⟨y, rfl, h.1⟩
  | _ :: xs, _ :: ys, h, i + 1, _, hx => by
    simp only [List.getElem?_cons_succ] at hx ⊢
    exact Value.WidensAll.get? xs ys h.2 hx
  | [], _, _, _, _, hx => by simp at hx
  | _ :: _, [], h, _, _, _ => by simp [Value.WidensAll] at h

theorem Value.WidensAll.mem {xs ys : List Value} (h : Value.WidensAll xs ys) {x : Value} (hx : x ∈ xs) :
    ∃ y ∈ ys, x.Widens y := by
  obtain ⟨i, hi⟩ := List.mem_iff_getElem?.1 hx
  obtain ⟨y, hy, hw⟩ := h.get? xs ys hi
  exact ⟨y, List.mem_of_getElem? hy, hw⟩

theorem Value.WidensFields.lookup : (fs gs : List (String × Value)) → Value.WidensFields fs gs → {k : String} →
    {x : Value} → fs.lookup k = some x → ∃ y, gs.lookup k = some y ∧ x.Widens y
  | (j, x) :: fs, (i, y) :: gs, h, k, z, hx => by
    obtain ⟨rfl, hxy, h⟩ := h
    simp only [List.lookup_cons] at hx ⊢
    split at hx
    · cases hx; exact ⟨y, rfl, hxy⟩
    · exact Value.WidensFields.lookup fs gs h hx
  | [], _, _, _, _, hx => by simp at hx
  | _ :: _, [], h, _, _, _ => by simp [Value.WidensFields] at h

/-- A list with one element made into one it widens to. -/
theorem Value.WidensAll.set : (as : List Value) → {i : Nat} → {a a' : Value} → as[i]? = some a → a'.Widens a →
    Value.WidensAll (as.set i a') as ∧ (as.set i a')[i]? = some a'
  | b :: as, 0, a, a', hi, hw => by
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
    subst hi
    exact ⟨⟨hw, Value.WidensAll.refl as⟩, rfl⟩
  | b :: as, i + 1, a, a', hi, hw => by
    simp only [List.getElem?_cons_succ] at hi
    obtain ⟨h, h'⟩ := Value.WidensAll.set as hi hw
    exact ⟨⟨Value.Widens.refl b, h⟩, by simpa using h'⟩
  | [], _, _, _, hi, _ => by simp at hi

/-- A record with the field of one name made into one it widens to. -/
theorem Value.WidensFields.replace {k : String} {x x' : Value} (hw : x'.Widens x) :
    (kvs : List (String × Value)) → (kvs.map Prod.fst).Nodup → kvs.lookup k = some x →
    Value.WidensFields (kvs.map fun p => if p.1 = k then (p.1, x') else p) kvs ∧
      (kvs.map fun p => if p.1 = k then (p.1, x') else p).lookup k = some x'
  | [], _, h => by simp at h
  | (j, y) :: kvs, hn, h => by
    simp only [List.map_cons, List.nodup_cons, List.mem_map] at hn
    by_cases hj : j = k
    · subst hj
      simp only [List.lookup_cons, beq_self_eq_true, Option.some.injEq] at h
      subst h
      have hrest : (kvs.map fun p => if p.1 = j then (p.1, x') else p) = kvs := by
        conv => rhs; rw [← List.map_id kvs]
        apply List.map_congr_left
        intro p hp
        have : p.1 ≠ j := fun he => hn.1 ⟨p, hp, he⟩
        simp [this]
      rw [List.map_cons, ite_eq_left rfl, hrest]
      refine ⟨⟨rfl, hw, Value.WidensFields.refl kvs⟩, ?_⟩
      simp
    · have hk : (k == j) = false := beq_false_of_ne (Ne.symm hj)
      simp only [List.lookup_cons, hk] at h
      obtain ⟨h1, h2⟩ := Value.WidensFields.replace hw kvs hn.2 h
      rw [List.map_cons, ite_eq_right hj]
      refine ⟨⟨rfl, Value.Widens.refl y, h1⟩, ?_⟩
      simpa [List.lookup_cons, hk] using h2

/-! ## Held as a type -/

theorem heldAsArgs_widens : (xs : List Value) → (ts : Tys) → xs.length = ts.length →
    (∀ x ∈ xs, ∀ t, x.Widens (heldAs x t)) → Value.WidensAll xs (heldAsArgs xs ts)
  | [], .nil, _, _ => trivial
  | x :: xs, .cons t ts, hl, h =>
    ⟨h x List.mem_cons_self t, heldAsArgs_widens xs ts (by simpa [Tys.length] using hl)
      (fun y hy => h y (List.mem_cons_of_mem _ hy))⟩
  | [], .cons _ _, hl, _ | _ :: _, .nil, hl, _ => by simp [Tys.length] at hl

theorem widensFields_map {fs : List (String × Value)} {g : String → Value → Value}
    (h : ∀ p ∈ fs, p.2.Widens (g p.1 p.2)) : Value.WidensFields fs (fs.map fun p => (p.1, g p.1 p.2)) := by
  induction fs with
  | nil => trivial
  | cons p fs ih =>
    obtain ⟨k, x⟩ := p
    exact ⟨rfl, h _ List.mem_cons_self, ih fun q hq => h q (List.mem_cons_of_mem _ hq)⟩

theorem widensAll_map {xs : List Value} {g : Value → Value} (h : ∀ x ∈ xs, x.Widens (g x)) :
    Value.WidensAll xs (xs.map g) := by
  induction xs with
  | nil => trivial
  | cons x xs ih => exact ⟨h x List.mem_cons_self, ih fun y hy => h y (List.mem_cons_of_mem _ hy)⟩

/-- **Holding a value as a type makes some of its whole numbers bare**, and
nothing else. -/
theorem widens_heldAs (v : Value) (t : Ty) : v.Widens (heldAs v t) := by
  rw [heldAs.eq_def]
  split
  · exact Value.Widens.refl v
  · split
    · exact .inr rfl
    · exact .inr rfl
    · split
      · exact Value.Widens.refl v
      · cases h : heldAsAny v _ _ with
        | none => exact Value.Widens.refl v
        | some w =>
          obtain ⟨m, hm, rfl⟩ := heldAsAny_eq v _ _ w h
          have := Tys.sizeOf_lt_of_mem _ hm
          simpa using widens_heldAs v m
    · rename_i xs e _
      show Value.WidensAll _ _
      exact widensAll_map fun x hx => by
        have := List.sizeOf_lt_of_mem hx
        exact widens_heldAs x e
    · rename_i xs ts _
      split
      · rename_i hl
        show Value.Widens (.tuple xs) (.tuple _)
        simp only [Value.Widens]
        exact heldAsArgs_widens xs ts (by simpa using hl) fun x hx u => by
          have := List.sizeOf_lt_of_mem hx
          exact widens_heldAs x u
      · exact Value.Widens.refl _
    · rename_i fs wanted _
      show Value.WidensFields _ _
      refine widensFields_map (g := fun k x => heldAsField x k wanted) fun p hp => ?_
      have := List.sizeOf_lt_of_mem hp
      rcases heldAsField_eq p.2 p.1 wanted with h | ⟨u, h⟩ <;> rw [h]
      · exact Value.Widens.refl _
      · have : sizeOf p.2 < sizeOf p := by cases p; simp; omega
        exact widens_heldAs p.2 u
    · rename_i f xs g ts _
      split
      · rename_i hl
        simp only [Bool.and_eq_true, beq_iff_eq] at hl
        exact ⟨rfl, heldAsArgs_widens xs ts (by simpa using hl.2) fun x hx u => by
          have := List.sizeOf_lt_of_mem hx
          exact widens_heldAs x u⟩
      · exact Value.Widens.refl _
    · exact Value.Widens.refl _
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
