import Fairlight.Ty
import Fairlight.Proofs.NoFalseAlarm

/-!
# Lookups in a record's fields

A binding holds a value as it is, so what is left here is what the proofs
ask of a record value's fields.
-/

namespace Fairlight

theorem mem_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    (k, x) ∈ fs := by
  obtain ⟨l₁, l₂, rfl, _⟩ := List.lookup_eq_some_iff.1 h
  simp

theorem key_of_lookup {fs : List (String × Value)} {k : String} {x : Value} (h : fs.lookup k = some x) :
    k ∈ fs.map Prod.fst :=
  List.mem_map.2 ⟨(k, x), mem_of_lookup h, rfl⟩

end Fairlight
