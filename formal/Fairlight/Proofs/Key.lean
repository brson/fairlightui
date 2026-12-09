import Fairlight.Check
import Fairlight.Proofs.Union

/-!
# A `for`'s key

`check::repetition_key` holds a `for`'s key to naming a repetition by its
type, which `keySays` models: something wrong in the expression, or a member
of its type no value of which is a key (`Ty.keyless`). At run time a key is
what `Value::identity` names, which `Value.isKey` models.

- `key_sound`, T1: where the check pass says nothing of a plain key, and
  is sure of its type, every run makes a key, or is refused for a magnitude.
- `key_no_false_alarm`, T2 of a type with no union: where it says
  something, some run is refused or makes what is no key.
- `key_no_false_alarm_some`, T2 of any type: where it says something, some
  values of the names' types make such a run. A union is refused for one
  member, and a name of a union holds one value, which need not be of it.
-/

namespace Fairlight

theorem Tys.keyless_eq : (ts : Tys) → ts.keyless = ts.toList.any Ty.keyless
  | .nil => by simp [Tys.keyless]
  | .cons t ts => by simp [Tys.keyless, Tys.keyless_eq ts]

theorem Tys.unsure_eq : (ts : Tys) → ts.unsure = ts.toList.any Ty.unsure
  | .nil => by simp [Tys.unsure]
  | .cons t ts => by simp [Tys.unsure, Tys.unsure_eq ts]

/-- Of a type the check pass is sure of and lets through as a key, every
value is a key. -/
theorem key_of_conforms (t : Ty) (hu : t.unsure = false) (hk : t.keyless = false) (v : Value)
    (hc : conforms v t = true) : v.isKey = true := by
  cases t with
  | either ts =>
    rw [Ty.unsure, Tys.unsure_eq, List.any_eq_false] at hu
    rw [Ty.keyless, Tys.keyless_eq, List.any_eq_false] at hk
    rw [conforms, anyConforms_eq, List.any_eq_true] at hc
    obtain ⟨m, hm, hc⟩ := hc
    have := Tys.sizeOf_lt_of_mem ts hm
    exact key_of_conforms m (by simpa using hu m hm) (by simpa using hk m hm) v hc
  | num u => cases u <;> cases v <;> simp_all [conforms, Value.isKey]
  | _ => cases v <;> simp_all [conforms, Ty.unsure, Ty.keyless, Value.isKey]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-- Where the check pass refuses a key's type, there is a place in it,
through a union's members, such that every value with a value of the
place's type there is no key. -/
theorem keyless_bad (t : Ty) (hk : t.keyless = true) :
    ∃ q b, t.via q = some b ∧ ∀ v : Value, v.Via q (Faith b) → v.isKey = false := by
  cases t with
  | either ts =>
    rw [Ty.keyless, Tys.keyless_eq, List.any_eq_true] at hk
    obtain ⟨m, hm, hmk⟩ := hk
    have := Tys.sizeOf_lt_of_mem ts hm
    obtain ⟨q, b, hq, hb⟩ := keyless_bad m hmk
    exact ⟨.member m :: q, b, by simp [Ty.via, hm, hq], fun v hv => hb v hv⟩
  | _ =>
    refine ⟨[], _, Ty.via_nil _, fun v hv => ?_⟩
    simp only [Value.Via, Faith] at hv
    cases v <;> simp_all [conforms, Ty.keyless, Value.isKey]
termination_by sizeOf t
decreasing_by all_goals (subst_vars; simp <;> omega)

/-- Of a type with no union that the check pass refuses as a key, no value
is a key. -/
theorem keyless_simple (t : Ty) (hn : t.simple = true) (hk : t.keyless = true) (v : Value)
    (hc : conforms v t = true) : v.isKey = false := by
  cases t <;> cases v <;> simp_all [Ty.simple, Ty.keyless, conforms, Value.isKey]

/-- **T1 of a `for`'s key.** Where the check pass says nothing of a plain
key, and is sure of its type, every run names a repetition, or is refused
for a magnitude. -/
theorem key_sound (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (e : Expr) (hp : e.plain tys = true)
    (hc : keySays tys e = false) (hu : (synth tys e).1.unsure = false) :
    ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ v.isKey = true := by
  unfold keySays at hc
  simp only [Bool.or_eq_false_iff] at hc
  obtain ⟨h2, hk⟩ := hc
  intro o ho
  rcases expr_sound tys vals henv htys e hp h2 o ho with h | ⟨v, rfl, hv⟩
  · exact .inl h
  · exact .inr ⟨v, rfl, key_of_conforms _ hu hk v hv⟩

/-- **T2 of a `for`'s key, of a type with no union.** Where the check pass
says something of a plain key, some run is refused or makes what names no
repetition. -/
theorem key_no_false_alarm (tys : List (String × Ty)) (vals : List (String × Value)) (henv : Holds tys vals)
    (htys : ∀ n t, tys.lookup n = some t → t.wf = true) (hfull : ∀ n v, vals.lookup n = some v → v.Full)
    (e : Expr) (hp : e.plain tys = true) (hn : (synth tys e).1.simple = true) (hc : keySays tys e = true) :
    .refused ∈ evalAll vals e ∨ ∃ v, .ok v ∈ evalAll vals e ∧ v.isKey = false := by
  unfold keySays at hc
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_or] at hc
    obtain ⟨v, hv, hh, -⟩ := expr_faithful tys vals henv htys hfull e hp h2
    exact .inr ⟨v, hv, keyless_simple _ hn hc v hh⟩
  · exact .inl (expr_no_false_alarm tys vals henv htys hfull e hp h2)

/-- **T2 of a `for`'s key.** Where the check pass says something of a plain
key, some values of the names' types make a run that is refused or makes
what names no repetition. -/
theorem key_no_false_alarm_some (tys : List (String × Ty)) (htys : ∀ n t, tys.lookup n = some t → t.wf = true)
    (e : Expr) (hp : e.plain tys = true) (hc : keySays tys e = true) :
    ∃ vals, Holds tys vals ∧ (∀ n v, vals.lookup n = some v → v.Full) ∧
      (.refused ∈ evalAll vals e ∨ ∃ v, .ok v ∈ evalAll vals e ∧ v.isKey = false) := by
  unfold keySays at hc
  cases h2 : (synth tys e).2
  · simp only [h2, Bool.false_or] at hc
    obtain ⟨q, b, hq, hb⟩ := keyless_bad _ hc
    obtain ⟨vals, henv, hfull, v, hv, hvb⟩ := expr_reaches tys htys e hp h2 q b hq
    exact ⟨vals, henv, hfull, .inr ⟨v, hv, hb v hvb⟩⟩
  · obtain ⟨vals, henv, hfull⟩ := env_some tys htys
    exact ⟨vals, henv, hfull, .inl (expr_no_false_alarm tys vals henv htys hfull e hp h2)⟩

end Fairlight
