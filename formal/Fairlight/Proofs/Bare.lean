import Fairlight.Proofs.Expr
import Fairlight.Proofs.Fits

/-!
# A faithful run

Every run of a plain expression the check pass says nothing of makes a
value its type holds (`expr_sound`), and some run makes one with every list
in it full (`expr_faithful`): the run T2 takes of a part. A value a type
holds has a bare number where the type says one, a join of a whole and a
bare number being held as the bare one (`holds_faith`).
-/

namespace Fairlight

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

theorem Fields.joinWith_lookup (k : String) (fb : Fields) : (fa : Fields) →
    (fa.joinWith fb).lookup k = (fa.lookup k).map fun t => t.join ((fb.lookup k).getD .unknown)
  | .nil => rfl
  | .cons j t rest => by
    simp only [Fields.joinWith, Fields.lookup]
    split <;> simp_all [Fields.joinWith_lookup k fb rest]

/-- A join is a bare number only where a side is. -/
theorem join_bare {a b : Ty} (h : a.join b = .num (.known .none)) :
    a = .num (.known .none) ∨ b = .num (.known .none) := by
  rw [Ty.join.eq_def] at h
  split at h
  · exact .inl h
  · split at h
    all_goals first
      | (left; simp_all; done)
      | (right; simp_all; done)
      | (simp at h; done)
      | (split at h <;> simp [Ty.joinRest] at h <;> split at h <;> (try split at h) <;> simp at h)
      | (simp only [Ty.joinRest] at h; split at h <;> (try split at h) <;> simp at h)

theorem mem_of_lookup' {β} {l : List (String × β)} {k : String} {b : β} (h : l.lookup k = some b) :
    (k, b) ∈ l := by
  obtain ⟨l₁, l₂, rfl, _⟩ := List.lookup_eq_some_iff.1 h
  simp

/-- **A faithful run.** A plain part the check pass says nothing of has a
run that makes a value its type holds, with every list in it full. -/
theorem expr_faithful (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (hfull : ∀ n v, vals.lookup n = some v → v.Full) (e : Expr) (hp : e.plain tys = true)
    (hr : (synth tys e).2 = false) : ∃ v, .ok v ∈ evalAll tys vals e ∧ holds v (synth tys e).1 = true ∧ v.Full := by
  obtain ⟨v, hv, hf⟩ := expr_some tys vals henv htys hfull e hp hr
  exact ⟨v, hv, good_holds (expr_sound tys vals henv htys e hp hr _ hv), hf⟩

end Fairlight
