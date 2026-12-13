import Fairlight.Derive.Core

/-!
# Derivations: the laws

Of the calculus in `Core.lean` -- scalars, `let`, `if`, `and` and `or`,
builtins, lists, records, indexing, fields and loops -- for every operator
semantics:

- `erasure`: a traced evaluation makes the values an untraced one does;
- `replay_law`: a derivation makes its value again;
- `local_edits`: replaying with literals edited makes what the edited
  program makes, where both make something;
- `replay_congr`: a replay reads nothing but the leaves, and
  `elements_congr` and `keys_congr`, finding a container's parts and a
  record's names reads nothing but what decides its shape;
- `completeness`: editing literals that are not leaves leaves the value as
  it was, whenever the edited program makes one.

The replay and local-edit laws are proved of a stronger invariant, `Made`
and `Agrees`, that holds part by part to any depth: a loop binds each
element of a list with the derivation `elements` gives it, and a field is
read with the one it gives the record, so what is true of a container must
be true of what it holds, and of a record's names. Completeness is the corollary of
the other three.
-/

namespace Fairlight.Derive

variable {L V : Type} (O : Ops L V) (inp : Nat → Option V)

/-- The names, without how each value was made. -/
def strip (ρ : List (String × (V × Deriv L V))) : List (String × V) :=
  ρ.map fun p => (p.1, p.2.1)

theorem lookup_strip (n : String) :
    (ρ : List (String × (V × Deriv L V))) → (strip ρ).lookup n = (ρ.lookup n).map Prod.fst
  | [] => rfl
  | (m, x) :: ρ => by
    have ih := lookup_strip n ρ
    simp only [strip] at ih
    by_cases h : n = m
    · subst h; simp [strip, List.lookup]
    · have hb : (n == m) = false := by simp [h]
      simp [strip, List.lookup, hb, ih]

/-! ## Erasure -/

theorem strip_bindLoop (item : String) (pos : Option String) (x p : V × Deriv L V)
    (ρ : List (String × (V × Deriv L V))) :
    strip (bindLoop item pos x p ρ) = bindLoop item pos x.1 p.1 (strip ρ) := by
  cases pos <;> rfl

/-- A loop traced makes, element by element, what it makes untraced. -/
theorem loop_erasure (body : Expr L)
    (ih : ∀ ρ, (evalT O inp ρ body).map Prod.fst = eval O inp (strip ρ) body)
    (item : String) (pos : Option String) (ρ : List (String × (V × Deriv L V))) :
    (i : Nat) → (traced : List (V × Deriv L V)) → (xs : List V) → traced.map Prod.fst = xs →
    (loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ i traced).map
      (List.map Prod.fst) = loop (fun ρ' => eval O inp ρ' body) item pos O.ofNat (strip ρ) i xs
  | _, [], [], _ => rfl
  | i, t :: ts, x :: xs, h => by
    simp only [List.map_cons, List.cons.injEq] at h
    obtain ⟨rfl, h⟩ := h
    have rest := loop_erasure body ih item pos ρ (i + 1) ts xs h
    have here : eval O inp (bindLoop item pos t.1 (O.ofNat i) (strip ρ)) body =
        (evalT O inp (bindLoop item pos t (O.ofNat i, .position i) ρ) body).map Prod.fst := by
      rw [ih, strip_bindLoop]
    simp only [loop]
    rw [← rest, here]
    cases evalT O inp (bindLoop item pos t (O.ofNat i, .position i) ρ) body <;>
      cases loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ (i + 1) ts <;> rfl
  | _, [], _ :: _, h => by simp at h
  | _, _ :: _, [], h => by simp at h

@[simp] theorem map_fst_pair (o : Option V) (f : V → Deriv L V) :
    Option.map (Prod.fst ∘ fun v => (v, f v)) o = o := by cases o <;> rfl

@[simp] theorem map_fst_rederived (o : Option (V × Deriv L V)) (f : Deriv L V → Deriv L V) :
    Option.map (Prod.fst ∘ fun p : V × Deriv L V => (p.1, f p.2)) o = o.map Prod.fst := by cases o <;> rfl

theorem erasure : (e : Expr L) → (ρ : List (String × (V × Deriv L V))) →
    (evalT O inp ρ e).map Prod.fst = eval O inp (strip ρ) e
  | .lit _ _, _ => rfl
  | .input k, _ => by simp [evalT, eval, Option.map_map]
  | .name n, ρ => by
    simp only [evalT, eval, lookup_strip]
    cases ρ.lookup n <;> rfl
  | .un op a, ρ => by
    simp only [evalT, eval, ← erasure a ρ]
    cases evalT O inp ρ a with
    | none => rfl
    | some x => simp [Option.map_map]
  | .bin op a b, ρ => by
    simp only [evalT, eval, ← erasure a ρ, ← erasure b ρ]
    cases evalT O inp ρ a <;> cases evalT O inp ρ b <;> simp [Option.map_map]
  | .logic k a b, ρ => by
    simp only [evalT, eval, ← erasure a ρ, ← erasure b ρ]
    cases evalT O inp ρ a with
    | none => rfl
    | some x =>
      simp only [Option.map_some]
      cases O.bool x.1 with
      | none => rfl
      | some bx =>
        by_cases h : bx = k
        · simp [h]
        · simp only [h, ite_false]
          cases evalT O inp ρ b with
          | none => rfl
          | some y => simp only [Option.map_some, Option.map_map]; cases O.bool y.1 <;> rfl
  | .cond c a b, ρ => by
    simp only [evalT, eval, ← erasure c ρ, ← erasure a ρ, ← erasure b ρ]
    cases evalT O inp ρ c with
    | none => rfl
    | some x =>
      simp only [Option.map_some]
      cases O.bool x.1 with
      | none => rfl
      | some t => cases t <;> simp [Option.map_map]
  | .letIn n v body, ρ => by
    simp only [evalT, eval, ← erasure v ρ]
    cases evalT O inp ρ v with
    | none => rfl
    | some x =>
      simp only [Option.map_some]
      have := erasure body ((n, x) :: ρ)
      simpa [strip] using this
  | .nil, _ => rfl
  | .cons a rest, ρ => by
    simp only [evalT, eval, ← erasure a ρ, ← erasure rest ρ]
    cases evalT O inp ρ a <;> cases evalT O inp ρ rest <;> simp [Option.map_map] <;> rfl
  | .index l i, ρ => by
    simp only [evalT, eval, ← erasure l ρ, ← erasure i ρ]
    cases evalT O inp ρ l <;> cases evalT O inp ρ i <;> simp
    rename_i lv iv
    cases O.items lv.1 <;> cases O.index iv.1 <;> simp
  | .each item pos l body, ρ => by
    simp only [evalT, eval, ← erasure l ρ]
    cases evalT O inp ρ l with
    | none => rfl
    | some lv =>
      simp only [Option.map_some]
      cases O.items lv.1 with
      | none => rfl
      | some xs =>
        simp only
        have h := loop_erasure O inp body (fun ρ => erasure body ρ) item pos ρ 0
          (xs.zipIdx.map fun (x, i) => (x, element O lv.2 i)) xs (by simp [List.map_map, Function.comp_def])
        rw [← h]
        cases loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ 0
          (xs.zipIdx.map fun (x, i) => (x, element O lv.2 i)) <;> rfl
  | .record ks fields, ρ => by
    simp only [evalT, eval, ← erasure fields ρ]
    cases evalT O inp ρ fields with
    | none => rfl
    | some x => simp only [Option.map_some]; cases O.items x.1 <;> rfl
  | .field r k, ρ => by
    simp only [evalT, eval, ← erasure r ρ]
    cases evalT O inp ρ r with
    | none => rfl
    | some x =>
      simp only [Option.map_some]
      rcases O.entries x.1 with _ | ⟨ks, vs⟩
      · rfl
      · simp only
        cases findKey k ks with
        | none => rfl
        | some n => simp only [Option.bind_some]; cases vs[n]? <;> rfl
  | .call f args, ρ => by
    simp only [evalT, eval, ← erasure args ρ]
    cases evalT O inp ρ args with
    | none => rfl
    | some x => simp only [Option.map_some]; cases (O.items x.1).bind (O.call f) <;> rfl

/-! ## Congruence -/

/-- What decides a list's shape can change what it holds too. -/
theorem shape_sub : (d : Deriv L V) → ∀ s ∈ shape d, s ∈ leaves d
  | .lit _ _ => by simp [shape, leaves]
  | .input _ => by simp [shape, leaves]
  | .name d => by simpa [shape, leaves] using shape_sub d
  | .un _ _ => by simp [shape, leaves]
  | .bin _ _ _ => by simp [shape, leaves]
  | .decided _ _ => by simp [shape, leaves]
  | .logic _ _ _ => by simp [shape, leaves]
  | .cond t _ b => by
    intro s hs; simp only [shape, leaves, List.mem_append] at hs ⊢
    exact hs.imp id (shape_sub b s)
  | .nil => by simp [shape]
  | .cons h t => by
    intro s hs; simp only [shape, leaves, List.mem_append] at hs ⊢
    exact .inr (shape_sub t s hs)
  | .index l i n f => by
    intro s hs; simp only [shape, leaves, List.mem_append] at hs ⊢
    rcases hs with (hs | hs) | hs
    · exact .inl (.inl (shape_sub f s hs))
    · exact .inl (.inr hs)
    · exact .inr hs
  | .each l b => by
    intro s hs; simp only [shape, leaves, List.mem_append] at hs ⊢
    exact hs.imp id (shape_sub b s)
  | .position _ => by simp [shape, leaves]
  | .elem _ _ => by simp [shape, leaves]
  | .record _ f => by simpa [shape, leaves] using shape_sub f
  | .field r _ _ f => by
    intro s hs; simp only [shape, leaves, List.mem_append] at hs ⊢
    exact hs.imp (shape_sub f s) id
  | .call _ _ => by simp [shape, leaves]

mutual

/-- A replay reads nothing but its derivation's leaves. -/
theorem replay_congr (σ τ : Edit L) : (d : Deriv L V) → (∀ s ∈ leaves d, σ s = τ s) →
    replay O σ d = replay O τ d
  | .lit s _, h => by simp [replay, h s (by simp [leaves])]
  | .input _, _ => by simp [replay]
  | .name d, h => by simp only [replay]; exact replay_congr σ τ d (by simpa [leaves] using h)
  | .un _ a, h => by simp only [replay, replay_congr σ τ a (by simpa [leaves] using h)]
  | .bin _ a b, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, replay_congr σ τ a (fun s hs => h s (.inl hs)), replay_congr σ τ b (fun s hs => h s (.inr hs))]
  | .decided _ a, h => by simp only [replay, replay_congr σ τ a (by simpa [leaves] using h)]
  | .logic _ a b, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, replay_congr σ τ a (fun s hs => h s (.inl hs)), replay_congr σ τ b (fun s hs => h s (.inr hs))]
  | .cond t _ b, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, replay_congr σ τ t (fun s hs => h s (.inl hs)), replay_congr σ τ b (fun s hs => h s (.inr hs))]
  | .nil, _ => by simp [replay]
  | .cons a t, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, replay_congr σ τ a (fun s hs => h s (.inl hs)), replay_congr σ τ t (fun s hs => h s (.inr hs))]
  | .index l i _ f, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, replay_congr σ τ i (fun s hs => h s (.inl (.inr hs))),
      elements_congr σ τ l (fun s hs => h s (.inr hs)), replay_congr σ τ f (fun s hs => h s (.inl (.inl hs)))]
  | .each l b, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, elements_congr σ τ l (fun s hs => h s (.inl hs)),
      elements_congr σ τ b (fun s hs => h s (.inr (shape_sub b s hs))), replay_congr σ τ b (fun s hs => h s (.inr hs))]
  | .position _, _ => by simp [replay]
  | .elem d _, h => by simp only [replay, replay_congr σ τ d (by simpa [leaves] using h)]
  | .record _ f, h => by simp only [replay, replay_congr σ τ f (by simpa [leaves] using h)]
  | .field r _ _ f, h => by
    simp only [leaves, List.mem_append] at h
    simp only [replay, keys_congr σ τ r (fun s hs => h s (.inr hs)),
      elements_congr σ τ r (fun s hs => h s (.inr hs)), replay_congr σ τ f (fun s hs => h s (.inl hs))]
  | .call _ a, h => by simp only [replay, replay_congr σ τ a (by simpa [leaves] using h)]
termination_by d => (sizeOf d, 0)

/-- What a list's elements are read as reads nothing but what decides its
shape. -/
theorem elements_congr (σ τ : Edit L) : (d : Deriv L V) → (∀ s ∈ shape d, σ s = τ s) →
    elements O σ d = elements O τ d
  | .nil, _ => by simp [elements]
  | .cons _ t, h => by simp only [elements, elements_congr σ τ t (by simpa [shape] using h)]
  | .name d, h => by simp only [elements]; exact elements_congr σ τ d (by simpa [shape] using h)
  | .cond t _ b, h => by
    simp only [shape, List.mem_append] at h
    simp only [elements, replay_congr σ τ t (fun s hs => h s (.inl hs)), elements_congr σ τ b (fun s hs => h s (.inr hs))]
  | .index l i _ f, h => by
    simp only [shape, List.mem_append] at h
    simp only [elements, replay_congr σ τ i (fun s hs => h s (.inl (.inr hs))),
      elements_congr σ τ l (fun s hs => h s (.inr hs)), elements_congr σ τ f (fun s hs => h s (.inl (.inl hs)))]
  | .each l b, h => by
    simp only [shape, List.mem_append] at h
    simp only [elements, elements_congr σ τ l (fun s hs => h s (.inl hs)), elements_congr σ τ b (fun s hs => h s (.inr hs))]
  | .lit s l, h => by simp only [elements, replay_congr σ τ (.lit s l) (by simpa [shape] using h)]
  | .input v, h => by simp only [elements, replay_congr σ τ (.input v) (by simpa [shape] using h)]
  | .un op a, h => by simp only [elements, replay_congr σ τ (.un op a) (by simpa [shape] using h)]
  | .bin op a b, h => by simp only [elements, replay_congr σ τ (.bin op a b) (by simpa [shape] using h)]
  | .decided k a, h => by simp only [elements, replay_congr σ τ (.decided k a) (by simpa [shape] using h)]
  | .logic k a b, h => by simp only [elements, replay_congr σ τ (.logic k a b) (by simpa [shape] using h)]
  | .position n, h => by simp only [elements, replay_congr σ τ (.position n) (by simpa [shape] using h)]
  | .elem d n, h => by simp only [elements, replay_congr σ τ (.elem d n) (by simpa [shape] using h)]
  | .record _ f, h => by simp only [elements]; exact elements_congr σ τ f (by simpa [shape] using h)
  | .field r _ _ f, h => by
    simp only [shape, List.mem_append] at h
    simp only [elements, keys_congr σ τ r (fun s hs => h s (.inr hs)),
      elements_congr σ τ r (fun s hs => h s (.inr hs)), elements_congr σ τ f (fun s hs => h s (.inl hs))]
  | .call f a, h => by simp only [elements, replay_congr σ τ (.call f a) (by simpa [shape] using h)]
termination_by d => (sizeOf d, 1)

/-- What a record's names are read as reads nothing but what decides its
shape. -/
theorem keys_congr (σ τ : Edit L) : (d : Deriv L V) → (∀ s ∈ shape d, σ s = τ s) →
    keys O σ d = keys O τ d
  | .nil, _ | .cons _ _, _ | .each _ _, _ | .record _ _, _ => by simp [keys]
  | .name d, h => by simp only [keys]; exact keys_congr σ τ d (by simpa [shape] using h)
  | .cond t _ b, h => by
    simp only [shape, List.mem_append] at h
    simp only [keys, replay_congr σ τ t (fun s hs => h s (.inl hs)), keys_congr σ τ b (fun s hs => h s (.inr hs))]
  | .index l i _ f, h => by
    simp only [shape, List.mem_append] at h
    simp only [keys, replay_congr σ τ i (fun s hs => h s (.inl (.inr hs))),
      elements_congr σ τ l (fun s hs => h s (.inr hs)), keys_congr σ τ f (fun s hs => h s (.inl (.inl hs)))]
  | .field r _ _ f, h => by
    simp only [shape, List.mem_append] at h
    simp only [keys, keys_congr σ τ r (fun s hs => h s (.inr hs)),
      elements_congr σ τ r (fun s hs => h s (.inr hs)), keys_congr σ τ f (fun s hs => h s (.inl hs))]
  | .lit s l, h => by simp only [keys, replay_congr σ τ (.lit s l) (by simpa [shape] using h)]
  | .input v, h => by simp only [keys, replay_congr σ τ (.input v) (by simpa [shape] using h)]
  | .un op a, h => by simp only [keys, replay_congr σ τ (.un op a) (by simpa [shape] using h)]
  | .bin op a b, h => by simp only [keys, replay_congr σ τ (.bin op a b) (by simpa [shape] using h)]
  | .decided k a, h => by simp only [keys, replay_congr σ τ (.decided k a) (by simpa [shape] using h)]
  | .logic k a b, h => by simp only [keys, replay_congr σ τ (.logic k a b) (by simpa [shape] using h)]
  | .position n, h => by simp only [keys, replay_congr σ τ (.position n) (by simpa [shape] using h)]
  | .elem d n, h => by simp only [keys, replay_congr σ τ (.elem d n) (by simpa [shape] using h)]
  | .call f a, h => by simp only [keys, replay_congr σ τ (.call f a) (by simpa [shape] using h)]
termination_by d => (sizeOf d, 2)

end

/-! ## Replay -/

/-- A derivation whose parts, if it made a container, are read off what it
made: none of the forms that build or choose one. -/
def Deriv.opaque : Deriv L V → Bool
  | .lit .. | .input _ | .un .. | .bin .. | .decided .. | .logic .. | .position _ | .elem .. | .call .. => true
  | _ => false

theorem elements_opaque (σ : Edit L) (d : Deriv L V) (h : d.opaque) :
    elements O σ d = (replay O σ d).bind fun v => (O.parts v).map fun xs => (List.range xs.length).map (.elem d) := by
  cases d <;> simp_all [Deriv.opaque, elements] <;> split <;> simp_all

theorem keys_opaque (σ : Edit L) (d : Deriv L V) (h : d.opaque) :
    keys O σ d = (replay O σ d).bind fun v => (O.entries v).map Prod.fst := by
  cases d <;> simp_all [Deriv.opaque, keys] <;> split <;> simp_all

theorem Ops.parts_list (xs : List V) : O.parts (O.list xs) = some xs := O.parts_items _ _ (O.items_list xs)

theorem replay_elem (σ : Edit L) (d : Deriv L V) (i : Nat) :
    replay O σ (.elem d i) = (replay O σ d).bind fun v => (O.parts v).bind (·[i]?) := by
  simp only [replay]; cases replay O σ d <;> rfl

theorem replay_chain (σ : Edit L) : (bs : List (Deriv L V)) →
    replay O σ (chain bs) = (bs.mapM (replay O σ)).map O.list
  | [] => by simp [chain, replay]
  | b :: bs => by
    simp only [chain, replay, replay_chain σ bs, List.mapM_cons]
    cases replay O σ b <;> cases bs.mapM (replay O σ) <;> simp [O.items_list]

theorem elements_chain (σ : Edit L) : (bs : List (Deriv L V)) → elements O σ (chain bs) = some bs
  | [] => by simp [chain, elements]
  | b :: bs => by simp [chain, elements, elements_chain σ bs]

/-- A derivation makes `v` again, and, to depth `n`, a record's names are
the ones `keys` gives, and each part of a container is made again by the
derivation `elements` gives it. -/
def Made : Nat → Deriv L V → V → Prop
  | 0, d, v => replay O Edit.none d = some v
  | n + 1, d, v => replay O Edit.none d = some v ∧
    (∀ ks vs, O.entries v = some (ks, vs) → keys O Edit.none d = some ks) ∧ ∀ xs, O.parts v = some xs →
    ∃ ds, elements O Edit.none d = some ds ∧ ds.length = xs.length ∧
      ∀ i (h₁ : i < ds.length) (h₂ : i < xs.length), Made n ds[i] xs[i]

theorem Made.replay : {n : Nat} → {d : Deriv L V} → {v : V} → Made O n d v → replay O Edit.none d = some v
  | 0, _, _, h => h
  | _ + 1, _, _, h => h.1

/-- An opaque derivation that makes a value makes its elements too, to any
depth. -/
theorem made_opaque : (n : Nat) → (d : Deriv L V) → (v : V) → d.opaque →
    replay O Edit.none d = some v → Made O n d v
  | 0, _, _, _, h => h
  | n + 1, d, v, hd, h => by
    refine ⟨h, fun ks vs hkv => by rw [keys_opaque O _ d hd, h]; simp [hkv],
      fun xs hxs => ⟨(List.range xs.length).map (.elem d),
      by rw [elements_opaque O _ d hd, h]; simp [hxs], by simp, ?_⟩⟩
    intro i h₁ h₂
    simp only [List.getElem_map, List.getElem_range]
    exact made_opaque n (.elem d i) xs[i] rfl (by simp [replay_elem, h, hxs])

/-- Two derivations that replay and give elements alike are made alike. -/
theorem made_of_same {n : Nat} {d e : Deriv L V} {v : V}
    (hr : replay O Edit.none e = replay O Edit.none d) (he : elements O Edit.none e = elements O Edit.none d)
    (hk : keys O Edit.none e = keys O Edit.none d) (h : Made O n d v) : Made O n e v := by
  cases n with
  | zero => exact hr.trans h
  | succ n =>
    exact ⟨hr.trans h.1, fun ks vs hkv => by rw [hk]; exact h.2.1 ks vs hkv, fun xs hxs => by rw [he]; exact h.2.2 xs hxs⟩

/-- Every name holds a value its derivation makes, to any depth. -/
def EnvMade (ρ : List (String × (V × Deriv L V))) : Prop :=
  ∀ m x, ρ.lookup m = some x → ∀ n, Made O n x.2 x.1

theorem EnvMade.cons {ρ : List (String × (V × Deriv L V))} (hρ : EnvMade O ρ) (m : String)
    (x : V × Deriv L V) (hx : ∀ n, Made O n x.2 x.1) : EnvMade O ((m, x) :: ρ) := by
  intro k y hy
  by_cases hk : k = m
  · subst hk; simp [List.lookup] at hy; subst hy; exact hx
  · have hb : (k == m) = false := by simp [hk]
    simp [List.lookup, hb] at hy; exact hρ k y hy

theorem EnvMade.bindLoop {ρ : List (String × (V × Deriv L V))} (hρ : EnvMade O ρ) (item : String)
    (pos : Option String) (x p : V × Deriv L V) (hx : ∀ n, Made O n x.2 x.1) (hp : ∀ n, Made O n p.2 p.1) :
    EnvMade O (bindLoop item pos x p ρ) := by
  cases pos with
  | none => exact hρ.cons O item x hx
  | some q => exact (hρ.cons O item x hx).cons O q p hp

/-- The part `element` traces of a container a derivation made is made by
it. -/
theorem made_element {d : Deriv L V} {v : V} {xs : List V} (h : ∀ n, Made O n d v)
    (hxs : O.parts v = some xs) (i : Nat) (hi : i < xs.length) :
    (∀ n, Made O n (element O d i) xs[i]) ∧ ∃ ds, elements O Edit.none d = some ds ∧
      ds.length = xs.length ∧ ∃ h : i < ds.length, element O d i = ds[i] := by
  obtain ⟨ds, hds, hlen, _⟩ := (h 1).2.2 xs hxs
  have hi' : i < ds.length := by omega
  have he : element O d i = ds[i] := by simp [element, hds, List.getElem?_eq_getElem hi']
  refine ⟨fun n => ?_, ds, hds, hlen, hi', he⟩
  obtain ⟨ds', hds', _, hmade⟩ := (h (n + 1)).2.2 xs hxs
  rw [hds] at hds'; cases hds'
  rw [he]; exact hmade i (by omega) hi

theorem made_all_opaque {d : Deriv L V} {v : V} (hd : d.opaque) (h : replay O Edit.none d = some v) :
    ∀ n, Made O n d v := fun n => made_opaque O n d v hd h

theorem mapM_replay (σ : Edit L) : (made : List (V × Deriv L V)) → (∀ y ∈ made, replay O σ y.2 = some y.1) →
    (made.map Prod.snd).mapM (replay O σ) = some (made.map Prod.fst)
  | [], _ => rfl
  | y :: ys, h => by
    simp only [List.map_cons, List.mapM_cons, h y (by simp), mapM_replay σ ys (fun z hz => h z (by simp [hz]))]
    rfl

/-- What a loop makes, element by element, its bodies make again. -/
theorem loop_made (body : Expr L)
    (ih : ∀ ρ, EnvMade O ρ → ∀ v d, evalT O inp ρ body = some (v, d) → ∀ n, Made O n d v)
    (item : String) (pos : Option String) (ρ : List (String × (V × Deriv L V))) (hρ : EnvMade O ρ) :
    (i : Nat) → (traced : List (V × Deriv L V)) → (∀ x ∈ traced, ∀ n, Made O n x.2 x.1) →
    ∀ made, loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ i traced = some made →
    (∀ y ∈ made, ∀ n, Made O n y.2 y.1) ∧ made.length = traced.length
  | _, [], _, made, h => by simp [loop] at h; subst h; simp
  | i, x :: xs, hx, made, h => by
    simp only [loop] at h
    cases hb : evalT O inp (bindLoop item pos x (O.ofNat i, .position i) ρ) body <;>
      cases hl : loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ (i + 1) xs <;>
      simp [hb, hl] at h
    rename_i y ys
    subst h
    have hy := ih _ (hρ.bindLoop O item pos x _ (hx x (by simp)) (made_all_opaque O rfl (by simp [replay]))) y.1 y.2 hb
    have ⟨hys, hlen⟩ := loop_made body ih item pos ρ hρ (i + 1) xs (fun z hz => hx z (by simp [hz])) ys hl
    refine ⟨fun z hz => ?_, by simp [hlen]⟩
    simp only [List.mem_cons] at hz
    rcases hz with rfl | hz
    · exact hy
    · exact hys z hz

/-- A traced evaluation's value is made again, to any depth, by its
derivation. -/
theorem replay_made : (e : Expr L) → (ρ : List (String × (V × Deriv L V))) → EnvMade O ρ →
    ∀ v d, evalT O inp ρ e = some (v, d) → ∀ n, Made O n d v
  | .lit _ _, _, _, v, d, h => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h; exact made_all_opaque O rfl (by simp [replay, Edit.none])
  | .input k, _, _, v, d, h => by
    simp only [evalT] at h
    cases hk : inp k <;> simp [hk] at h
    obtain ⟨rfl, rfl⟩ := h; exact made_all_opaque O rfl (by simp [replay])
  | .name m, ρ, hρ, v, d, h => by
    simp only [evalT, Option.some.injEq] at h
    cases hl : ρ.lookup m with
    | none => simp [hl] at h; obtain ⟨rfl, rfl⟩ := h; exact made_all_opaque O rfl (by simp [replay])
    | some x =>
      simp [hl] at h; obtain ⟨rfl, rfl⟩ := h
      exact fun n => made_of_same O (by simp [replay]) (by simp [elements]) (by simp [keys]) (hρ m x hl n)
  | .un op a, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      have ih := (replay_made a ρ hρ x.1 x.2 ha 0)
      cases hu : O.un op x.1 <;> simp [ha, hu] at h
      obtain ⟨rfl, rfl⟩ := h
      exact made_all_opaque O rfl (by simp [replay, Made.replay O ih, hu])
  | .bin op a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases hb : evalT O inp ρ b with
      | none => simp [ha, hb] at h
      | some y =>
        have iha := replay_made a ρ hρ x.1 x.2 ha 0
        have ihb := replay_made b ρ hρ y.1 y.2 hb 0
        cases hu : O.bin op x.1 y.1 <;> simp [ha, hb, hu] at h
        obtain ⟨rfl, rfl⟩ := h
        exact made_all_opaque O rfl (by simp [replay, Made.replay O iha, Made.replay O ihb, hu])
  | .logic k a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      have iha := Made.replay O (replay_made a ρ hρ x.1 x.2 ha 0)
      cases hx : O.bool x.1 with
      | none => simp [ha, hx] at h
      | some bx =>
        by_cases hk : bx = k
        · simp [ha, hx, hk] at h; obtain ⟨rfl, rfl⟩ := h
          exact made_all_opaque O rfl (by simp [replay, iha, hx, hk])
        · cases hb : evalT O inp ρ b with
          | none => simp [ha, hx, hk, hb] at h
          | some y =>
            have ihb := Made.replay O (replay_made b ρ hρ y.1 y.2 hb 0)
            cases hy : O.bool y.1 <;> simp [ha, hx, hk, hb, hy] at h
            obtain ⟨rfl, rfl⟩ := h
            exact made_all_opaque O rfl (by simp [replay, iha, hx, hk, ihb, hy])
  | .cond c a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hc : evalT O inp ρ c with
    | none => simp [hc] at h
    | some x =>
      have ihc := Made.replay O (replay_made c ρ hρ x.1 x.2 hc 0)
      cases hx : O.bool x.1 with
      | none => simp [hc, hx] at h
      | some t =>
        cases t
        · cases hb : evalT O inp ρ b <;> simp [hc, hx, hb] at h
          rename_i y
          obtain ⟨rfl, rfl⟩ := h
          exact fun n => made_of_same O (by simp [replay, ihc, hx]) (by simp [elements, ihc, hx])
            (by simp [keys, ihc, hx]) (replay_made b ρ hρ y.1 y.2 hb n)
        · cases ha : evalT O inp ρ a <;> simp [hc, hx, ha] at h
          rename_i y
          obtain ⟨rfl, rfl⟩ := h
          exact fun n => made_of_same O (by simp [replay, ihc, hx]) (by simp [elements, ihc, hx])
            (by simp [keys, ihc, hx]) (replay_made a ρ hρ y.1 y.2 ha n)
  | .letIn m v body, ρ, hρ, w, d, h => by
    simp only [evalT] at h
    cases hv : evalT O inp ρ v with
    | none => simp [hv] at h
    | some x =>
      simp only [hv] at h
      exact replay_made body ((m, x) :: ρ) (hρ.cons O m x (replay_made v ρ hρ x.1 x.2 hv)) w d h
  | .nil, _, _, v, d, h => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    intro n; cases n with
    | zero => simp [Made, replay]
    | succ n => exact ⟨by simp [replay], fun ks vs h => by simp [O.entries_list] at h,
        fun xs hxs => ⟨[], by simp [elements], by simp [O.parts_list] at hxs; simp [hxs], by simp⟩⟩
  | .cons a rest, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a <;> cases hr : evalT O inp ρ rest <;> simp [ha, hr] at h
    rename_i x t
    cases ht : O.items t.1 <;> simp [ht] at h
    rename_i ts
    obtain ⟨rfl, rfl⟩ := h
    have iha := replay_made a ρ hρ x.1 x.2 ha
    have ihr := replay_made rest ρ hρ t.1 t.2 hr
    have hrep : replay O Edit.none (.cons x.2 t.2) = some (O.list (x.1 :: ts)) := by
      simp [replay, Made.replay O (iha 0), Made.replay O (ihr 0), ht]
    intro n; cases n with
    | zero => exact hrep
    | succ n =>
      refine ⟨hrep, fun ks vs h => by simp [O.entries_list] at h, fun xs hxs => ?_⟩
      rw [O.parts_list] at hxs; cases hxs
      obtain ⟨ds, hds, hlen, hmade⟩ := (ihr (n + 1)).2.2 ts (O.parts_items _ _ ht)
      refine ⟨x.2 :: ds, by simp [elements, hds], by simp [hlen], ?_⟩
      intro i h₁ h₂
      cases i with
      | zero => exact iha n
      | succ i => exact hmade i (by simpa using h₁) (by simpa using h₂)
  | .index l i, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hl : evalT O inp ρ l <;> cases hi : evalT O inp ρ i <;> simp [hl, hi] at h
    rename_i lv iv
    cases hxs : O.items lv.1 <;> cases hn : O.index iv.1 <;> simp [hxs, hn] at h
    rename_i xs n
    cases hx : xs[n]? <;> simp [hx] at h
    rename_i x
    obtain ⟨rfl, rfl⟩ := h
    have ⟨hnx, hx'⟩ := List.getElem?_eq_some_iff.mp hx
    subst hx'
    have ihl := replay_made l ρ hρ lv.1 lv.2 hl
    have ihi := Made.replay O (replay_made i ρ hρ iv.1 iv.2 hi 0)
    obtain ⟨hmade, ds, hds, hlen, hnd, he⟩ := made_element O ihl (O.parts_items _ _ hxs) n hnx
    intro m
    refine made_of_same O ?_ ?_ ?_ (hmade m)
    · simp [replay, ihi, hds, hn, hnd]
    · simp [elements, ihi, hds, hn, hnd]
    · simp [keys, ihi, hds, hn, hnd]
  | .each item pos l body, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hl : evalT O inp ρ l with
    | none => simp [hl] at h
    | some lv =>
      cases hxs : O.items lv.1 with
      | none => simp [hl, hxs] at h
      | some xs =>
        simp only [hl, hxs] at h
        cases hm : loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ 0
          (xs.zipIdx.map fun (x, i) => (x, element O lv.2 i)) <;> simp [hm] at h
        rename_i made
        obtain ⟨rfl, rfl⟩ := h
        have ihl := replay_made l ρ hρ lv.1 lv.2 hl
        have traced : ∀ x ∈ xs.zipIdx.map (fun (x, i) => (x, element O lv.2 i)), ∀ n, Made O n x.2 x.1 := by
          intro x hx
          simp only [List.mem_map, List.mem_zipIdx_iff_getElem?] at hx
          obtain ⟨⟨y, j⟩, hj, rfl⟩ := hx
          simp only at hj ⊢
          have ⟨hj', hy⟩ := List.getElem?_eq_some_iff.mp hj
          rw [← hy]
          exact (made_element O ihl (O.parts_items _ _ hxs) j hj').1
        have ⟨hmade, hlen⟩ := loop_made O inp body (fun ρ hρ v d h => replay_made body ρ hρ v d h) item pos ρ hρ
          0 _ traced made hm
        simp only [List.length_map, List.length_zipIdx] at hlen
        obtain ⟨ds, hds, hdlen, _⟩ := (ihl 1).2.2 xs (O.parts_items _ _ hxs)
        have hrep : replay O Edit.none (.each lv.2 (chain (made.map Prod.snd))) = some (O.list (made.map Prod.fst)) := by
          simp only [replay, hds, elements_chain, List.length_map, hdlen, hlen, ↓reduceIte, replay_chain]
          rw [mapM_replay O _ made (fun y hy => Made.replay O (hmade y hy 0))]; rfl
        intro n; cases n with
        | zero => exact hrep
        | succ n =>
          refine ⟨hrep, fun ks vs h => by simp [O.entries_list] at h, fun ys hys => ?_⟩
          rw [O.parts_list] at hys; cases hys
          refine ⟨made.map Prod.snd, by simp [elements, hds, elements_chain, hdlen, hlen], by simp, ?_⟩
          intro i h₁ h₂
          simp only [List.getElem_map]
          exact hmade _ (List.getElem_mem _) n
  | .record ks fields, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hf : evalT O inp ρ fields with
    | none => simp [hf] at h
    | some t =>
      cases ht : O.items t.1 <;> simp [hf, ht] at h
      rename_i xs
      obtain ⟨rfl, rfl⟩ := h
      have ihf := replay_made fields ρ hρ t.1 t.2 hf
      have hrep : replay O Edit.none (.record ks t.2) = some (O.record ks xs) := by
        simp [replay, Made.replay O (ihf 0), ht]
      intro n; cases n with
      | zero => exact hrep
      | succ n =>
        refine ⟨hrep, fun ks' vs h => ?_, fun ys hys => ?_⟩
        · rw [O.entries_record] at h; simp at h; obtain ⟨rfl, rfl⟩ := h; simp [keys]
        · rw [O.parts_entries _ _ _ (O.entries_record ks xs)] at hys; cases hys
          obtain ⟨ds, hds, hlen, hmade⟩ := (ihf (n + 1)).2.2 xs (O.parts_items _ _ ht)
          exact ⟨ds, by simp [elements, hds], hlen, hmade⟩
  | .field r k, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hr : evalT O inp ρ r with
    | none => simp [hr] at h
    | some rv =>
      rcases he : O.entries rv.1 with _ | ⟨ks, vs⟩
      · simp [hr, he] at h
      cases hk : findKey k ks with
      | none => simp [hr, he, hk] at h
      | some n =>
        cases hx : vs[n]? <;> simp [hr, he, hk, hx] at h
        rename_i x
        obtain ⟨rfl, rfl⟩ := h
        have ⟨hnx, hx'⟩ := List.getElem?_eq_some_iff.mp hx
        subst hx'
        have ihr := replay_made r ρ hρ rv.1 rv.2 hr
        have hks := (ihr 1).2.1 ks vs he
        obtain ⟨hmade, ds, hds, hlen, hnd, heq⟩ := made_element O ihr (O.parts_entries _ _ _ he) n hnx
        intro m
        refine made_of_same O ?_ ?_ ?_ (hmade m)
        · simp [replay, hks, hds, hk, hnd]
        · simp [elements, hks, hds, hk, hnd]
        · simp [keys, hks, hds, hk, hnd]
  | .call f args, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ args with
    | none => simp [ha] at h
    | some t =>
      have iha := replay_made args ρ hρ t.1 t.2 ha 0
      simp only [ha] at h
      cases hc : (O.items t.1).bind (O.call f) with
      | none => rw [hc] at h; simp at h
      | some w =>
        rw [hc] at h; simp at h
        obtain ⟨rfl, rfl⟩ := h
        exact made_all_opaque O rfl (by simp only [replay, Made.replay O iha]; exact hc)

/-! ## Local edits -/

/-- Two lists, pair by pair. -/
inductive All2 {α β : Type} (R : α → β → Prop) : List α → List β → Prop
  | nil : All2 R [] []
  | cons : R a b → All2 R as bs → All2 R (a :: as) (b :: bs)

theorem All2.iff {α β : Type} {R : α → β → Prop} : {as : List α} → {bs : List β} →
    (All2 R as bs ↔ ∃ h : as.length = bs.length, ∀ i (h₁ : i < as.length), R as[i] bs[i])
  | [], [] => ⟨fun _ => ⟨rfl, fun _ h => absurd h (by simp)⟩, fun _ => .nil⟩
  | a :: as, b :: bs => by
    constructor
    · intro h; cases h with
      | cons hab hs =>
        obtain ⟨hl, hi⟩ := All2.iff.mp hs
        refine ⟨by simp [hl], fun i h₁ => ?_⟩
        cases i with
        | zero => exact hab
        | succ i => exact hi i (by simpa using h₁)
    · intro ⟨hl, hi⟩
      exact .cons (hi 0 (by simp)) (All2.iff.mpr ⟨by simpa using hl, fun i h₁ => hi (i + 1) (by simpa using h₁)⟩)
  | [], _ :: _ => ⟨(fun h => nomatch h), (fun ⟨h, _⟩ => by simp at h)⟩
  | _ :: _, [] => ⟨(fun h => nomatch h), (fun ⟨h, _⟩ => by simp at h)⟩

variable (σ : Edit L)

/-- What an edited program makes, `v'`, is what the derivation replays to
under the edit, whenever that replays at all; and, to depth `n`, a record's
names under the edit are `v'`'s, and each part of `v'` is to the derivation
`elements` gives it under the edit. -/
def Agrees : Nat → Deriv L V → V → Prop
  | 0, d, v' => ∀ w, replay O σ d = some w → w = v'
  | n + 1, d, v' => (∀ w, replay O σ d = some w → w = v') ∧
    (∀ ks, keys O σ d = some ks → ∃ vs', O.entries v' = some (ks, vs')) ∧ ∀ ds, elements O σ d = some ds →
    ∃ xs', O.parts v' = some xs' ∧ ds.length = xs'.length ∧
      ∀ i (h₁ : i < ds.length) (h₂ : i < xs'.length), Agrees n ds[i] xs'[i]

theorem Agrees.replay : {n : Nat} → {d : Deriv L V} → {v' : V} → Agrees O σ n d v' →
    ∀ w, replay O σ d = some w → w = v'
  | 0, _, _, h => h
  | _ + 1, _, _, h => h.1

theorem agrees_opaque : (n : Nat) → (d : Deriv L V) → (v' : V) → d.opaque →
    (∀ w, replay O σ d = some w → w = v') → Agrees O σ n d v'
  | 0, _, _, _, h => h
  | n + 1, d, v', hd, h => by
    refine ⟨h, fun ks hks => ?_, fun ds hds => ?_⟩
    · rw [keys_opaque O σ d hd] at hks
      cases hr : replay O σ d with
      | none => simp [hr] at hks
      | some w =>
        have := h w hr; subst this
        rcases he : O.entries w with _ | ⟨ks', vs'⟩
        · simp [hr, he] at hks
        · simp [hr, he] at hks; subst hks; exact ⟨vs', rfl⟩
    rw [elements_opaque O σ d hd] at hds
    cases hr : replay O σ d with
    | none => simp [hr] at hds
    | some w =>
      have := h w hr; subst this
      cases hxs : O.parts w <;> simp [hr, hxs] at hds
      rename_i xs
      subst hds
      refine ⟨xs, rfl, by simp, fun i h₁ h₂ => ?_⟩
      simp only [List.getElem_map, List.getElem_range]
      exact agrees_opaque n (.elem d i) xs[i] rfl (fun w hw => by
        simp [replay_elem, hr, hxs, List.getElem?_eq_getElem h₂] at hw; exact hw.symm)

theorem agrees_of_same {n : Nat} {d e : Deriv L V} {v' : V}
    (hr : replay O σ e = replay O σ d) (he : elements O σ e = elements O σ d)
    (hk : keys O σ e = keys O σ d) (h : Agrees O σ n d v') : Agrees O σ n e v' := by
  cases n with
  | zero => exact fun w hw => h w (hr ▸ hw)
  | succ n => exact ⟨fun w hw => h.1 w (hr ▸ hw), fun ks hks => h.2.1 ks (hk ▸ hks), fun ds hds => h.2.2 ds (he ▸ hds)⟩

theorem agrees_none {n : Nat} {d : Deriv L V} {v' : V}
    (hr : replay O σ d = none) (he : elements O σ d = none) (hk : keys O σ d = none) : Agrees O σ n d v' := by
  cases n with
  | zero => intro w hw; simp [hr] at hw
  | succ n => exact ⟨fun w hw => by simp [hr] at hw, fun ks hks => by simp [hk] at hks, fun ds hds => by simp [he] at hds⟩

theorem elements_cond_some {t b : Deriv L V} {k : Bool} {ds : List (Deriv L V)}
    (h : elements O σ (.cond t k b) = some ds) : elements O σ b = some ds := by
  simp only [elements] at h
  cases hx : replay O σ t <;> simp [hx] at h
  rename_i x
  cases hb : O.bool x <;> simp [hb] at h
  exact h.2

theorem elements_index_some {l j f : Deriv L V} {n : Nat} {ds : List (Deriv L V)}
    (h : elements O σ (.index l j n f) = some ds) : elements O σ f = some ds := by
  simp only [elements] at h
  cases hj : replay O σ j <;> cases hl : elements O σ l <;> simp [hj, hl] at h
  exact h.2

theorem elements_each_some {l b : Deriv L V} {ds : List (Deriv L V)}
    (h : elements O σ (.each l b) = some ds) : elements O σ b = some ds := by
  simp only [elements] at h
  cases hl : elements O σ l <;> cases hb : elements O σ b <;> simp [hl, hb] at h
  rw [h.2]

theorem elements_field_some {r f : Deriv L V} {k : String} {n : Nat} {ds : List (Deriv L V)}
    (h : elements O σ (.field r k n f) = some ds) : elements O σ f = some ds := by
  simp only [elements] at h
  cases hk : keys O σ r <;> cases hr : elements O σ r <;> simp [hk, hr] at h
  exact h.2

theorem elements_opaque_get {d : Deriv L V} (hd : d.opaque) {ds : List (Deriv L V)}
    (h : elements O σ d = some ds) (i : Nat) (hi : i < ds.length) : ds[i] = .elem d i := by
  rw [elements_opaque O σ d hd] at h
  cases hr : replay O σ d <;> simp [hr] at h
  rename_i v
  cases hx : O.parts v <;> simp [hx] at h
  subst h; simp

/-- The parts an edited replay reads a list as are the ones evaluation
traced it as, where both read it. -/
theorem elements_stable (τ : Edit L) : (d : Deriv L V) → ∀ ds ds₀, elements O σ d = some ds →
    elements O τ d = some ds₀ → ∀ i (h₁ : i < ds.length) (h₂ : i < ds₀.length), ds[i] = ds₀[i]
  | .nil, ds, ds₀, h, h₀, i, h₁, _ => by simp [elements] at h; subst h; simp at h₁
  | .cons a t, ds, ds₀, h, h₀, i, h₁, h₂ => by
    simp only [elements] at h h₀
    cases ht : elements O σ t <;> cases ht₀ : elements O τ t <;> simp [ht, ht₀] at h h₀
    subst h h₀
    cases i with
    | zero => rfl
    | succ i => exact elements_stable τ t _ _ ht ht₀ i (by simpa using h₁) (by simpa using h₂)
  | .name d, ds, ds₀, h, h₀, i, h₁, h₂ => by
    simp only [elements] at h h₀; exact elements_stable τ d ds ds₀ h h₀ i h₁ h₂
  | .cond t _ b, ds, ds₀, h, h₀, i, h₁, h₂ =>
    elements_stable τ b ds ds₀ (elements_cond_some O σ h) (elements_cond_some O τ h₀) i h₁ h₂
  | .index l j _ f, ds, ds₀, h, h₀, i, h₁, h₂ =>
    elements_stable τ f ds ds₀ (elements_index_some O σ h) (elements_index_some O τ h₀) i h₁ h₂
  | .each l b, ds, ds₀, h, h₀, i, h₁, h₂ =>
    elements_stable τ b ds ds₀ (elements_each_some O σ h) (elements_each_some O τ h₀) i h₁ h₂
  | .record _ f, ds, ds₀, h, h₀, i, h₁, h₂ => by
    simp only [elements] at h h₀; exact elements_stable τ f ds ds₀ h h₀ i h₁ h₂
  | .field r k n f, ds, ds₀, h, h₀, i, h₁, h₂ =>
    elements_stable τ f ds ds₀ (elements_field_some O σ h) (elements_field_some O τ h₀) i h₁ h₂
  | .lit .., ds, ds₀, h, h₀, i, h₁, h₂ | .input _, ds, ds₀, h, h₀, i, h₁, h₂
  | .un .., ds, ds₀, h, h₀, i, h₁, h₂ | .bin .., ds, ds₀, h, h₀, i, h₁, h₂
  | .decided .., ds, ds₀, h, h₀, i, h₁, h₂ | .logic .., ds, ds₀, h, h₀, i, h₁, h₂
  | .position _, ds, ds₀, h, h₀, i, h₁, h₂ | .elem .., ds, ds₀, h, h₀, i, h₁, h₂
  | .call .., ds, ds₀, h, h₀, i, h₁, h₂ => by
    rw [elements_opaque_get O σ rfl h i h₁, elements_opaque_get O τ rfl h₀ i h₂]

/-- The names of a traced evaluation and of an edited one, pair by pair:
the same names, each edited value agreeing with its traced derivation. -/
def EnvAgree (ρ : List (String × (V × Deriv L V))) (ρ' : List (String × V)) : Prop :=
  All2 (fun a b => a.1 = b.1 ∧ ∀ n, Agrees O σ n a.2.2 b.2) ρ ρ'

theorem EnvAgree.lookup (m : String) : {ρ : List (String × (V × Deriv L V))} → {ρ' : List (String × V)} →
    EnvAgree O σ ρ ρ' → (ρ.lookup m = none ∧ ρ'.lookup m = none) ∨
    (∃ x y, ρ.lookup m = some x ∧ ρ'.lookup m = some y ∧ ∀ n, Agrees O σ n x.2 y)
  | [], [], _ => .inl ⟨rfl, rfl⟩
  | (k, x) :: ρ, (k', y) :: ρ', .cons ⟨hk, hxy⟩ hρ => by
    simp only at hk; subst hk
    by_cases h : m = k
    · subst h; exact .inr ⟨x, y, by simp [List.lookup], by simp [List.lookup], hxy⟩
    · have hb : (m == k) = false := by simp [h]
      simp only [List.lookup, hb]
      exact EnvAgree.lookup m hρ

theorem EnvAgree.bindLoop {ρ : List (String × (V × Deriv L V))} {ρ' : List (String × V)} (hρ : EnvAgree O σ ρ ρ')
    (item : String) (pos : Option String) (x : V × Deriv L V) (x' : V) (hx : ∀ n, Agrees O σ n x.2 x')
    (i : Nat) :
    EnvAgree O σ (Derive.bindLoop item pos x (O.ofNat i, .position i) ρ) (Derive.bindLoop item pos x' (O.ofNat i) ρ') := by
  have hp : ∀ n, Agrees O σ n (Deriv.position i) (O.ofNat i) :=
    fun n => agrees_opaque O σ n _ _ rfl (fun w hw => by simp [replay] at hw; exact hw.symm)
  cases pos with
  | none => exact .cons ⟨rfl, hx⟩ hρ
  | some q => exact .cons ⟨rfl, hp⟩ (.cons ⟨rfl, hx⟩ hρ)

theorem mapM_agrees : {bs : List (Deriv L V)} → {vs' : List V} →
    All2 (fun b v' => ∀ w, replay O σ b = some w → w = v') bs vs' →
    ∀ ws, bs.mapM (replay O σ) = some ws → ws = vs'
  | [], [], .nil, ws, h => by simp at h; exact h
  | b :: bs, v' :: vs', .cons hb hbs, ws, h => by
    simp only [List.mapM_cons] at h
    cases hr : replay O σ b <;> cases hrs : bs.mapM (replay O σ) <;> simp [hr, hrs] at h
    subst h
    rename_i w ws
    rw [hb w hr, mapM_agrees hbs ws hrs]

/-- What a loop makes, element by element, agrees with the loop edited. -/
theorem loop_agrees (body : Expr L)
    (ih : ∀ ρ ρ', EnvMade O ρ → EnvAgree O σ ρ ρ' → ∀ v d, evalT O inp ρ body = some (v, d) →
      ∀ v', eval O inp ρ' (body.edit σ) = some v' → ∀ n, Agrees O σ n d v')
    (item : String) (pos : Option String) (ρ : List (String × (V × Deriv L V))) (ρ' : List (String × V))
    (hρ : EnvMade O ρ) (hρ' : EnvAgree O σ ρ ρ') :
    (i : Nat) → {traced : List (V × Deriv L V)} → {xs' : List V} →
    All2 (fun t x' => (∀ n, Made O n t.2 t.1) ∧ ∀ n, Agrees O σ n t.2 x') traced xs' →
    ∀ made vs', loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ i traced = some made →
    loop (fun ρ' => eval O inp ρ' (body.edit σ)) item pos O.ofNat ρ' i xs' = some vs' →
    All2 (fun m v' => ∀ n, Agrees O σ n m.2 v') made vs'
  | _, [], [], .nil, made, vs', h, h' => by
    simp [loop] at h h'; subst h h'; exact .nil
  | i, t :: ts, x' :: xs', .cons ⟨htm, hta⟩ hts, made, vs', h, h' => by
    simp only [loop] at h h'
    cases hb : evalT O inp (bindLoop item pos t (O.ofNat i, .position i) ρ) body <;>
      cases hl : loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ (i + 1) ts <;>
      simp [hb, hl] at h
    cases hb' : eval O inp (bindLoop item pos x' (O.ofNat i) ρ') (body.edit σ) <;>
      cases hl' : loop (fun ρ' => eval O inp ρ' (body.edit σ)) item pos O.ofNat ρ' (i + 1) xs' <;>
      simp [hb', hl'] at h'
    subst h h'
    rename_i y ys y' ys'
    have hpm : ∀ n, Made O n (Deriv.position i) (O.ofNat i) := made_all_opaque O rfl (by simp [replay])
    refine .cons ?_ (loop_agrees body ih item pos ρ ρ' hρ hρ' (i + 1) hts ys ys' hl hl')
    exact ih _ _ (hρ.bindLoop O item pos t _ htm hpm) (hρ'.bindLoop O σ item pos t x' hta i) y.1 y.2 hb y' hb'

/-- What a traced evaluation's derivation replays to under an edit is what
the edited program makes, where both make something; and so, to any depth,
for the elements of what it made. -/
theorem local_agrees : (e : Expr L) → ∀ (ρ : List (String × (V × Deriv L V))) ρ', EnvMade O ρ →
    EnvAgree O σ ρ ρ' → ∀ v d, evalT O inp ρ e = some (v, d) →
    ∀ v', eval O inp ρ' (e.edit σ) = some v' → ∀ n, Agrees O σ n d v'
  | .lit s l, _, _, _, _, v, d, h, v', h' => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [Expr.edit, eval, Option.some.injEq] at h'
    exact fun n => agrees_opaque O σ n _ _ rfl (fun w hw => by simp [replay] at hw; rw [← hw, h'])
  | .input k, _, _, _, _, v, d, h, v', h' => by
    simp only [evalT] at h
    cases hk : inp k <;> simp [hk] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [Expr.edit, eval, hk, Option.some.injEq] at h'
    exact fun n => agrees_opaque O σ n _ _ rfl (fun w hw => by simp [replay] at hw; rw [← hw, h'])
  | .name m, ρ, ρ', _, hρ', v, d, h, v', h' => by
    simp only [evalT, Option.some.injEq] at h
    simp only [Expr.edit, eval, Option.some.injEq] at h'
    rcases EnvAgree.lookup O σ m hρ' with ⟨hl, hl'⟩ | ⟨x, y, hl, hl', hxy⟩
    · simp [hl] at h; obtain ⟨rfl, rfl⟩ := h
      simp [hl'] at h'
      exact fun n => agrees_opaque O σ n _ _ rfl (fun w hw => by simp [replay] at hw; rw [← hw, ← h'])
    · simp [hl] at h; obtain ⟨rfl, rfl⟩ := h
      simp [hl'] at h'; subst h'
      exact fun n => agrees_of_same O σ (by simp [replay]) (by simp [elements]) (by simp [keys]) (hxy n)
  | .un op a, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases hu : O.un op x.1 <;> simp [ha, hu] at h
      obtain ⟨rfl, rfl⟩ := h
      cases ha' : eval O inp ρ' (a.edit σ) with
      | none => simp [ha'] at h'
      | some x' =>
        simp only [ha'] at h'
        have ih := (local_agrees a ρ ρ' hρ hρ' x.1 x.2 ha x' ha' 0)
        refine fun n => agrees_opaque O σ n _ _ rfl (fun w hw => ?_)
        simp only [replay] at hw
        cases hr : replay O σ x.2 <;> simp [hr] at hw
        rename_i wx
        rw [ih wx hr] at hw; rw [hw] at h'; exact Option.some.inj h'
  | .bin op a b, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ a <;> cases hb : evalT O inp ρ b <;> simp [ha, hb] at h
    rename_i x y
    cases hu : O.bin op x.1 y.1 <;> simp [hu] at h
    obtain ⟨rfl, rfl⟩ := h
    cases ha' : eval O inp ρ' (a.edit σ) <;> cases hb' : eval O inp ρ' (b.edit σ) <;> simp [ha', hb'] at h'
    rename_i x' y'
    have iha := local_agrees a ρ ρ' hρ hρ' x.1 x.2 ha x' ha' 0
    have ihb := local_agrees b ρ ρ' hρ hρ' y.1 y.2 hb y' hb' 0
    refine fun n => agrees_opaque O σ n _ _ rfl (fun w hw => ?_)
    simp only [replay] at hw
    cases hrx : replay O σ x.2 <;> cases hry : replay O σ y.2 <;> simp [hrx, hry] at hw
    rename_i wx wy
    rw [iha wx hrx, ihb wy hry] at hw; rw [hw] at h'; exact Option.some.inj h'
  | .logic k a b, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases ha' : eval O inp ρ' (a.edit σ) with
      | none => simp [ha'] at h'
      | some x' =>
        simp only [ha'] at h'
        have iha := local_agrees a ρ ρ' hρ hρ' x.1 x.2 ha x' ha' 0
        cases hx : O.bool x.1 with
        | none => simp [ha, hx] at h
        | some bx =>
          by_cases hk : bx = k
          · simp [ha, hx, hk] at h; obtain ⟨rfl, rfl⟩ := h
            refine fun n => agrees_opaque O σ n _ _ rfl (fun w hw => ?_)
            simp only [replay] at hw
            cases hr : replay O σ x.2 <;> simp [hr] at hw
            rename_i wx
            have := iha wx hr; subst this
            cases hb' : O.bool wx <;> simp [hb'] at hw
            rename_i bx'
            by_cases hk' : bx' = k
            · simp [hk'] at hw; simp [hb', hk'] at h'; rw [← hw, ← h']
            · simp [hk'] at hw
          · simp only [ha, hx, hk, ite_false] at h
            cases hb : evalT O inp ρ b with
            | none => simp [hb] at h
            | some y =>
              cases hy : O.bool y.1 <;> simp [hb, hy] at h
              obtain ⟨rfl, rfl⟩ := h
              refine fun n => agrees_opaque O σ n _ _ rfl (fun w hw => ?_)
              simp only [replay] at hw
              cases hr : replay O σ x.2 with
              | none => simp [hr] at hw
              | some wx =>
                have := iha wx hr; subst this
                cases hb' : O.bool wx <;> simp [hr, hb'] at hw
                rename_i bx'
                by_cases hk' : bx' = k
                · simp [hk'] at hw; simp [hb', hk'] at h'; rw [← hw, ← h']
                · simp only [hk', ite_false] at hw
                  simp only [hb', hk', ite_false] at h'
                  cases hry : replay O σ y.2 with
                  | none => simp [hry] at hw
                  | some wy =>
                    cases hbe : eval O inp ρ' (b.edit σ) with
                    | none => simp [hbe] at h'
                    | some y' =>
                      have := local_agrees b ρ ρ' hρ hρ' y.1 y.2 hb y' hbe 0 wy hry
                      subst this
                      simp only [hry] at hw; simp only [hbe] at h'
                      rw [hw] at h'; exact Option.some.inj h'
  | .cond c a b, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hc : evalT O inp ρ c with
    | none => simp [hc] at h
    | some x =>
      cases hc' : eval O inp ρ' (c.edit σ) with
      | none => simp [hc'] at h'
      | some x' =>
        simp only [hc'] at h'
        have ihc := local_agrees c ρ ρ' hρ hρ' x.1 x.2 hc x' hc' 0
        cases hx : O.bool x.1 with
        | none => simp [hc, hx] at h
        | some t =>
          -- The edited program took the traced branch whenever the replay
          -- passes the test; otherwise the replay makes nothing.
          have branch : ∀ (e : Expr L) dv,
              (∀ ρ ρ', EnvMade O ρ → EnvAgree O σ ρ ρ' → ∀ v d, evalT O inp ρ e = some (v, d) →
                ∀ v', eval O inp ρ' (e.edit σ) = some v' → ∀ n, Agrees O σ n d v') →
              evalT O inp ρ e = some (v, dv) → d = .cond x.2 t dv →
              (O.bool x' = some t → eval O inp ρ' (e.edit σ) = some v') → ∀ n, Agrees O σ n d v' := by
            intro e dv ih he hd hv' n
            subst hd
            cases hr : replay O σ x.2 with
            | none => exact agrees_none O σ (by simp [replay, hr]) (by simp [elements, hr]) (by simp [keys, hr])
            | some wx =>
              have := ihc wx hr; subst this
              cases hbt : O.bool wx with
              | none => exact agrees_none O σ (by simp [replay, hr, hbt]) (by simp [elements, hr, hbt]) (by simp [keys, hr, hbt])
              | some t' =>
                by_cases ht : t' = t
                · subst ht
                  exact agrees_of_same O σ (by simp [replay, hr, hbt]) (by simp [elements, hr, hbt])
                    (by simp [keys, hr, hbt]) (ih ρ ρ' hρ hρ' v dv he v' (hv' hbt) n)
                · exact agrees_none O σ (by simp [replay, hr, hbt, ht]) (by simp [elements, hr, hbt, ht])
                    (by simp [keys, hr, hbt, ht])
          cases t
          · cases hb : evalT O inp ρ b <;> simp [hc, hx, hb] at h
            rename_i y
            obtain ⟨rfl, rfl⟩ := h
            exact branch b y.2 (local_agrees b) hb rfl (fun hb' => by simpa [hb'] using h')
          · cases ha : evalT O inp ρ a <;> simp [hc, hx, ha] at h
            rename_i y
            obtain ⟨rfl, rfl⟩ := h
            exact branch a y.2 (local_agrees a) ha rfl (fun hb' => by simpa [hb'] using h')
  | .letIn m v body, ρ, ρ', hρ, hρ', w0, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hv : evalT O inp ρ v with
    | none => simp [hv] at h
    | some x =>
      cases hv' : eval O inp ρ' (v.edit σ) with
      | none => simp [hv'] at h'
      | some x' =>
        simp only [hv] at h; simp only [hv'] at h'
        exact local_agrees body ((m, x) :: ρ) ((m, x') :: ρ')
          (hρ.cons O m x (replay_made O inp v ρ hρ x.1 x.2 hv))
          (.cons ⟨rfl, local_agrees v ρ ρ' hρ hρ' x.1 x.2 hv x' hv'⟩ hρ') w0 d h v' h'
  | .nil, _, _, _, _, v, d, h, v', h' => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [Expr.edit, eval, Option.some.injEq] at h'; subst h'
    intro n; cases n with
    | zero => intro w hw; simp [replay] at hw; exact hw.symm
    | succ n =>
      refine ⟨fun w hw => by simp [replay] at hw; exact hw.symm, fun ks hks => by simp [keys] at hks, fun ds hds => ?_⟩
      simp [elements] at hds; subst hds
      exact ⟨[], O.parts_list [], rfl, fun i h₁ => absurd h₁ (by simp)⟩
  | .cons a rest, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ a <;> cases hr : evalT O inp ρ rest <;> simp [ha, hr] at h
    rename_i x t
    cases ht : O.items t.1 <;> simp [ht] at h
    obtain ⟨rfl, rfl⟩ := h
    cases ha' : eval O inp ρ' (a.edit σ) <;> cases hr' : eval O inp ρ' (rest.edit σ) <;> simp [ha', hr'] at h'
    rename_i x' t'
    cases ht' : O.items t' <;> simp [ht'] at h'
    rename_i ts'
    subst h'
    have iha := local_agrees a ρ ρ' hρ hρ' x.1 x.2 ha x' ha'
    have ihr := local_agrees rest ρ ρ' hρ hρ' t.1 t.2 hr t' hr'
    have h0 : ∀ w, replay O σ (.cons x.2 t.2) = some w → w = O.list (x' :: ts') := by
      intro w hw
      simp only [replay] at hw
      cases hrx : replay O σ x.2 <;> cases hrt : replay O σ t.2 <;> simp [hrx, hrt] at hw
      rename_i wx wt
      rw [(iha 0) wx hrx, (ihr 0) wt hrt, ht'] at hw
      simp at hw; exact hw.symm
    intro n; cases n with
    | zero => exact h0
    | succ n =>
      refine ⟨h0, fun ks hks => by simp [keys] at hks, fun ds hds => ?_⟩
      simp only [elements] at hds
      cases hdt : elements O σ t.2 <;> simp [hdt] at hds
      subst hds
      rename_i dts
      obtain ⟨xs', hxs', hlen, hag⟩ := (ihr (n + 1)).2.2 dts hdt
      rw [O.parts_items _ _ ht'] at hxs'; cases hxs'
      refine ⟨x' :: ts', O.parts_list _, by simp [hlen], fun i h₁ h₂ => ?_⟩
      cases i with
      | zero => exact iha n
      | succ i => exact hag i (by simpa using h₁) (by simpa using h₂)
  | .index l i, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hl : evalT O inp ρ l <;> cases hi : evalT O inp ρ i <;> simp [hl, hi] at h
    rename_i lv iv
    cases hxs : O.items lv.1 <;> cases hn : O.index iv.1 <;> simp [hxs, hn] at h
    rename_i xs n
    cases hx : xs[n]? <;> simp [hx] at h
    rename_i x
    obtain ⟨rfl, rfl⟩ := h
    have ⟨hnx, _⟩ := List.getElem?_eq_some_iff.mp hx
    cases hl' : eval O inp ρ' (l.edit σ) <;> cases hi' : eval O inp ρ' (i.edit σ) <;> simp [hl', hi'] at h'
    rename_i lv' iv'
    cases hxs' : O.items lv' <;> cases hn' : O.index iv' <;> simp [hxs', hn'] at h'
    rename_i xs' n'
    have ⟨hnx', hx'⟩ := List.getElem?_eq_some_iff.mp h'
    have ihl := local_agrees l ρ ρ' hρ hρ' lv.1 lv.2 hl lv' hl'
    have ihi := local_agrees i ρ ρ' hρ hρ' iv.1 iv.2 hi iv' hi' 0
    have madel := replay_made O inp l ρ hρ lv.1 lv.2 hl
    obtain ⟨_, ds₀, hds₀, hlen₀, hn₀, he⟩ := made_element O madel (O.parts_items _ _ hxs) n hnx
    intro m
    -- The replay reads the index the evaluation read, or makes nothing.
    cases hri : replay O σ iv.2 with
    | none => exact agrees_none O σ (by simp [replay, hri]) (by simp [elements, hri]) (by simp [keys, hri])
    | some wi =>
      have := ihi wi hri; subst this
      cases hdl : elements O σ lv.2 with
      | none => exact agrees_none O σ (by simp [replay, hri, hdl]) (by simp [elements, hri, hdl]) (by simp [keys, hri, hdl])
      | some ds =>
        by_cases hok : O.index wi = some n ∧ n < ds.length
        · rw [hn'] at hok
          obtain ⟨hnn, hnd⟩ := hok
          cases hnn
          obtain ⟨ys', hys', hylen, hag⟩ := (ihl (m + 1)).2.2 ds hdl
          rw [O.parts_items _ _ hxs'] at hys'; cases hys'
          have hsame : ds[n] = ds₀[n] := elements_stable O σ Edit.none lv.2 ds ds₀ hdl hds₀ n hnd hn₀
          refine agrees_of_same O σ (d := element O lv.2 n) (by simp [replay, hri, hdl, hn', hnd])
            (by simp [elements, hri, hdl, hn', hnd]) (by simp [keys, hri, hdl, hn', hnd]) ?_
          rw [he, ← hsame, ← hx']
          exact hag n hnd hnx'
        · exact agrees_none O σ (by simp [replay, hri, hdl, hok]) (by simp [elements, hri, hdl, hok])
            (by simp [keys, hri, hdl, hok])
  | .each item pos l body, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hl : evalT O inp ρ l with
    | none => simp [hl] at h
    | some lv =>
      cases hxs : O.items lv.1 with
      | none => simp [hl, hxs] at h
      | some xs =>
        simp only [hl, hxs] at h
        cases hm : loop (fun ρ' => evalT O inp ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ 0
          (xs.zipIdx.map fun (x, i) => (x, element O lv.2 i)) <;> simp [hm] at h
        rename_i made
        obtain ⟨rfl, rfl⟩ := h
        cases hl' : eval O inp ρ' (l.edit σ) with
        | none => simp [hl'] at h'
        | some lv' =>
          cases hxs' : O.items lv' with
          | none => simp [hl', hxs'] at h'
          | some xs' =>
            simp only [hl', hxs'] at h'
            cases hm' : loop (fun ρ' => eval O inp ρ' (body.edit σ)) item pos O.ofNat ρ' 0 xs' <;> simp [hm'] at h'
            rename_i vs'
            subst h'
            have madel := replay_made O inp l ρ hρ lv.1 lv.2 hl
            have ihl := local_agrees l ρ ρ' hρ hρ' lv.1 lv.2 hl lv' hl'
            have traced : ∀ x ∈ xs.zipIdx.map (fun (x, i) => (x, element O lv.2 i)), ∀ n, Made O n x.2 x.1 := by
              intro x hx
              simp only [List.mem_map, List.mem_zipIdx_iff_getElem?] at hx
              obtain ⟨⟨y, j⟩, hj, rfl⟩ := hx
              simp only at hj ⊢
              have ⟨hj', hy⟩ := List.getElem?_eq_some_iff.mp hj
              rw [← hy]
              exact (made_element O madel (O.parts_items _ _ hxs) j hj').1
            have ⟨hmade, hlen⟩ := loop_made O inp body (fun ρ hρ v d h => replay_made O inp body ρ hρ v d h)
              item pos ρ hρ 0 _ traced made hm
            simp only [List.length_map, List.length_zipIdx] at hlen
            obtain ⟨ds₀, hds₀, hlen₀, _⟩ := (madel 1).2.2 xs (O.parts_items _ _ hxs)
            intro n
            cases hdl : elements O σ lv.2 with
            | none => exact agrees_none O σ (by simp [replay, hdl]) (by simp [elements, hdl]) (by simp [keys])
            | some ds =>
              by_cases hok : ds.length = made.length
              · obtain ⟨ys', hys', hylen, hag⟩ := (ihl 1).2.2 ds hdl
                rw [O.parts_items _ _ hxs'] at hys'; cases hys'
                have pairs : All2 (fun t x' => (∀ n, Made O n t.2 t.1) ∧ ∀ n, Agrees O σ n t.2 x')
                    (xs.zipIdx.map fun (x, i) => (x, element O lv.2 i)) xs' := by
                  refine All2.iff.mpr ⟨by simp; omega, fun k hk => ⟨traced _ (List.getElem_mem _), fun m => ?_⟩⟩
                  simp only [List.length_map, List.length_zipIdx] at hk
                  have hkd : k < ds.length := by omega
                  obtain ⟨_, ds₁, hds₁, _, hk₁, he⟩ := made_element O madel (O.parts_items _ _ hxs) k hk
                  rw [hds₀] at hds₁; cases hds₁
                  obtain ⟨zs', hzs', _, hagm⟩ := (ihl (m + 1)).2.2 ds hdl
                  rw [O.parts_items _ _ hxs'] at hzs'; cases hzs'
                  simp only [List.getElem_map, List.getElem_zipIdx, Nat.zero_add]
                  rw [he, ← elements_stable O σ Edit.none lv.2 ds ds₀ hdl hds₀ k hkd hk₁]
                  exact hagm k hkd (by omega)
                have body_agree := loop_agrees O inp σ body (fun ρ ρ' hρ hρ' v d h v' h' => local_agrees body ρ ρ' hρ hρ' v d h v' h')
                  item pos ρ ρ' hρ hρ' 0 pairs made vs' hm hm'
                obtain ⟨hvlen, hvag⟩ := All2.iff.mp body_agree
                have h0 : ∀ w, replay O σ (.each lv.2 (chain (made.map Prod.snd))) = some w → w = O.list vs' := by
                  intro w hw
                  simp only [replay, hdl, elements_chain, List.length_map, hok, ↓reduceIte, replay_chain] at hw
                  cases hms : (made.map Prod.snd).mapM (replay O σ) <;> simp [hms] at hw
                  rename_i ws
                  have := mapM_agrees O σ (vs' := vs') (All2.iff.mpr ⟨by simp [hvlen], fun k hk => by
                    simp only [List.getElem_map]; exact (hvag k (by simpa using hk) 0)⟩) ws hms
                  rw [← hw, this]
                cases n with
                | zero => exact h0
                | succ n =>
                  refine ⟨h0, fun ks hks => by simp [keys] at hks, fun bs hbs => ?_⟩
                  simp only [elements, hdl, elements_chain, List.length_map, hok, ↓reduceIte, Option.some.injEq] at hbs
                  subst hbs
                  refine ⟨vs', O.parts_list _, by simp [hvlen], fun k h₁ h₂ => ?_⟩
                  simp only [List.getElem_map]
                  exact hvag k (by simpa using h₁) n
              · exact agrees_none O σ (by simp [replay, hdl, elements_chain, hok])
                  (by simp [elements, hdl, elements_chain, hok]) (by simp [keys])

  | .record ks fields, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hf : evalT O inp ρ fields with
    | none => simp [hf] at h
    | some t =>
      cases ht : O.items t.1 <;> simp [hf, ht] at h
      obtain ⟨rfl, rfl⟩ := h
      cases hf' : eval O inp ρ' (fields.edit σ) with
      | none => simp [hf'] at h'
      | some t' =>
        cases ht' : O.items t' <;> simp [hf', ht'] at h'
        rename_i xs'
        subst h'
        have ihf := local_agrees fields ρ ρ' hρ hρ' t.1 t.2 hf t' hf'
        have h0 : ∀ w, replay O σ (.record ks t.2) = some w → w = O.record ks xs' := by
          intro w hw
          simp only [replay] at hw
          cases hrt : replay O σ t.2 <;> simp [hrt] at hw
          rename_i wt
          rw [(ihf 0) wt hrt, ht'] at hw
          simp at hw; exact hw.symm
        intro n; cases n with
        | zero => exact h0
        | succ n =>
          refine ⟨h0, fun ks' hks => ?_, fun ds hds => ?_⟩
          · simp [keys] at hks; subst hks; exact ⟨xs', O.entries_record _ _⟩
          · simp only [elements] at hds
            obtain ⟨ys', hys', hlen, hag⟩ := (ihf (n + 1)).2.2 ds hds
            rw [O.parts_items _ _ ht'] at hys'; cases hys'
            exact ⟨xs', O.parts_entries _ _ _ (O.entries_record _ _), hlen, hag⟩
  | .field r k, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hr : evalT O inp ρ r with
    | none => simp [hr] at h
    | some rv =>
      rcases he : O.entries rv.1 with _ | ⟨ks, vs⟩
      · simp [hr, he] at h
      cases hk : findKey k ks with
      | none => simp [hr, he, hk] at h
      | some n =>
        cases hx : vs[n]? <;> simp [hr, he, hk, hx] at h
        rename_i x
        obtain ⟨rfl, rfl⟩ := h
        have ⟨hnx, _⟩ := List.getElem?_eq_some_iff.mp hx
        cases hr' : eval O inp ρ' (r.edit σ) with
        | none => simp [hr'] at h'
        | some rv' =>
          rcases he' : O.entries rv' with _ | ⟨ks', vs'⟩
          · simp [hr', he'] at h'
          simp only [hr', he'] at h'
          cases hk' : findKey k ks' with
          | none => simp [hk'] at h'
          | some n' =>
          simp only [hk', Option.bind_some] at h'
          have ⟨hnx', hx'⟩ := List.getElem?_eq_some_iff.mp h'
          have ihr := local_agrees r ρ ρ' hρ hρ' rv.1 rv.2 hr rv' hr'
          have madr := replay_made O inp r ρ hρ rv.1 rv.2 hr
          obtain ⟨_, ds₀, hds₀, hlen₀, hn₀, heq⟩ := made_element O madr (O.parts_entries _ _ _ he) n hnx
          intro m
          -- The replay reads the field the evaluation read, or makes nothing.
          cases hkr : keys O σ rv.2 with
          | none => exact agrees_none O σ (by simp [replay, hkr]) (by simp [elements, hkr]) (by simp [keys, hkr])
          | some kσ =>
            cases hdr : elements O σ rv.2 with
            | none => exact agrees_none O σ (by simp [replay, hkr, hdr]) (by simp [elements, hkr, hdr]) (by simp [keys, hkr, hdr])
            | some ds =>
              by_cases hok : findKey k kσ = some n ∧ n < ds.length
              · obtain ⟨hkn, hnd⟩ := hok
                obtain ⟨vs'', hvs''⟩ := (ihr (m + 1)).2.1 kσ hkr
                rw [he'] at hvs''
                simp only [Option.some.injEq, Prod.mk.injEq] at hvs''
                obtain ⟨rfl, rfl⟩ := hvs''
                rw [hkn] at hk'; cases hk'
                obtain ⟨ys', hys', hylen, hag⟩ := (ihr (m + 1)).2.2 ds hdr
                rw [O.parts_entries _ _ _ he'] at hys'; cases hys'
                have hsame : ds[n] = ds₀[n] := elements_stable O σ Edit.none rv.2 ds ds₀ hdr hds₀ n hnd hn₀
                refine agrees_of_same O σ (d := element O rv.2 n) (by simp [replay, hkr, hdr, hkn, hnd])
                  (by simp [elements, hkr, hdr, hkn, hnd]) (by simp [keys, hkr, hdr, hkn, hnd]) ?_
                rw [heq, ← hsame, ← hx']
                exact hag n hnd hnx'
              · exact agrees_none O σ (by simp [replay, hkr, hdr, hok]) (by simp [elements, hkr, hdr, hok])
                  (by simp [keys, hkr, hdr, hok])
  | .call f args, ρ, ρ', hρ, hρ', v, d, h, v', h' => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ args with
    | none => simp [ha] at h
    | some x =>
      simp only [ha] at h
      cases hc : (O.items x.1).bind (O.call f) with
      | none => rw [hc] at h; simp at h
      | some w0 =>
      rw [hc] at h; simp at h
      obtain ⟨rfl, rfl⟩ := h
      cases ha' : eval O inp ρ' (args.edit σ) with
      | none => simp [ha'] at h'
      | some x' =>
        simp only [ha'] at h'
        have ih := local_agrees args ρ ρ' hρ hρ' x.1 x.2 ha x' ha' 0
        refine fun n => agrees_opaque O σ n _ _ rfl (fun w hw => ?_)
        simp only [replay] at hw
        cases hr : replay O σ x.2 with
        | none => simp [hr] at hw
        | some wx =>
          simp only [hr] at hw
          rw [ih wx hr] at hw; rw [hw] at h'; exact Option.some.inj h'

/-! ## The laws, of closed programs -/

/-- Replay: a derivation makes its value again. -/
theorem replay_law (e : Expr L) (v : V) (d : Deriv L V) (h : evalT O inp [] e = some (v, d)) :
    replay O Edit.none d = some v :=
  Made.replay O (replay_made O inp e [] (fun _ _ hl => by simp at hl) v d h 0)

/-- Local edits: replaying with literals edited makes what the edited
program makes, wherever both make something. -/
theorem local_edits (e : Expr L) (v : V) (d : Deriv L V) (h : evalT O inp [] e = some (v, d))
    (v' : V) (h' : eval O inp [] (e.edit σ) = some v') (w : V) (hw : replay O σ d = some w) : w = v' :=
  Agrees.replay O σ (local_agrees O inp σ e [] [] (fun _ _ hl => by simp at hl) .nil v d h v' h' 0) w hw

/-- Completeness: editing literals that are not leaves of a value's
derivation leaves the value as it was, whenever the edited program makes
one. -/
theorem completeness (e : Expr L) (v : V) (d : Deriv L V) (h : evalT O inp [] e = some (v, d))
    (hσ : ∀ s ∈ leaves d, σ s = none) (v' : V) (h' : eval O inp [] (e.edit σ) = some v') : v' = v := by
  have hr : replay O σ d = some v := by
    rw [replay_congr O σ Edit.none d hσ]
    exact replay_law O inp e v d h
  exact (local_edits O inp σ e v d h v' h' v hr).symm

end Fairlight.Derive
