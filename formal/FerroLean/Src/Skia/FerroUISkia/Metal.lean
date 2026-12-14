/-!
  # FerroLean.Src.Skia.FerroUISkia.Metal
-/

namespace FerroLean.Src.Skia.FerroUISkia.Metal

def metalExports : List String :=
  ["try_get_metal_surface", "IMetalDevice", "IMetalExternalObjectsFeature",
   "IMetalExternalTexture", "IMetalPlatformSurface", "IMetalPlatformSurfaceRenderTarget",
   "IMetalPlatformSurfaceRenderingSession", "IMetalSharedEvent"]

theorem skia_metal_facade_reexports_eight_distinct_contracts :
    metalExports.length = 8 ∧ metalExports.Nodup := by
  decide

end FerroLean.Src.Skia.FerroUISkia.Metal
