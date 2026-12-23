/-!
  # FerroLean.Src.FerroUIDesignerLanguage.RustAnalyzer
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.RustAnalyzer

def formatValid (hasChanges hasDocChanges : Bool) : Bool :=
  !hasChanges || !hasDocChanges

def verValid (docVer : Option Nat) (hasTracked : Bool) : Bool :=
  match docVer with | none => true | some v => decide (v = 1) && hasTracked

theorem ra_workspace_edit_rejects_competing_formats_and_version (startCol utf16Len : Nat) :
    formatValid true true = false ∧
    formatValid true false = true ∧
    formatValid false true = true ∧
    verValid none false = true ∧
    verValid (some 2) true = false ∧
    startCol ≤ startCol + utf16Len := by
  refine ⟨by decide, by decide, by decide, by decide, by decide, by omega⟩

end FerroLean.Src.FerroUIDesignerLanguage.RustAnalyzer
