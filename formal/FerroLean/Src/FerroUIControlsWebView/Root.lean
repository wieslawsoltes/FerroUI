/-!
  # FerroLean.Src.FerroUIControlsWebView.Root
-/

namespace FerroLean.Src.FerroUIControlsWebView.Root

-- 21. src/FerroUI.Controls.WebView (`core_web_view2.rs:L78-92`)
def webviewLive (closed : Bool) (engineId : Nat) : Option Nat :=
  if !closed then some engineId else none

theorem controls_webview_closed_permanently_blocks_engine (eid : Nat) :
    webviewLive true eid = none ∧ webviewLive false eid = some eid := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIControlsWebView.Root
