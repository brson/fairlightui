import Fairlight.Want

/-!
# The model's lists as Lean's

`Tys` and `Fields` are their own inductives, so that the rules over them
are structural recursion; these say what each function over them is in
terms of `List`, which is what the proofs reason with.
-/

namespace Fairlight

def Tys.toList : Tys → List Ty
  | .nil => []
  | .cons t ts => t :: ts.toList

@[simp] theorem Tys.toList_nil : Tys.nil.toList = [] := rfl
@[simp] theorem Tys.toList_cons : (Tys.cons t ts).toList = t :: ts.toList := rfl

@[simp] theorem Tys.toList_ofList : (l : List Ty) → (Tys.ofList l).toList = l
  | [] => rfl
  | t :: ts => by simp [Tys.ofList, Tys.toList_ofList ts]

@[simp] theorem Tys.contains_eq (t : Ty) : (ts : Tys) → ts.contains t = ts.toList.contains t
  | .nil => rfl
  | .cons u us => by
    simp only [Tys.contains, Tys.contains_eq t us, Tys.toList_cons, List.contains_cons]

@[simp] theorem Tys.toList_snoc (t : Ty) : (ts : Tys) → (ts.snoc t).toList = ts.toList ++ [t]
  | .nil => rfl
  | .cons u us => by simp [Tys.snoc, Tys.toList_snoc t us]

theorem Tys.mem_addAll (t : Ty) : (all ts : Tys) →
    (t ∈ (all.addAll ts).toList ↔ t ∈ all.toList ∨ t ∈ ts.toList)
  | all, .nil => by simp [Tys.addAll]
  | all, .cons u us => by
    rw [Tys.addAll, Tys.mem_addAll t _ us]
    split <;> simp_all <;> grind

theorem Tys.allText_eq : (ts : Tys) → ts.allText = ts.toList.all Ty.isText
  | .nil => rfl
  | .cons t ts => by simp [Tys.allText, Tys.allText_eq ts]

def Ty.isIdent : Ty → Bool
  | .ident _ => true
  | _ => false

theorem Tys.allIdent_eq : (ts : Tys) → ts.allIdent = ts.toList.all Ty.isIdent
  | .nil => rfl
  | .cons t ts => by cases t <;> simp [Tys.allIdent, Ty.isIdent, Tys.allIdent_eq ts]

theorem anyConforms_eq (v : Value) : (ts : Tys) → anyConforms v ts = ts.toList.any (conforms v)
  | .nil => by simp [anyConforms]
  | .cons t ts => by simp [anyConforms, anyConforms_eq v ts]

theorem satisfiesAll_eq (w : Want) : (ts : Tys) → satisfiesAll w ts = ts.toList.all (satisfies w)
  | .nil => by simp [satisfiesAll]
  | .cons t ts => by rw [satisfiesAll]; simp [satisfiesAll_eq w ts]

/-- Whether a value conforms to a type is whether it conforms to one of its
members. -/
theorem conforms_members (v : Value) (t : Ty) : conforms v t = t.members.toList.any (conforms v) := by
  cases t <;> simp [Ty.members, conforms, anyConforms_eq]

end Fairlight

namespace Fairlight

theorem Tys.sizeOf_lt_of_mem {t : Ty} : (ts : Tys) → t ∈ ts.toList → sizeOf t < sizeOf ts
  | .nil, h => by simp at h
  | .cons u us, h => by
    simp only [Tys.toList_cons, List.mem_cons] at h
    rcases h with rfl | h
    · simp; omega
    · have := Tys.sizeOf_lt_of_mem us h; simp; omega

def Fields.toList : Fields → List (String × Ty)
  | .nil => []
  | .cons k t fs => (k, t) :: fs.toList

@[simp] theorem Fields.toList_nil : Fields.nil.toList = [] := rfl
@[simp] theorem Fields.toList_cons : (Fields.cons k t fs).toList = (k, t) :: fs.toList := rfl

@[simp] theorem Fields.toList_ofList : (l : List (String × Ty)) → (Fields.ofList l).toList = l
  | [] => rfl
  | (k, t) :: ts => by simp [Fields.ofList, Fields.toList_ofList ts]

theorem Fields.sizeOf_lt_of_mem {k : String} {t : Ty} : (fs : Fields) → (k, t) ∈ fs.toList → sizeOf t < sizeOf fs
  | .nil, h => by simp at h
  | .cons j u us, h => by
    simp only [Fields.toList_cons, List.mem_cons, Prod.mk.injEq] at h
    rcases h with ⟨rfl, rfl⟩ | h
    · simp; omega
    · have := Fields.sizeOf_lt_of_mem us h; simp; omega

theorem Fields.lookup_eq (k : String) : (fs : Fields) → fs.lookup k = fs.toList.lookup k
  | .nil => rfl
  | .cons j t fs => by
    simp only [Fields.lookup, Fields.toList_cons, List.lookup_cons, Fields.lookup_eq k fs]
    by_cases h : j = k
    · simp [h]
    · simp [h, beq_false_of_ne (Ne.symm h)]

theorem Fields.length_eq : (fs : Fields) → fs.length = fs.toList.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.length, Fields.length_eq fs]

@[simp] theorem Fields.widened_length : (fs : Fields) → fs.widened.length = fs.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.widened, Fields.length, Fields.widened_length fs]

@[simp] theorem Fields.joinWith_length (fb : Fields) : (fa : Fields) → (fa.joinWith fb).length = fa.length
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.joinWith, Fields.length, Fields.joinWith_length fb fs]

@[simp] theorem Fields.ofList_length : (l : List (String × Ty)) → (Fields.ofList l).length = l.length
  | [] => rfl
  | _ :: l => by simp [Fields.ofList, Fields.length, Fields.ofList_length l]

theorem Fields.hasKey_eq (k : String) : (fs : Fields) → fs.hasKey k = fs.toList.any (·.1 == k)
  | .nil => rfl
  | .cons _ _ fs => by simp [Fields.hasKey, Fields.hasKey_eq k fs]

theorem Fields.keysIn_eq (fb : Fields) : (fs : Fields) → fs.keysIn fb = fs.toList.all (fb.hasKey ·.1)
  | .nil => by simp [Fields.keysIn]
  | .cons _ _ fs => by simp [Fields.keysIn, Fields.keysIn_eq fb fs]

theorem satisfiesFields_eq (w : Want) : (fs : Fields) → satisfiesFields w fs = fs.toList.all (satisfies w ·.2)
  | .nil => by simp [satisfiesFields, Fields.toList]
  | .cons _ _ fs => by simp [satisfiesFields, Fields.toList, satisfiesFields_eq w fs]

theorem allConform_eq (fs : List (String × Value)) : (wanted : Fields) →
    allConform fs wanted = wanted.toList.all fun p => (fs.lookup p.1).any (conforms · p.2)
  | .nil => by simp [allConform]
  | .cons k t rest => by
    simp only [allConform, allConform_eq fs rest, Fields.toList_cons, List.all_cons]
    cases fs.lookup k <;> simp

end Fairlight
