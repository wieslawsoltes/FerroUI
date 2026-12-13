/-!
  # FerroLean.Src.FerroUI.OpenGL.Surfaces
-/

namespace FerroLean.OpenGL.Surfaces

inductive SurfaceKindTag | gl | metal | vulkan | d3d deriving DecidableEq

def tryGetGlSurface (tag : SurfaceKindTag) (val : Nat) : Option Nat :=
  if tag = .gl then some val else none

theorem gl_platform_surface_type_indexed_lookup_sound (tag : SurfaceKindTag) (val v : Nat) :
    tryGetGlSurface tag val = some v ↔ tag = .gl ∧ v = val := by
  cases tag <;> simp [tryGetGlSurface, eq_comm]

end FerroLean.OpenGL.Surfaces
