/-!
  # FerroLean.Src.FerroUIDesignerSupport.RootPart02
-/

namespace FerroLean.Src.FerroUIDesignerSupport.RootPart02

def regFixture (entries : List Nat) (name : Nat) : Bool × List Nat :=
  if name ∈ entries ∨ entries.length ≥ 32 then (false, entries)
  else (true, name :: entries)

theorem preview_fixture_registry_cap_32_and_nodup (entries : List Nat) (name : Nat)
    (hlen : entries.length ≤ 32) (hnd : entries.Nodup) :
    (regFixture entries name).2.length ≤ 32 ∧
    (regFixture entries name).2.Nodup := by
  unfold regFixture
  by_cases h : name ∈ entries ∨ entries.length ≥ 32
  · simp [h, hlen, hnd]
  · simp only [h, ↓reduceIte, List.length_cons, List.nodup_cons]
    exact ⟨by omega, fun hm => h (Or.inl hm), hnd⟩

end FerroLean.Src.FerroUIDesignerSupport.RootPart02
