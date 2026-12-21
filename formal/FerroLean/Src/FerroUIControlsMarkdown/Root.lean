/-!
  # FerroLean.Src.FerroUIControlsMarkdown.Root
-/

namespace FerroLean.Src.FerroUIControlsMarkdown.Root

/-- `Markdown` safe URL scheme allowlist: strictly rejects `javascript:`, `data:`, `file:`. -/
def markdownSafeScheme (scheme : String) : Bool :=
  scheme == "http" || scheme == "https" || scheme == "mailto"

theorem controls_markdown_blocks_unsafe_schemes :
    markdownSafeScheme "javascript" = false ∧
    markdownSafeScheme "data" = false ∧
    markdownSafeScheme "https" = true := by
  decide

end FerroLean.Src.FerroUIControlsMarkdown.Root
