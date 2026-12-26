import FerroLean.Core.LawEntry

namespace FerroLean.Registry.TextAndEditPart02
open FerroLean.Core.LawEntry

def laws : List LawEntry := [
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_line_break_internal_line_type_contract" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_line_break.rs" "L11-L36" "pretext_layout_line_break.rs (`InternalLine` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_line_text_bounded_clamp_order_safe" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_line_text.rs" "L91-L106" "pretext_layout_line_text.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_locale_bounded_clamp_order_safe" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_locale.rs" "L66-L81" "pretext_layout_locale.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_measurement_buffer_capacity_and_subslice_safe" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_measurement.rs" "L92-L112" "pretext_layout_measurement.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_preparation_lifecycle_close_fail_closed" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_preparation.rs" "L201-L221" "pretext_layout_preparation.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.RootFiles.pretext_layout_rich_inline_rich_inline_break_mode_discriminants_valid" "textAndEdit" "src/Pretext/FerroUI.Pretext/pretext_layout_rich_inline.rs" "L12-L19" "pretext_layout_rich_inline.rs (`RichInlineBreakMode`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent.",
  LawEntry.mk "FerroLean.Src.Pretext.FerroUIPretext.Root.pretext_slice_preserves_first_x_offset" "Text/Pretext" "src/Pretext/FerroUI.Pretext/pretext_layout_shaping.rs" "L435-L465" "Pretext slice_shaped_run origin (first.x - first.x_offset, 0) preserves first glyph x_offset and baseline y."
]

end FerroLean.Registry.TextAndEditPart02
