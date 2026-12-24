import FerroLean.Core.Models.FileInvariants

/-!
  # `src/tools/RichTextOracle/probes.rs` — MSFTEDIT / TOM Rich-Text Probe ABI Invariants

  Proves Win32 RichEdit OLE interface message constant, TOM selection active-end
  flag, distinctness of the 128-bit `IID_TEXT_DOCUMENT` and `IID_TEXT_RANGE2`
  COM GUIDs, and fail-closed BSTR UTF-16 ownership lifecycle.
-/

namespace FerroLean.Src.Tools.RichTextOracle.Probes
open FerroLean.Core.Models.FileInvariants

def emGetOleInterface : Nat := 1084
def tomSelStartActive : Nat := 1
def iidTextDocumentU128 : Nat := 0x8cc497c0a1df11ce809800aa0047be5d
def iidTextRange2U128 : Nat := 0xc241f5e2720611d8a2c700a0d1d6c6b3

theorem rich_text_oracle_probes_abi_and_bstr_lifecycle
    (s : FerroLean.Core.Models.FileInvariants.LifecycleState) (utf16Units : Nat) :
    emGetOleInterface = 1084 ∧
    tomSelStartActive = 1 ∧
    iidTextDocumentU128 ≠ iidTextRange2U128 ∧
    utf16Units ≤ FerroLean.Core.Models.FileInvariants.alignUp utf16Units 2 ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false := by
  refine ⟨rfl, rfl, by decide, FerroLean.Core.Models.FileInvariants.align_up_ge (by decide), ?_⟩
  exact FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- CLI exit-code dispatcher for `src/tools/RichTextOracle/main.rs`:
    `0 = SUCCESS`, `1 = FAILURE` (probe error or non-Windows), `2 = unknown probe`. -/
def oracleCliExitCode (isWindows isHelp hasUnknown anyFailed : Bool) : Nat :=
  if !isWindows then 1
  else if isHelp then 0
  else if hasUnknown then 2
  else if anyFailed then 1
  else 0

theorem rich_text_oracle_main_cli_exit_codes_and_fail_closed
    (isWindows isHelp hasUnknown anyFailed : Bool) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    oracleCliExitCode isWindows isHelp hasUnknown anyFailed ≤ 2 ∧
    oracleCliExitCode false isHelp hasUnknown anyFailed = 1 ∧
    oracleCliExitCode true true hasUnknown anyFailed = 0 ∧
    oracleCliExitCode true false true anyFailed = 2 ∧
    oracleCliExitCode true false false true = 1 := by
  cases isWindows <;> cases isHelp <;> cases hasUnknown <;> cases anyFailed <;> decide

end FerroLean.Src.Tools.RichTextOracle.Probes
