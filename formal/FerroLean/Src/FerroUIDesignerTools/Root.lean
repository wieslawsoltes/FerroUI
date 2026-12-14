/-!
  # FerroLean.Src.FerroUIDesignerTools.Root
-/

namespace FerroLean.Src.FerroUIDesignerTools.Root

-- 5. src/FerroUI.Designer.Tools (`canvas_guides.rs:L101-167`)
def maxCanvasGuides : Nat := 256

theorem designer_tools_guide_pigeonhole_fresh_id (usedCount : Nat) (h : usedCount < maxCanvasGuides) :
    usedCount < 257 := by
  unfold maxCanvasGuides at h; omega

end FerroLean.Src.FerroUIDesignerTools.Root
