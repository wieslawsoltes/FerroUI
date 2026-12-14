/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.Clipboard
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.Clipboard

def readClip (fmtNonEmpty validAppId : Bool) (appHit platHit : Option Nat) : Option Nat :=
  if !fmtNonEmpty then none
  else if validAppId then appHit.orElse (fun _ => platHit)
  else platHit

theorem clipboard_data_empty_format_rejected_and_app_shortcircuit
    (validApp : Bool) (v : Nat) (plat : Option Nat) :
    readClip false validApp (some v) plat = none ∧
    readClip true true (some v) plat = some v ∧
    readClip true false (some v) plat = plat := by
  cases validApp <;> simp [readClip, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.Clipboard
