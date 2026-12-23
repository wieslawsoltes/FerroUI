/-!
  # FerroLean.Src.FerroUITextMateGrammars.Root
-/

namespace FerroLean.Src.FerroUITextMateGrammars.Root

-- 13. src/FerroUI.TextMate.Grammars (`build.rs:L7-56`)
def editorDemoPackages : List String := ["csharp", "css", "html", "javascript", "rust"]

def includeGrammarPkg (pkg : String) (editorDemo fullCatalog : Bool) : Bool :=
  if editorDemo && !fullCatalog then pkg ∈ editorDemoPackages else true

theorem textmate_grammars_full_catalog_dominates_demo (pkg : String) (ed : Bool) :
    editorDemoPackages.length = 5 ∧
    editorDemoPackages.Pairwise (· ≠ ·) ∧
    includeGrammarPkg pkg ed true = true := by
  refine ⟨by decide, by decide, ?_⟩
  unfold includeGrammarPkg; simp

end FerroLean.Src.FerroUITextMateGrammars.Root
