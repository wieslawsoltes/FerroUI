/-!
  # FerroLean.Src.FerroUIDesignerPreview.RsxAnimation
-/

namespace FerroLean.Src.FerroUIDesignerPreview.RsxAnimation

def hostedSpan (mapped : Option Nat) (routeEndpoint : Option Bool) (transSpan : Option Nat) : Option Nat :=
  match mapped with
  | none => none
  | some decl =>
    match routeEndpoint with
    | some false => transSpan.orElse (fun _ => some decl)
    | _ => some decl

theorem hosted_state_span_endpoint_falls_back_to_declaration (decl : Nat) (ts : Option Nat) :
    hostedSpan none (some false) ts = none ∧
    hostedSpan (some decl) none ts = some decl ∧
    hostedSpan (some decl) (some true) ts = some decl := by
  simp [hostedSpan]

end FerroLean.Src.FerroUIDesignerPreview.RsxAnimation
