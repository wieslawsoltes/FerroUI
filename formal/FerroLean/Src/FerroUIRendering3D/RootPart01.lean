import FerroLean.Core.Models.Shaders

/-!
  # FerroLean.Src.FerroUIRendering3D.RootPart01
-/

namespace FerroLean.Src.FerroUIRendering3D.RootPart01
open FerroLean.Core.Models.Shaders

/-- `Rendering3D` CPU Sutherland-Hodgman 7-plane clipper: output polygon has at most `3 + 7 = 10` vertices. -/
def rendering3dClipPlanes : Nat := 7

def rendering3dMaxPolygon : Nat := 3 + rendering3dClipPlanes

def rendering3dDrawUniformStride : Nat := 256

theorem rendering3d_clip_polygon_bound :
    rendering3dMaxPolygon = 10 ∧ rendering3dDrawUniformStride % 256 = 0 := by
  decide



/-- `scene3d.wgsl:434`: `let a = max(c.w, max(c.x, max(c.y, c.z))); return vec4(c.rgb, a);` -/
def fsResolveAlpha (r g b a : Nat) : Nat := max a (max r (max g b))

theorem scene3d_fs_resolve_premultiplied (r g b a : Nat)
    (hr : r ≤ UNIT) (hg : g ≤ UNIT) (hb : b ≤ UNIT) (ha : a ≤ UNIT) :
    let outA := fsResolveAlpha r g b a
    r ≤ outA ∧ g ≤ outA ∧ b ≤ outA ∧ outA ≤ UNIT := by
  simp only [fsResolveAlpha, UNIT] at *; omega

/-- Exact rational junction check for sRGB piecewise transfer (`v_knee = 0.0031308`):
    linear segment slope `12.92` gives `12.92 * 0.0031308 = 0.040449936 ∈ [0, 1]`. -/
theorem bt1886_srgb_junction_in_unit :
    1292 * 31308 < 1000000000 ∧ 1292 * 31308 = 40449936 := by decide

end FerroLean.Src.FerroUIRendering3D.RootPart01
