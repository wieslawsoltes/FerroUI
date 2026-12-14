/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.Network
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.Network

def resolvePort (p : Option Nat) : Option Nat :=
  match p with
  | none => some 80
  | some n => if n ≤ 65535 then some n else none

def normPath (cs : List Char) : List Char :=
  match cs with
  | '/' :: _ => cs
  | _ => '/' :: cs

theorem http_request_url_scheme_port_and_leading_slash (n : Nat) (cs : List Char) :
    resolvePort none = some 80 ∧
    ((resolvePort (some n)).isSome = true ↔ n ≤ 65535) ∧
    (normPath cs).head? = some '/' := by
  unfold resolvePort normPath
  refine ⟨rfl, ?_, ?_⟩
  · by_cases h : n ≤ 65535 <;> simp [h]
  · cases cs with
    | nil => rfl
    | cons c tl => by_cases h : c = '/' <;> simp [h]

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.Network
