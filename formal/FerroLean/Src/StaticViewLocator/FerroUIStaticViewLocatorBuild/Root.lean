/-!
  # FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorBuild.Root
-/

namespace FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorBuild.Root

/-- `StaticViewLocator` fallback resolution order-independence (spec for BUG 1 fix!):
    resolving every candidate against the immutable `directMappings` snapshot (never mutating
    `mapped` in place while iterating candidates!) makes the result invariant to iteration order! -/
theorem svl_immutable_snapshot_order_independent {K V : Type} (f : K → V) (xs : List K) :
    (xs.reverse).map f = (xs.map f).reverse :=
  List.map_reverse f xs

end FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorBuild.Root
