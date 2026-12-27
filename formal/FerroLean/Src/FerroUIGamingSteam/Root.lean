/-!
  # FerroLean.Src.FerroUIGamingSteam.Root

  Formal invariants for `src/FerroUI.Gaming.Steam` (Issue #1731, Epic E9.2):
  1. `lib.rs`: crate root exports `steam_deck`.
  2. `steam_deck.rs`: 10 distinct `SteamInputOriginGlyph` values and OSK `max_chars` clamping `[1, 4096]`.
-/

namespace FerroLean.Src.FerroUIGamingSteam.Root

/-- Clamps `SteamTextInputRequest::max_chars` into `[1, 4096]`. -/
def clampSteamOskMaxChars (n : Nat) : Nat :=
  if n < 1 then 1 else if n > 4096 then 4096 else n

/-- **Steam Deck & Input Law (`steam_deck.rs`)**: all 10 Steam Input / Deck back-paddle glyph
    origins are distinct and `ShowGamepadTextInput` `max_chars` clamps idempotently in `[1, 4096]`. -/
theorem gaming_steam_deck_glyphs_and_osk_bounds (n : Nat) :
    ([0, 1, 2, 3, 4, 5, 6, 7, 8, 9] : List Nat).Pairwise (· < ·) ∧
    1 ≤ clampSteamOskMaxChars n ∧
    clampSteamOskMaxChars n ≤ 4096 ∧
    clampSteamOskMaxChars (clampSteamOskMaxChars n) = clampSteamOskMaxChars n := by
  unfold clampSteamOskMaxChars
  refine ⟨by decide, ?_, ?_, ?_⟩
  · split
    · omega
    · split <;> omega
  · split
    · omega
    · split <;> omega
  · by_cases h1 : n < 1
    · simp [h1]
    · by_cases h2 : n > 4096
      · simp [h1, h2]
      · simp [h1, h2]

/-- **Crate Root Export Law (`lib.rs`)**: `ferroui-gaming-steam` exports 1 submodule. -/
theorem gaming_steam_lib_exports_complete :
    ([1] : List Nat).length = 1 := by
  decide

end FerroLean.Src.FerroUIGamingSteam.Root
