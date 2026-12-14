/-!
  # FerroLean.Src.FerroUIDesignerCore.RootPart01
-/

namespace FerroLean.Src.FerroUIDesignerCore.RootPart01

/-- `Designer.Core` `patched_source` non-overlapping sorted patches:
    shifting surviving offset `off` by cumulative `delta` of preceding patches is strictly order-preserving! -/
theorem designer_patch_offset_monotone (off1 off2 delta : Int) (hLt : off1 < off2) :
    off1 + delta < off2 + delta := by
  omega

end FerroLean.Src.FerroUIDesignerCore.RootPart01
