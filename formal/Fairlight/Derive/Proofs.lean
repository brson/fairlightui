import Fairlight.Derive.Core

/-!
# Derivations: the laws

Of the scalar fragment, for every operator semantics:

- `erasure`: a traced evaluation makes the values an untraced one does;
- `replay_none`: a derivation makes its value again;
- `local_edits`: replaying with literals edited makes what the edited
  program makes, where both make something;
- `replay_congr`: a replay reads nothing but the leaves;
- `completeness`: editing literals that are not leaves leaves the value
  as it was.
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

/-! ## Replay -/

/-- Every name holds a value its derivation makes again, edited by `σ`. -/
def Replays (σ : Edit L) (ρ : List (String × (V × Deriv L V))) : Prop :=
  ∀ n x, ρ.lookup n = some x → replay O σ x.2 = some x.1

theorem Replays.cons {σ : Edit L} {ρ : List (String × (V × Deriv L V))} (hρ : Replays O σ ρ)
    (n : String) (x : V × Deriv L V) (hx : replay O σ x.2 = some x.1) : Replays O σ ((n, x) :: ρ) := by
  intro m y hy
  by_cases hm : m = n
  · subst hm; simp [List.lookup] at hy; subst hy; exact hx
  · have hb : (m == n) = false := by simp [hm]
    simp [List.lookup, hb] at hy; exact hρ m y hy

theorem replay_none : (e : Expr L) → (ρ : List (String × (V × Deriv L V))) →
    Replays O Edit.none ρ → ∀ v d, evalT O inp ρ e = some (v, d) → replay O Edit.none d = some v
  | .lit _ _, _, _, v, d, h => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h; rfl
  | .input k, _, _, v, d, h => by
    simp only [evalT] at h
    cases hk : inp k <;> simp [hk] at h
    obtain ⟨rfl, rfl⟩ := h; rfl
  | .name n, ρ, hρ, v, d, h => by
    simp only [evalT, Option.some.injEq] at h
    cases hl : ρ.lookup n with
    | none => simp [hl] at h; obtain ⟨rfl, rfl⟩ := h; rfl
    | some x => simp [hl] at h; obtain ⟨rfl, rfl⟩ := h; exact hρ n x hl
  | .un op a, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      have ih := replay_none a ρ hρ x.1 x.2 ha
      cases hu : O.un op x.1 <;> simp [ha, hu] at h
      obtain ⟨rfl, rfl⟩ := h; simp [replay, ih, hu]
  | .bin op a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases hb : evalT O inp ρ b with
      | none => simp [ha, hb] at h
      | some y =>
        have iha := replay_none a ρ hρ x.1 x.2 ha
        have ihb := replay_none b ρ hρ y.1 y.2 hb
        cases hu : O.bin op x.1 y.1 <;> simp [ha, hb, hu] at h
        obtain ⟨rfl, rfl⟩ := h; simp [replay, iha, ihb, hu]
  | .logic k a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      have iha := replay_none a ρ hρ x.1 x.2 ha
      cases hx : O.bool x.1 with
      | none => simp [ha, hx] at h
      | some bx =>
        by_cases hk : bx = k
        · simp [ha, hx, hk] at h; obtain ⟨rfl, rfl⟩ := h; simp [replay, iha, hx, hk]
        · cases hb : evalT O inp ρ b with
          | none => simp [ha, hx, hk, hb] at h
          | some y =>
            have ihb := replay_none b ρ hρ y.1 y.2 hb
            cases hy : O.bool y.1 <;> simp [ha, hx, hk, hb, hy] at h
            obtain ⟨rfl, rfl⟩ := h
            simp [replay, iha, hx, hk, ihb, hy]
  | .cond c a b, ρ, hρ, v, d, h => by
    simp only [evalT] at h
    cases hc : evalT O inp ρ c with
    | none => simp [hc] at h
    | some x =>
      have ihc := replay_none c ρ hρ x.1 x.2 hc
      cases hx : O.bool x.1 with
      | none => simp [hc, hx] at h
      | some t =>
        cases t
        · cases hb : evalT O inp ρ b <;> simp [hc, hx, hb] at h
          rename_i y
          have ihb := replay_none b ρ hρ y.1 y.2 hb
          obtain ⟨rfl, rfl⟩ := h
          simp [replay, ihc, hx, ihb]
        · cases ha : evalT O inp ρ a <;> simp [hc, hx, ha] at h
          rename_i y
          have iha := replay_none a ρ hρ y.1 y.2 ha
          obtain ⟨rfl, rfl⟩ := h
          simp [replay, ihc, hx, iha]
  | .letIn n v body, ρ, hρ, w, d, h => by
    simp only [evalT] at h
    cases hv : evalT O inp ρ v with
    | none => simp [hv] at h
    | some x =>
      have ihv := replay_none v ρ hρ x.1 x.2 hv
      simp only [hv] at h
      exact replay_none body ((n, x) :: ρ) (hρ.cons O n x ihv) w d h

/-! ## Local edits -/

/-- The names of a traced evaluation and of an edited one, pair by pair:
the same names, each edited value what the replay of its traced one makes,
when that makes anything. -/
def Agree (σ : Edit L) : List (String × (V × Deriv L V)) → List (String × V) → Prop
  | [], [] => True
  | (n, x) :: ρ, (m, y) :: ρ' => n = m ∧ (∀ w, replay O σ x.2 = some w → w = y) ∧ Agree σ ρ ρ'
  | _, _ => False

theorem Agree.lookup {σ : Edit L} (n : String) :
    (ρ : List (String × (V × Deriv L V))) → (ρ' : List (String × V)) → Agree O σ ρ ρ' →
    (ρ.lookup n = none ∧ ρ'.lookup n = none) ∨
    (∃ x y, ρ.lookup n = some x ∧ ρ'.lookup n = some y ∧ ∀ w, replay O σ x.2 = some w → w = y)
  | [], [], _ => .inl ⟨rfl, rfl⟩
  | (m, x) :: ρ, (m', y) :: ρ', ⟨hm, hxy, hρ⟩ => by
    subst hm
    by_cases h : n = m
    · subst h; exact .inr ⟨x, y, by simp [List.lookup], by simp [List.lookup], hxy⟩
    · have hb : (n == m) = false := by simp [h]
      simp only [List.lookup, hb]
      exact Agree.lookup n ρ ρ' hρ
  | [], _ :: _, h => absurd h id
  | _ :: _, [], h => absurd h id

theorem local_edits (σ : Edit L) : (e : Expr L) → ∀ (ρ : List (String × (V × Deriv L V))) ρ',
    Agree O σ ρ ρ' → ∀ v d, evalT O inp ρ e = some (v, d) →
    ∀ v', eval O inp ρ' (e.edit σ) = some v' → ∀ w, replay O σ d = some w → w = v'
  | .lit s l, _, _, _, v, d, h, v', h', w, hw => by
    simp only [evalT, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [Expr.edit, eval, Option.some.injEq] at h'
    simp only [replay, Option.some.injEq] at hw
    rw [← hw, h']
  | .input k, _, _, _, v, d, h, v', h', w, hw => by
    simp only [evalT] at h
    cases hk : inp k <;> simp [hk] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [Expr.edit, eval, hk, Option.some.injEq] at h'
    simp only [replay, Option.some.injEq] at hw
    rw [← hw, h']
  | .name n, ρ, ρ', hρ, v, d, h, v', h', w, hw => by
    simp only [evalT, Option.some.injEq] at h
    simp only [Expr.edit, eval, Option.some.injEq] at h'
    rcases Agree.lookup O n ρ ρ' hρ with ⟨hl, hl'⟩ | ⟨x, y, hl, hl', hxy⟩
    · simp [hl] at h; obtain ⟨rfl, rfl⟩ := h
      simp [hl'] at h'; simp [replay] at hw; rw [← hw, ← h']
    · simp [hl] at h; obtain ⟨rfl, rfl⟩ := h
      simp [hl'] at h'; simp [replay] at hw; rw [← h']; exact hxy w hw
  | .un op a, ρ, ρ', hρ, v, d, h, v', h', w, hw => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases hu : O.un op x.1 <;> simp [ha, hu] at h
      obtain ⟨rfl, rfl⟩ := h
      simp only [Expr.edit, eval] at h'
      cases ha' : eval O inp ρ' (a.edit σ) with
      | none => simp [ha'] at h'
      | some x' =>
        simp only [ha'] at h'
        simp only [replay] at hw
        cases hr : replay O σ x.2 with
        | none => simp [hr] at hw
        | some wx =>
          simp only [hr] at hw
          have := local_edits σ a ρ ρ' hρ x.1 x.2 ha x' ha' wx hr
          subst this; rw [hw] at h'; exact Option.some.inj h'
  | .bin op a b, ρ, ρ', hρ, v, d, h, v', h', w, hw => by
    simp only [evalT] at h
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases hb : evalT O inp ρ b with
      | none => simp [ha, hb] at h
      | some y =>
        cases hu : O.bin op x.1 y.1 <;> simp [ha, hb, hu] at h
        obtain ⟨rfl, rfl⟩ := h
        simp only [Expr.edit, eval] at h'
        cases ha' : eval O inp ρ' (a.edit σ) <;> cases hb' : eval O inp ρ' (b.edit σ) <;> simp [ha', hb'] at h'
        rename_i x' y'
        simp only [replay] at hw
        cases hrx : replay O σ x.2 <;> cases hry : replay O σ y.2 <;> simp [hrx, hry] at hw
        rename_i wx wy
        have := local_edits σ a ρ ρ' hρ x.1 x.2 ha x' ha' wx hrx
        have := local_edits σ b ρ ρ' hρ y.1 y.2 hb y' hb' wy hry
        subst_vars; rw [hw] at h'; exact Option.some.inj h'
  | .logic k a b, ρ, ρ', hρ, v, d, h, v', h', w, hw => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases ha : evalT O inp ρ a with
    | none => simp [ha] at h
    | some x =>
      cases ha' : eval O inp ρ' (a.edit σ) with
      | none => simp [ha'] at h'
      | some x' =>
        simp only [ha'] at h'
        cases hx : O.bool x.1 with
        | none => simp [ha, hx] at h
        | some bx =>
          by_cases hk : bx = k
          · simp [ha, hx, hk] at h; obtain ⟨rfl, rfl⟩ := h
            simp only [replay] at hw
            cases hr : replay O σ x.2 with
            | none => simp [hr] at hw
            | some wx =>
              have := local_edits σ a ρ ρ' hρ x.1 x.2 ha x' ha' wx hr
              subst this
              cases hb' : O.bool wx <;> simp [hr, hb'] at hw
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
              simp only [replay] at hw
              cases hr : replay O σ x.2 with
              | none => simp [hr] at hw
              | some wx =>
                have := local_edits σ a ρ ρ' hρ x.1 x.2 ha x' ha' wx hr
                subst this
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
                      have := local_edits σ b ρ ρ' hρ y.1 y.2 hb y' hbe wy hry
                      subst this
                      simp only [hry] at hw; simp only [hbe] at h'
                      rw [hw] at h'; exact Option.some.inj h'
  | .cond c a b, ρ, ρ', hρ, v, d, h, v', h', w, hw => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hc : evalT O inp ρ c with
    | none => simp [hc] at h
    | some x =>
      cases hc' : eval O inp ρ' (c.edit σ) with
      | none => simp [hc'] at h'
      | some x' =>
        simp only [hc'] at h'
        cases hx : O.bool x.1 with
        | none => simp [hc, hx] at h
        | some t =>
          -- The replay passed the test as evaluation did, or it made nothing.
          have branch : ∀ (e : Expr L) dv,
              (∀ ρ ρ', Agree O σ ρ ρ' → ∀ v d, evalT O inp ρ e = some (v, d) →
                ∀ v', eval O inp ρ' (e.edit σ) = some v' → ∀ w, replay O σ d = some w → w = v') →
              evalT O inp ρ e = some (v, dv) → d = .cond x.2 t dv →
              (O.bool x' = some t → eval O inp ρ' (e.edit σ) = some v') → w = v' := by
            intro e dv ih he hd hv'
            subst hd
            simp only [replay] at hw
            cases hr : replay O σ x.2 with
            | none => simp [hr] at hw
            | some wx =>
              have := local_edits σ c ρ ρ' hρ x.1 x.2 hc x' hc' wx hr
              subst this
              cases hbt : O.bool wx <;> simp [hr, hbt] at hw
              rename_i t'
              by_cases ht : t' = t
              · subst ht; simp at hw
                exact ih ρ ρ' hρ v dv he v' (hv' hbt) w hw
              · simp [ht] at hw
          cases t
          · cases hb : evalT O inp ρ b <;> simp [hc, hx, hb] at h
            rename_i y
            obtain ⟨rfl, rfl⟩ := h
            exact branch b y.2 (local_edits σ b) hb rfl (fun hb' => by simpa [hb'] using h')
          · cases ha : evalT O inp ρ a <;> simp [hc, hx, ha] at h
            rename_i y
            obtain ⟨rfl, rfl⟩ := h
            exact branch a y.2 (local_edits σ a) ha rfl (fun hb' => by simpa [hb'] using h')
  | .letIn n v body, ρ, ρ', hρ, w0, d, h, v', h', w, hw => by
    simp only [evalT] at h
    simp only [Expr.edit, eval] at h'
    cases hv : evalT O inp ρ v with
    | none => simp [hv] at h
    | some x =>
      cases hv' : eval O inp ρ' (v.edit σ) with
      | none => simp [hv'] at h'
      | some x' =>
        simp only [hv] at h; simp only [hv'] at h'
        have agree : Agree O σ ((n, x) :: ρ) ((n, x') :: ρ') :=
          ⟨rfl, fun w hw => local_edits σ v ρ ρ' hρ x.1 x.2 hv x' hv' w hw, hρ⟩
        exact local_edits σ body ((n, x) :: ρ) ((n, x') :: ρ') agree w0 d h v' h' w hw

/-! ## Completeness -/

theorem replay_congr (σ τ : Edit L) : (d : Deriv L V) → (∀ s ∈ leaves d, σ s = τ s) →
    replay O σ d = replay O τ d
  | .lit s _, h => by simp [replay, h s (by simp [leaves])]
  | .input _, _ => rfl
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

/-- Editing literals that are not leaves of a closed program's value leaves
the value as it was, whenever the edited program makes one. -/
theorem completeness (σ : Edit L) (e : Expr L) (v : V) (d : Deriv L V)
    (h : evalT O inp [] e = some (v, d)) (hσ : ∀ s ∈ leaves d, σ s = none)
    (v' : V) (h' : eval O inp [] (e.edit σ) = some v') : v' = v := by
  have hr : replay O σ d = some v := by
    rw [replay_congr O σ Edit.none d hσ]
    exact replay_none O inp e [] (fun _ _ hl => by simp at hl) v d h
  exact (local_edits O inp σ e [] [] trivial v d h v' h' v hr).symm

end Fairlight.Derive
