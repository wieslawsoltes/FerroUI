/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsEvents.Root
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsEvents.Root

-- 5. src/Behaviors/FerroUI.Xaml.Interactions.Events (`pointer_events_behavior.rs:L46-115`)
structure PointerTokens where
  pressed  : Option Nat
  released : Option Nat
  moved    : Option Nat
  deriving Repr, DecidableEq

def attachPointerTokens (a b c : Nat) : PointerTokens := ⟨some a, some b, some c⟩

def detachPointerTokens (_t : PointerTokens) : PointerTokens := ⟨none, none, none⟩

theorem behaviors_events_detach_idempotent_and_clears (t : PointerTokens) (a b c : Nat) :
    detachPointerTokens (detachPointerTokens t) = detachPointerTokens t ∧
    detachPointerTokens (attachPointerTokens a b c) = ⟨none, none, none⟩ := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsEvents.Root
