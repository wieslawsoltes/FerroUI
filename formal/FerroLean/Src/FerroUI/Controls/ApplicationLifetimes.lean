/-!
  # FerroLean.Src.FerroUI.Controls.ApplicationLifetimes
-/

namespace FerroLean.Controls.ApplicationLifetimes

def doShutdownOk (force evCanceled hasOpenWin : Bool) : Bool :=
  force || (!evCanceled && !hasOpenWin)

theorem classic_desktop_shutdown_force_overrides_cancel (evC openW : Bool) :
    doShutdownOk true evC openW = true ∧
    doShutdownOk false true openW = false ∧
    doShutdownOk false evC true = false ∧
    doShutdownOk false false false = true := by
  cases evC <;> cases openW <;> decide

end FerroLean.Controls.ApplicationLifetimes
