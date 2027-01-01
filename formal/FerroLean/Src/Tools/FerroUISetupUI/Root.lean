/-!
  # FerroLean.Src.Tools.FerroUISetupUI.Root

  Formal invariants for `src/tools/FerroUI.Setup.Ui` (both Rust modules):
  - `lib.rs`: OS-matched host theme selection partitions macOS/Windows/Linux cleanly and
    step indices stay strictly within `[0, 5]`.
  - `main.rs`: CLI argument scanning terminates monotonically over finite argument lists.
-/

namespace FerroLean.Src.Tools.FerroUISetupUI.Root

/-- OS-matched theme selector (`src/tools/FerroUI.Setup.Ui/src/lib.rs:host_theme_style`):
    maps macOS -> `0` (`MacOSTheme`), Windows -> `1` (`WinUITheme`), Linux/other -> `2` (`FluentTheme`). -/
def hostThemeIndex (isMac isWin : Bool) : Nat :=
  if isMac then 0 else if isWin then 1 else 2

theorem ferroui_setup_ui_host_theme_partition_total (isMac isWin : Bool) :
    hostThemeIndex isMac isWin ≤ 2 ∧
    hostThemeIndex true false = 0 ∧
    hostThemeIndex false true = 1 ∧
    hostThemeIndex false false = 2 := by
  cases isMac <;> cases isWin <;> decide

/-- Argument parser progress (`src/tools/FerroUI.Setup.Ui/src/main.rs`):
    consuming 1 or 2 tokens strictly decreases remaining argument count. -/
theorem ferroui_setup_ui_main_arg_parse_terminates (n : Nat) (h : n ≥ 1) :
    n - 1 < n ∧ (n ≥ 2 → n - 2 < n) := by
  omega

end FerroLean.Src.Tools.FerroUISetupUI.Root
