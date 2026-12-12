import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUI.Controls.Documents
-/

namespace FerroLean.Text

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

def TextRange.normalize (a b : Nat) : TextRange := ⟨min a b, max a b⟩

def TextRange.intersect (a b : TextRange) : Option TextRange :=
  let lo := max a.lo b.lo
  let hi := min a.hi b.hi
  if lo ≤ hi then some ⟨lo, hi⟩ else none

theorem text_range_normalize_ordered (a b : Nat) :
    (TextRange.normalize a b).lo ≤ (TextRange.normalize a b).hi := by
  unfold TextRange.normalize; dsimp only; omega

theorem text_range_intersect_comm (a b : TextRange) :
    TextRange.intersect a b = TextRange.intersect b a := by
  unfold TextRange.intersect
  have h1 : max a.lo b.lo = max b.lo a.lo := Nat.max_comm a.lo b.lo
  have h2 : min a.hi b.hi = min b.hi a.hi := Nat.min_comm a.hi b.hi
  rw [h1, h2]

def TextRange.splitAt (r : TextRange) (p : Nat) : TextRange × TextRange :=
  let mid := max r.lo (min p r.hi)
  (⟨r.lo, mid⟩, ⟨mid, r.hi⟩)

theorem text_range_split_conserves_len (r : TextRange) (p : Nat) (h : r.lo ≤ r.hi) :
    let (a, b) := r.splitAt p
    a.hi = b.lo ∧ a.len + b.len = r.len := by
  unfold TextRange.splitAt TextRange.len; dsimp only; omega

end FerroLean.Text
