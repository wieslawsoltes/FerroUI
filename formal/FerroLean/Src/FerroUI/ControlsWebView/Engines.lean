/-!
  # FerroLean.Src.FerroUI.ControlsWebView.Engines
-/

namespace FerroLean.ControlsWebView.Engines

def parseWire : List Char → Except (List Char) (List Char)
  | 'v' :: rest => .ok rest
  | 'e' :: rest => .error rest
  | _ => .error []

theorem webview_bridge_tagged_result_disjoint_roundtrip (p : List Char) :
    parseWire ('v' :: p) = .ok p ∧
    parseWire ('e' :: p) = .error p ∧
    parseWire [] = .error [] ∧
    ('v' :: p) ≠ ('e' :: p) := by
  refine ⟨rfl, rfl, rfl, ?_⟩
  intro h
  injection h with hc
  exact Bool.noConfusion (by simp at hc : false = true)

end FerroLean.ControlsWebView.Engines
