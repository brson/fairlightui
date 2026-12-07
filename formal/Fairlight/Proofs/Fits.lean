import Fairlight.Fits
import Fairlight.Proofs.Laws

/-!
# `fits` is sound

Where `fits` says a type fits a declared one, every value of the first is a
value of the second: what a component's argument checked by `fits` holds,
its parameter's type takes. That is the boundary half of T1.

It is sound where the check pass is sure, which is of a *definite* type: one
with no `unknown` in it, and no number of unknown unit. Of the others it
lets through what could be right, which is the check pass's rule
everywhere: an unknown fits anything, and a number of some unit fits any
number.
-/

namespace Fairlight

mutual

/-- No `unknown` in it, and no number of unknown unit. -/
def Ty.definite : Ty → Bool
  | .unknown => false
  | .num .unknown => false
  | .list t => t.definite
  | .tuple ts => ts.definite
  | .record fs => fs.definite
  | .either ts => ts.definite
  | .tagged _ ts => ts.definite
  | _ => true

def Tys.definite : Tys → Bool
  | .nil => true
  | .cons t ts => t.definite && ts.definite

def Fields.definite : Fields → Bool
  | .nil => true
  | .cons _ t fs => t.definite && fs.definite

end

theorem fitsAll_eq (d : Ty) : (ts : Tys) → fitsAll ts d = ts.toList.all (fits · d)
  | .nil => by simp [fitsAll]
  | .cons t ts => by simp [fitsAll, fitsAll_eq d ts]

theorem fitsAny_eq (g : Ty) : (ds : Tys) → fitsAny g ds = ds.toList.any (fits g ·)
  | .nil => by simp [fitsAny]
  | .cons d ds => by simp [fitsAny, fitsAny_eq g ds]

theorem lookupFits_eq (k : String) (u : Ty) : (a : Fields) → lookupFits a k u = (a.lookup k).any (fits · u)
  | .nil => by simp [lookupFits, Fields.lookup]
  | .cons j t r => by
    simp only [lookupFits, Fields.lookup]
    split <;> simp [lookupFits_eq k u r]

theorem fieldsFit_eq (a : Fields) : (b : Fields) →
    fieldsFit a b = b.toList.all fun p => (a.lookup p.1).any (fits · p.2)
  | .nil => by simp [fieldsFit]
  | .cons k u rest => by simp [fieldsFit, lookupFits_eq, fieldsFit_eq a rest]

theorem Tys.definite_of_mem {t : Ty} : (ts : Tys) → ts.definite = true → t ∈ ts.toList → t.definite = true
  | .nil, _, hm => by simp at hm
  | .cons u us, hd, hm => by
    simp only [Tys.definite, Bool.and_eq_true] at hd
    simp only [Tys.toList_cons, List.mem_cons] at hm
    rcases hm with rfl | hm
    · exact hd.1
    · exact Tys.definite_of_mem us hd.2 hm

theorem Fields.definite_of_lookup {k : String} {t : Ty} : (fs : Fields) → fs.definite = true →
    fs.lookup k = some t → t.definite = true
  | .nil, _, hl => by simp [Fields.lookup] at hl
  | .cons j u rest, hd, hl => by
    simp only [Fields.definite, Bool.and_eq_true] at hd
    simp only [Fields.lookup] at hl
    split at hl
    · cases hl; exact hd.1
    · exact Fields.definite_of_lookup rest hd.2 hl

theorem Fields.mem_of_lookup {k : String} {t : Ty} : (fs : Fields) → fs.lookup k = some t → (k, t) ∈ fs.toList
  | .nil, hl => by simp [Fields.lookup] at hl
  | .cons j u rest, hl => by
    simp only [Fields.lookup] at hl
    split at hl
    · next hj => cases hl; simp at hj; simp [hj]
    · simp [Fields.mem_of_lookup rest hl]

/-- A union declared, of a got type that is neither unknown nor a union:
it fits where it fits a member. -/
theorem fits_either_right (g : Ty) (ds : Tys) (hu : g ≠ .unknown) (he : ∀ ts, g ≠ .either ts) :
    fits g (.either ds) = fitsAny g ds := by
  cases g <;> simp_all [fits]

mutual

/-- **`fits` is sound.** A value of a definite type that fits a declared one
is a value of the declared one. -/
theorem fits_sound (v : Value) (g d : Ty) (hg : g.definite = true) (hf : fits g d = true)
    (hc : conforms v g = true) : conforms v d = true := by
  -- An unknown declared takes anything.
  by_cases hdu : d = .unknown
  · subst hdu; simp [conforms]
  -- A union got: the value is of one of its members, and each fits.
  by_cases hge : ∃ ts, g = .either ts
  · obtain ⟨ts, rfl⟩ := hge
    have hall : fitsAll ts d = true := by
      cases d <;> simp_all [fits]
    rw [fitsAll_eq, List.all_eq_true] at hall
    rw [conforms, anyConforms_eq, List.any_eq_true] at hc
    obtain ⟨m, hm, hcm⟩ := hc
    have := Tys.sizeOf_lt_of_mem ts hm
    exact fits_sound v m d (Tys.definite_of_mem ts (by simpa [Ty.definite] using hg) hm) (hall m hm) hcm
  have hgu : g ≠ .unknown := by rintro rfl; simp [Ty.definite] at hg
  -- A union declared: the value is of a member the got type fits.
  by_cases hde : ∃ ds, d = .either ds
  · obtain ⟨ds, rfl⟩ := hde
    rw [fits_either_right g ds hgu (fun ts h => hge ⟨ts, h⟩), fitsAny_eq, List.any_eq_true] at hf
    obtain ⟨m, hm, hfm⟩ := hf
    have := Tys.sizeOf_lt_of_mem ds hm
    rw [conforms, anyConforms_eq, List.any_eq_true]
    exact ⟨m, hm, fits_sound v g m hg hfm hc⟩
  cases g <;> cases d
  case list.list a b =>
    simp only [fits] at hf
    cases v with
    | list xs =>
      simp only [conforms, List.all_eq_true] at hc ⊢
      exact fun x hx => fits_sound x a b (by simpa [Ty.definite] using hg) hf (hc x hx)
    | _ => simp [conforms] at hc
  case tuple.list ts b =>
    simp only [fits] at hf
    cases v with
    | list xs =>
      simp only [conforms, List.all_eq_true] at hc ⊢
      intro x hx
      obtain ⟨t, ht, hct⟩ := argsConform_mem xs ts hc x hx
      rw [fitsAll_eq, List.all_eq_true] at hf
      have := Tys.sizeOf_lt_of_mem ts ht
      exact fits_sound x t b (Tys.definite_of_mem ts (by simpa [Ty.definite] using hg) ht) (hf t ht) hct
    | _ => simp [conforms] at hc
  case tuple.tuple xs ys =>
    simp only [fits] at hf
    cases v with
    | list vs =>
      simp only [conforms] at hc ⊢
      exact fitsArgs_sound vs xs ys (by simpa [Ty.definite] using hg) hf hc
    | _ => simp [conforms] at hc
  case record.record fa fb =>
    simp only [fits, fieldsFit_eq, Bool.and_eq_true, beq_iff_eq, List.all_eq_true] at hf
    obtain ⟨hlen, hf⟩ := hf
    cases v with
    | record xs =>
      simp only [conforms, Bool.and_eq_true, beq_iff_eq] at hc ⊢
      obtain ⟨hxl, hc⟩ := hc
      refine ⟨hxl.trans hlen, ?_⟩
      rw [allConform_eq, List.all_eq_true]
      intro ⟨k, u⟩ hku
      obtain ⟨t, ht, hft⟩ := (Option.any_eq_true _ _).1 (hf (k, u) hku)
      obtain ⟨x, hx, hcx⟩ := (Option.any_eq_true _ _).1 (allConform_lookup xs k t fa hc ht)
      have := Fields.sizeOf_lt_of_mem fb hku
      have : sizeOf t < sizeOf fa := Fields.sizeOf_lt_of_mem fa (Fields.mem_of_lookup fa ht)
      simp only [hx, Option.any_some]
      exact fits_sound x t u (Fields.definite_of_lookup fa (by simpa [Ty.definite] using hg) ht) hft hcx
    | _ => simp [conforms] at hc
  case tagged.tagged f xs g ys =>
    simp only [fits, Bool.and_eq_true, beq_iff_eq] at hf
    cases v with
    | call n vs =>
      simp only [conforms, Bool.and_eq_true, beq_iff_eq] at hc ⊢
      exact ⟨hc.1.trans hf.1, fitsArgs_sound vs xs ys (by simpa [Ty.definite] using hg) hf.2 hc.2⟩
    | _ => simp [conforms] at hc
  case num.num a b =>
    rcases a with a | _ <;> rcases b with b | _
    · -- One quantity, of the value's: the quantity is an equality.
      simp only [fits] at hf
      cases v with
      | num u => simp_all [conforms, Unit.sameQuantity]
      | int => cases b <;> simp_all [conforms, Unit.sameQuantity, Unit.quantity]
      | _ => simp [conforms] at hc
    · cases v <;> simp_all [conforms]
    all_goals simp [Ty.definite] at hg
  case num.int a =>
    cases a <;> simp_all [fits, Ty.definite]
  case int.num b =>
    rcases b with b | _
    · cases b <;> cases v <;> simp_all [fits, conforms]
    · cases v <;> simp_all [conforms]
  -- Most pairs do not fit at all.
  all_goals first | (simp [fits] at hf; done) | skip
  all_goals (cases v <;> simp_all [fits, conforms, Ty.definite])
termination_by sizeOf g + sizeOf d
decreasing_by all_goals (subst_vars; simp <;> omega)

/-- A call's arguments, each of a definite type that fits its declared one,
are each of the declared one. -/
theorem fitsArgs_sound (vs : List Value) (xs ys : Tys) (hd : xs.definite = true)
    (hf : fitsArgs xs ys = true) (hc : argsConform vs xs = true) : argsConform vs ys = true := by
  match vs, xs, ys with
  | [], .nil, .nil => simp [argsConform]
  | v :: vs, .cons x xs, .cons y ys =>
    simp only [fitsArgs, argsConform, Tys.definite, Bool.and_eq_true] at hf hc hd ⊢
    exact ⟨fits_sound v x y hd.1 hf.1 hc.1, fitsArgs_sound vs xs ys hd.2 hf.2 hc.2⟩
  | [], .cons _ _, _ | _ :: _, .nil, _ => simp [argsConform] at hc
  | _, .nil, .cons _ _ | _, .cons _ _, .nil => simp [fitsArgs] at hf
termination_by sizeOf xs + sizeOf ys
decreasing_by all_goals (subst_vars; simp <;> omega)

end

end Fairlight
