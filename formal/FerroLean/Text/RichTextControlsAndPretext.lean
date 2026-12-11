/-!
  # FerroLean.Text.RichTextControlsAndPretext

  Formal verification of FerroUI's Rich Text, Documents, Text Controls, Pretext layout engine,
  SVG text layout, and Platform IME/CoreText synchronization:
  - `src/FerroUI.Controls/documents/{rich_text_document,document_delta,text_highlight_merge}.rs`
  - `src/FerroUI.Controls/rich_text/{rich_text_editor,rich_text_field_story}.rs`
  - `src/FerroUI.Controls/{text_box,presenters/text_presenter,utils/undo_redo_helper}.rs`
  - `src/Pretext/FerroUI.Pretext/{pretext_layout_line_text,pretext_layout_shaping}.rs`
  - `src/FerroUI.Svg/text_layout.rs`
  - `src/Windows/FerroUI.WinUI/win_ui_text_input_method*.rs` & `src/FerroUI.Native/ferro_native_text_input_method.rs`
-/

namespace FerroLean.Text

/-! ## 1. `RichTextDocument` Offset Conservation & Monotone Position Mapping -/

/-- Exact total UTF-16 length of a `RichTextDocument` with paragraph lengths `ps`:
    `0` when empty; `∑ L_i + (m - 1)` with synthetic `\n` separators between adjacent paragraphs. -/
def docTotalLength : List Nat → Nat
  | [] => 0
  | l :: ls => l + ls.foldl (fun acc x => acc + x + 1) 0

private theorem foldl_sep_shift (ls : List Nat) (acc : Nat) :
    ls.foldl (fun a x => a + x + 1) acc = acc + ls.foldl (fun a x => a + x + 1) 0 := by
  induction ls generalizing acc with
  | nil => simp
  | cons x rest ih =>
    simp only [List.foldl]
    rw [ih (acc + x + 1), ih (0 + x + 1)]
    omega

/-- Appending a paragraph of length `k` to a non-empty document increases total length by exact `k + 1`. -/
theorem doc_total_length_append_para (p0 : Nat) (rest : List Nat) (k : Nat) :
    docTotalLength (p0 :: (rest ++ [k])) = docTotalLength (p0 :: rest) + k + 1 := by
  dsimp only [docTotalLength]
  rw [List.foldl_append]
  simp only [List.foldl]
  omega

/-- `DocumentTextChange::map_position` (`rich_text_document.rs`) under replacing `[s, e)` with `ins` units:
    monotone in `pos` for fixed gravity (`forward : Bool`). -/
def docMapPosition (pos s e ins : Nat) (forward : Bool) : Nat :=
  if pos < s then pos
  else if pos > e then pos - (e - s) + ins
  else if forward then s + ins
  else s

theorem doc_map_position_monotone (p1 p2 s e ins : Nat) (forward : Bool)
    (hle : p1 ≤ p2) (hse : s ≤ e) :
    docMapPosition p1 s e ins forward ≤ docMapPosition p2 s e ins forward := by
  unfold docMapPosition
  repeat (first | split | omega)

/-! ## 2. `TextBox` Password Word-Selection Isolation & Surrogate-Safe `max_length` -/

/-- `TextBox::select_word` specification (`text_box.rs:2575-2597`):
    when `isPassword = true`, ALWAYS returns `(0, textLen)` immediately without inspecting
    or exposing unmasked word boundaries! -/
def selectWordRange (isPassword : Bool) (textLen wordStart wordEnd : Nat) : Nat × Nat :=
  if isPassword then (0, textLen) else (wordStart, wordEnd)

theorem password_select_word_isolates_secret (textLen ws1 we1 ws2 we2 : Nat) :
    selectWordRange true textLen ws1 we1 = (0, textLen) ∧
    selectWordRange true textLen ws1 we1 = selectWordRange true textLen ws2 we2 :=
  ⟨rfl, rfl⟩

/-- Surrogate-safe `max_length` UTF-16 truncation (`text_box.rs:2351-2355`):
    if truncating at `len` leaves a lone high surrogate at index `len - 1`, step back to `len - 1`. -/
def truncateUtf16Safe (len : Nat) (endsWithHighSurrogate : Bool) : Nat :=
  if len > 0 && endsWithHighSurrogate then len - 1 else len

theorem max_length_truncate_bounded (len : Nat) (isHigh : Bool) :
    truncateUtf16Safe len isHigh ≤ len := by
  unfold truncateUtf16Safe
  split <;> omega

/-! ## 3. `TextPresenter` Line-End Newline Guard (`text_presenter.rs:1419`) -/

/-- Exact end-of-line content predicate (`caret == firstIdx + lineLen - newLineLen`, written
    without subtraction underflow as `caret + newLineLen == firstIdx + lineLen`). -/
def isAtLineContentEnd (caret firstIdx lineLen newLineLen : Nat) : Bool :=
  caret + newLineLen == firstIdx + lineLen

theorem line_content_end_reachable (firstIdx lineLen newLineLen : Nat) (h : newLineLen ≤ lineLen) :
    isAtLineContentEnd (firstIdx + (lineLen - newLineLen)) firstIdx lineLen newLineLen = true := by
  unfold isAtLineContentEnd
  simp only [beq_iff_eq]
  omega

/-! ## 4. `UndoRedoHelper` & `RichTextEditor` Bounded History Eviction -/

/-- `while states.len() > limit { states.pop_front(); }` modeled as `xs.drop (xs.length - limit)`. -/
def evictToLimit {α : Type} (xs : List α) (limit : Nat) : List α :=
  xs.drop (xs.length - limit)

theorem evict_to_limit_bounded {α : Type} (xs : List α) (limit : Nat) :
    (evictToLimit xs limit).length ≤ limit := by
  unfold evictToLimit
  rw [List.length_drop]
  omega

/-! ## 5. `Pretext` Shaped-Run Slice Origin & `Svg/text_layout` Anchor Shift -/

/-- Correct `slice_shaped_run` origin (`pretext_layout_shaping.rs:441`):
    subtracting `originX = firstGlyphX - firstGlyphXOffset` (and `originY = 0`) preserves
    exact `firstGlyphXOffset` and prevents vertical shifting of the entire sliced line! -/
def pretextSliceOriginX (firstGlyphX firstGlyphXOffset : Int) : Int :=
  firstGlyphX - firstGlyphXOffset

theorem pretext_slice_preserves_first_x_offset (firstX firstXOff : Int) :
    firstX - pretextSliceOriginX firstX firstXOff = firstXOff := by
  unfold pretextSliceOriginX
  omega

/-- `Svg/text_layout.rs:127` chunk width excludes `runs[start].dx`, so `text-anchor="end"`
    shifts by `-chunkWidth` and preserves `runs[start].dx` on the anchor position. -/
def svgAnchoredStart (x firstDx chunkWidth : Int) : Int :=
  x + firstDx - chunkWidth

theorem svg_end_anchor_preserves_first_dx (x firstDx chunkWidth : Int) :
    svgAnchoredStart x firstDx chunkWidth - svgAnchoredStart x 0 chunkWidth = firstDx := by
  unfold svgAnchoredStart
  omega

/-! ## 6. Windows CoreText `CoreTextRange` Normalization (`win_ui_text_input_method*.rs`) -/

/-- Normalizing a directed FerroUI `TextSelection` (where `start > end` is valid for backwards
    selections) into a WinRT `CoreTextRange` (`StartCaretPosition ≤ EndCaretPosition ≤ len`). -/
def normalizeCoreTextRange (startPos endPos textLen : Nat) : Nat × Nat :=
  let s := min startPos textLen
  let e := min endPos textLen
  (min s e, max s e)

theorem core_text_range_always_ordered (startPos endPos textLen : Nat) :
    let (lo, hi) := normalizeCoreTextRange startPos endPos textLen
    lo ≤ hi ∧ hi ≤ textLen := by
  dsimp only [normalizeCoreTextRange]
  omega

end FerroLean.Text
