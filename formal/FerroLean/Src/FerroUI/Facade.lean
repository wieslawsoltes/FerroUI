/-!
  # FerroLean.Src.FerroUI.Facade
-/

namespace FerroLean.Src.FerroUI.Facade

-- 1. src/FerroUI (`lib.rs:L139-143`)
def coreFacadeExports : List String := ["base", "controls", "markup"]

theorem ferroui_facade_always_exports_core_triad (optExtras : List String) :
    ∀ m ∈ coreFacadeExports, m ∈ coreFacadeExports ++ optExtras := by
  intro m hm
  exact List.mem_append_left optExtras hm

def facadeWeakFeature (media3d targetEnabled : Bool) : Bool :=
  media3d && targetEnabled

theorem ferroui_facade_media3d_weak_backend_propagation
    (media3d skia vello desktop : Bool) :
    (media3d = false →
      facadeWeakFeature media3d skia = false ∧
      facadeWeakFeature media3d vello = false ∧
      facadeWeakFeature media3d desktop = false) ∧
    (media3d = true →
      facadeWeakFeature media3d skia = skia ∧
      facadeWeakFeature media3d vello = vello ∧
      facadeWeakFeature media3d desktop = desktop) := by
  cases media3d <;> cases skia <;> cases vello <;> cases desktop <;> decide

theorem ferroui_facade_verified_feature_opt_in
    (verifiedFeature xamlFeature : Bool) :
    (verifiedFeature = false → facadeWeakFeature verifiedFeature xamlFeature = false) ∧
    (verifiedFeature = true → facadeWeakFeature verifiedFeature xamlFeature = xamlFeature) := by
  cases verifiedFeature <;> cases xamlFeature <;> decide

end FerroLean.Src.FerroUI.Facade
