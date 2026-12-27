/-!
  # FerroLean.Src.Browser.FerroUIBrowser.RootPart02
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.RootPart02

theorem browser_anchored_edit_utf16_length_conservation
    (oldLen newLen start_ end_ : Int)
    (_h1 : 0 ≤ start_) (_h2 : start_ ≤ end_) (_h3 : end_ ≤ oldLen)
    (h4 : start_ ≤ end_ + (newLen - oldLen)) :
    let newEnd := end_ + (newLen - oldLen)
    start_ ≤ newEnd ∧ oldLen - (end_ - start_) + (newEnd - start_) = newLen := by
  dsimp only
  omega

/-- Browser input handler and text input method disposal (`browser_input_handler.rs`,
    `browser_text_input_method.rs`): once disposed, the root and client are retired, active
    composition stops, late root/client registrations are rejected, and selection-only mirror
    never writes to the hidden `<input>` during an active composition or exact-edit connection. -/
structure BrowserInputLifetime where
  disposed : Bool
  hasRoot : Bool
  hasClient : Bool
  isComposing : Bool
  generation : Nat
  deriving DecidableEq

def disposeBrowserInput (s : BrowserInputLifetime) : BrowserInputLifetime :=
  if s.disposed then s
  else { disposed := true, hasRoot := false, hasClient := false, isComposing := false, generation := s.generation + 1 }

def setLateInputRoot (s : BrowserInputLifetime) : BrowserInputLifetime :=
  if s.disposed then s else { s with hasRoot := true }

def setLateTextClient (s : BrowserInputLifetime) : BrowserInputLifetime :=
  if s.disposed then s else { s with hasClient := true }

def shouldMirrorSelectionOnly (usesConnection isComposing hasClient : Bool) : Bool :=
  !usesConnection && !isComposing && hasClient

theorem browser_input_dispose_retires_and_selection_mirror_guarded
    (s : BrowserInputLifetime) (hOpen : s.disposed = false) (usesConnection isComposing hasClient : Bool) :
    let d := disposeBrowserInput s
    d.disposed = true ∧
    d.hasRoot = false ∧
    d.hasClient = false ∧
    d.isComposing = false ∧
    s.generation < d.generation ∧
    disposeBrowserInput d = d ∧
    (setLateInputRoot d).hasRoot = false ∧
    (setLateTextClient d).hasClient = false ∧
    shouldMirrorSelectionOnly true isComposing hasClient = false ∧
    shouldMirrorSelectionOnly usesConnection true hasClient = false := by
  cases usesConnection <;> cases isComposing <;> cases hasClient <;>
    simp [disposeBrowserInput, setLateInputRoot, setLateTextClient, shouldMirrorSelectionOnly, hOpen]

/-- `src/Browser/FerroUI.Browser/browser_overlay_surface_provider.rs`: pooled WebGPU/Canvas2D
    overlay `<canvas>` elements strictly dominate hosted DOM z-index (`hostZ + 1 + slot > hostZ`). -/
theorem browser_overlay_canvas_z_order_above_host (hostZ slot : Nat) :
    hostZ < hostZ + 1 + slot := by
  omega

end FerroLean.Src.Browser.FerroUIBrowser.RootPart02
