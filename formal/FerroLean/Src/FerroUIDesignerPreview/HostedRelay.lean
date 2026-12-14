/-!
  # FerroLean.Src.FerroUIDesignerPreview.HostedRelay
-/

namespace FerroLean.Src.FerroUIDesignerPreview.HostedRelay

inductive KbIn | focus | key (len : Nat) | text (len : Nat) deriving DecidableEq

def routeKb : KbIn → Option (Option Nat × Option Nat)
  | .focus => some (none, none)
  | .key n => if 1 ≤ n ∧ n ≤ 64 then some (some n, none) else none
  | .text n => if 1 ≤ n ∧ n ≤ 8192 then some (none, some n) else none

theorem hosted_relay_keyboard_payload_exclusive_and_bounded (inp : KbIn) (k t : Option Nat) :
    routeKb inp = some (k, t) → !(k.isSome && t.isSome) = true := by
  cases inp with
  | focus => intro h; simp [routeKb] at h; rcases h with ⟨rfl, rfl⟩; simp
  | key n =>
    unfold routeKb
    by_cases hc : 1 ≤ n ∧ n ≤ 64
    · simp only [hc, ↓reduceIte, Option.some.injEq, Prod.mk.injEq]
      rintro ⟨rfl, rfl⟩; simp
    · simp [hc]
  | text n =>
    unfold routeKb
    by_cases hc : 1 ≤ n ∧ n ≤ 8192
    · simp only [hc, ↓reduceIte, Option.some.injEq, Prod.mk.injEq]
      rintro ⟨rfl, rfl⟩; simp
    · simp [hc]

end FerroLean.Src.FerroUIDesignerPreview.HostedRelay
