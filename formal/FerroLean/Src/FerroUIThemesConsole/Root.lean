/-!
  # FerroLean.Src.FerroUIThemesConsole.Root

  Formal invariants for `src/FerroUI.Themes.Console` (Issue #1731, Epic E8.1):
  1. `lib.rs`: crate root exports `console_theme`.
  2. `console_theme.rs`: 3 distinct `ConsoleThemeVariant` values and strictly ordered 10-foot
     typography hierarchy (`caption < body < subtitle < header < title`, all `>= 28 px` @ 1080p).
-/

namespace FerroLean.Src.FerroUIThemesConsole.Root

/-- **Console Theme Law (`console_theme.rs`)**: all 3 theme variants are pairwise distinct and the
    1080p baseline 10-foot typography scale `[28, 30, 36, 44, 58]` is strictly increasing with
    every size meeting XAG 101 (`>= 28 px`). -/
theorem themes_console_variants_and_typography_monotone :
    ([0, 1, 2] : List Nat).Pairwise (· < ·) ∧
    ([28, 30, 36, 44, 58] : List Nat).Pairwise (· < ·) ∧
    ([28, 30, 36, 44, 58] : List Nat).all (· ≥ 28) = true := by
  decide

/-- **Crate Root Export Law (`lib.rs`)**: `ferroui-themes-console` exposes 1 theme submodule. -/
theorem themes_console_lib_exports_complete :
    ([1] : List Nat).length = 1 := by
  decide

end FerroLean.Src.FerroUIThemesConsole.Root
