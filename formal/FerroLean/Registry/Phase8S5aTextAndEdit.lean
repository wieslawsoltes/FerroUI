import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S5aTextAndEdit : List LawEntry := [
  { theoremName := "FerroLean.EditCore.Editing.selection_segment_ordered_length_and_contains_ends"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/editing/selection.rs"
    sourceLines := "L31-L78"
    summary     := "SelectionSegment start=min(anchor,caret), end=max(anchor,caret) satisfies start+len=end and contains both endpoints." },
  { theoremName := "FerroLean.EditCore.Highlighting.highlighted_line_boundary_split_conserves_span"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/highlighting/highlighted_line.rs"
    sourceLines := "L44-L133"
    summary     := "Splitting a highlighted line span [s, e] at interior boundary b preserves total length (b - s) + (e - b) = e - s." },
  { theoremName := "FerroLean.EditCore.Snippets.capture_format_render_presence_dispatch"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/snippets/textmate_transform.rs"
    sourceLines := "L132-L149"
    summary     := "CaptureFormat::render selects present vs fallback branches deterministically according to !value.is_empty()." },
  { theoremName := "FerroLean.EditCore.Folding.folding_manager_create_enforces_nonempty_in_bounds"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/folding/folding_manager.rs"
    sourceLines := "L107-L115"
    summary     := "FoldingManager::create_folding rejects start >= end or end > text_length, guaranteeing positive length and bounds." },
  { theoremName := "FerroLean.EditCore.Root.text_view_position_eol_true_precedes_false"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/text_view_position.rs"
    sourceLines := "L48-L61"
    summary     := "TextViewPosition ordering orders (line, col, visCol) ascending and is_at_end_of_line descending so true < false at soft wrap." },
  { theoremName := "FerroLean.EditCore.Completion.completion_list_move_selection_always_in_bounds"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/completion/completion_list.rs"
    sourceLines := "L115-L130"
    summary     := "CompletionList selection move stays strictly in [0, n) for non-empty visible items under both clamp and wrap modes." },
  { theoremName := "FerroLean.EditCore.Search.regex_search_utf16_overflow_free_range_equiv"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/search/regex_search_strategy.rs"
    sourceLines := "L157-L160"
    summary     := "Regex search UTF-16 guard !(offset > units || length > units - offset) is equivalent to offset + length <= units." },
  { theoremName := "FerroLean.EditCore.RegexSyntax.unicode_surrogate_blocks_exact_partition_bmp"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/regex_syntax/unicode_blocks.rs"
    sourceLines := "L3-L113"
    summary     := "The 3 Unicode surrogate blocks [0xD800..0xDB7F], [0xDB80..0xDBFF], [0xDC00..0xDFFF] are 16-aligned and partition [0xD800,0xDFFF] contiguously." },
  { theoremName := "FerroLean.EditCore.UnicodeCase.unicode_case_strided_ascii_and_latin_ext_involution"
    subsystem   := "Edit Core"
    sourceFile  := "src/FerroUI.Edit.Core/unicode_case/data.rs"
    sourceLines := "L5-L230"
    summary     := "Unicode case strided delta tables satisfy (end-start)%stride=0 and ASCII/Latin-Ext upper<->lower pairs are exact involutions." },
  { theoremName := "FerroLean.Edit.Automation.editor_range_set_endpoint_preserves_ordered_span"
    subsystem   := "Edit UI"
    sourceFile  := "src/FerroUI.Edit/automation/text/range.rs"
    sourceLines := "L132-L149"
    summary     := "EditorRange::set_endpoint preserves start <= end for arbitrary Start and End endpoint moves by collapsing crossed bounds." },
  { theoremName := "FerroLean.FontsWebCore.Woff2.woff2_u255_and_base128_overflow_free"
    subsystem   := "Web Fonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/woff2/mod.rs"
    sourceLines := "L103-L130"
    summary     := "WOFF2 255UInt16 decodes all 1-byte and 2-byte prefixes strictly within u16 (< 65536) and base128 guard prevents u32 overflow." },
  { theoremName := "FerroLean.FontsWebCore.Woff.woff_align4_idempotent_and_bounds"
    subsystem   := "Web Fonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/woff/mod.rs"
    sourceLines := "L21-L46"
    summary     := "WOFF 4-byte alignment (v+3)&!3 satisfies 4 | align4(v), v <= align4(v) < v+4, and idempotence." },
  { theoremName := "FerroLean.FontsWeb.WebFontCollection.ift_patch_url_rejects_traversal_and_cross_origin"
    subsystem   := "Web Fonts"
    sourceFile  := "src/FerroUI.Fonts.Web/web_font_collection/incremental.rs"
    sourceLines := "L74-L97"
    summary     := "IFT patch_url rejects leading slash, parent '..' traversal, and mismatched origins." },
  { theoremName := "FerroLean.TextMate.Browser.oniguruma_capture_u32_buffer_slots_disjoint_in_bounds"
    subsystem   := "TextMate"
    sourceFile  := "src/FerroUI.TextMate/browser/adapter.js"
    sourceLines := "L28-L44"
    summary     := "TextMate browser adapter Uint32Array(1 + 2k) puts match index at 0 and capture i<k at (1+2i, 2+2i), disjoint and < 1+2k." }
]

end FerroLean.Registry
