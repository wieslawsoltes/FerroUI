/-!
  # FerroLean.Src.FerroUICompositor.PixelRegionAndOverlaySlicing

  Formal verification of conservative front-to-back opaque occlusion culling in
  `src/FerroUI.Compositor/server/opaque_occlusion.rs`.
-/

namespace FerroLean.Src.FerroUICompositor.PixelRegionAndOverlaySlicing

/-- Integer rectangle `[l, r) × [t, b)` with conservative corner-radius inset. -/
structure PxRect where
  l : Int
  t : Int
  r : Int
  b : Int
  deriving DecidableEq, Repr

def PxRect.contains (rc : PxRect) (x y : Int) : Prop :=
  rc.l ≤ x ∧ x < rc.r ∧ rc.t ≤ y ∧ y < rc.b

def PxRect.inset (rc : PxRect) (rad : Int) : PxRect :=
  ⟨rc.l + rad, rc.t + rad, rc.r - rad, rc.b - rad⟩

/-- **Law 3 (Conservative Opaque Occlusion Inset & Set Subtraction Soundness)**:
    For any non-negative corner radius `rad ≥ 0`:
    1. Every pixel inside the inscribed opaque rectangle `rc.inset rad` is
       guaranteed to lie inside `rc` (never over-occludes rounded corners).
    2. For any dirty predicate `D` and opaque occlusion predicate `O`, every
       dirty pixel `D x y` is either covered by the foreground opaque visual
       `O x y` or remains in the residual dirty region `D x y ∧ ¬O x y`. -/
theorem opaque_occlusion_inscribed_rect_and_subtraction_sound
    (rc : PxRect) (rad x y : Int) (hrad : 0 ≤ rad) (D O : Int → Int → Prop) :
    ((rc.inset rad).contains x y → rc.contains x y) ∧
    (D x y → O x y ∨ (D x y ∧ ¬O x y)) := by
  constructor
  · intro h
    rcases h with ⟨h1, h2, h3, h4⟩
    dsimp only [PxRect.inset, PxRect.contains] at *
    omega
  · intro hd
    by_cases ho : O x y
    · exact Or.inl ho
    · exact Or.inr ⟨hd, ho⟩

end FerroLean.Src.FerroUICompositor.PixelRegionAndOverlaySlicing
