/-!
  # FerroLean.Src.FerroUIMedia3D.Root
-/

namespace FerroLean.Src.FerroUIMedia3D.Root

/-- Fixed `scene_compiler::fitted_planes` perspective positivity guard (fixes Bug #3!):
    clamps `fittedNear > 0` and `fittedFar > fittedNear` so perspective frustum NEVER inverts! -/
def fittedPerspectivePlanes (near far : Int) : Int × Int :=
  let fFar  := max 2 far
  let fNear := max 1 (min near (fFar - 1))
  (fNear, fFar)

theorem media3d_fitted_planes_positive_ordered (near far : Int) :
    let (fn, ff) := fittedPerspectivePlanes near far
    0 < fn ∧ fn < ff := by
  unfold fittedPerspectivePlanes
  omega

/-- `MeshGeometry3D::triangle_indices`: keeping only valid triplets guarantees `len % 3 = 0` and every idx `< vertexCount`. -/
def filterValidTris (vertexCount : Nat) : List (Int × Int × Int) → List Nat
  | [] => []
  | (a, b, c) :: rest =>
      if 0 ≤ a ∧ a < vertexCount ∧ 0 ≤ b ∧ b < vertexCount ∧ 0 ≤ c ∧ c < vertexCount then
        a.toNat :: b.toNat :: c.toNat :: filterValidTris vertexCount rest
      else filterValidTris vertexCount rest

theorem media3d_mesh_tris_div3_and_in_bounds (vc : Nat) (tris : List (Int × Int × Int)) :
    (filterValidTris vc tris).length % 3 = 0 ∧
    (filterValidTris vc tris).all (· < vc) = true := by
  induction tris with
  | nil => simp [filterValidTris]
  | cons t rest ih =>
      rcases t with ⟨a, b, c⟩
      unfold filterValidTris
      split
      · rename_i hV
        simp only [List.length_cons, List.all_cons, Bool.and_eq_true, decide_eq_true_eq]
        refine ⟨by omega, ?_⟩
        exact ⟨by omega, by omega, by omega, ih.2⟩
      · exact ih

/-- Fixed `MeshBvh` axis-parallel ray–AABB check (fixes Bug #2!):
    when `dir_axis = 0`, checks `boxMin ≤ origin ∧ origin ≤ boxMax` directly (avoiding `0 * ∞ = NaN` miss on box faces!). -/
def bvhParallelAxisContains (origin boxMin boxMax : Int) : Bool :=
  boxMin ≤ origin && origin ≤ boxMax

theorem media3d_bvh_face_grazing_ray_hits (boxMin boxMax : Int) (hBox : boxMin ≤ boxMax) :
    bvhParallelAxisContains boxMin boxMin boxMax = true ∧
    bvhParallelAxisContains boxMax boxMin boxMax = true := by
  unfold bvhParallelAxisContains
  simp [hBox]

end FerroLean.Src.FerroUIMedia3D.Root
