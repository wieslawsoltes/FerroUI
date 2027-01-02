import FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01

/-!
  # FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02

  Machine-checked `Grid` cell arrange and `WrapPanel` multi-line non-overlapping
  layout proofs (`src/FerroUI.Verified/layout.rs`).
-/

namespace FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02
open FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01

/-- Prefix sum of track sizes up to index `k` (`Grid` row/column pixel offsets). -/
def trackOffset (tracks : List Nat) (k : Nat) : Nat :=
  (tracks.take k).foldl (· + ·) 0

private theorem foldl_add_nonneg_shift (init : Nat) (xs : List Nat) :
    xs.foldl (· + ·) init = init + xs.foldl (· + ·) 0 := by
  induction xs generalizing init with
  | nil => simp
  | cons x xs ih =>
    simp only [List.foldl]
    rw [ih (init + x), ih (0 + x)]
    omega

theorem track_offset_monotone (tracks : List Nat) (i j : Nat) (hij : i ≤ j) :
    trackOffset tracks i ≤ trackOffset tracks j := by
  unfold trackOffset
  induction tracks generalizing i j with
  | nil => simp
  | cons t ts ih =>
    cases i with
    | zero => simp
    | succ i' =>
      cases j with
      | zero => omega
      | succ j' =>
        simp only [List.take_succ_cons, List.foldl]
        rw [foldl_add_nonneg_shift (0 + t), foldl_add_nonneg_shift (0 + t)]
        have hrec := ih i' j' (by omega)
        omega

/-- Pixel rectangle of a Grid cell `(row, col, rowSpan, colSpan)` given track sizes. -/
def gridCellRect (rows cols : List Nat) (row col rowSpan colSpan : Nat) : LayoutRect :=
  ⟨trackOffset cols col, trackOffset rows row,
   trackOffset cols (col + colSpan) - trackOffset cols col,
   trackOffset rows (row + rowSpan) - trackOffset rows row⟩

/-- Disjoint Grid cell index boxes ALWAYS map to non-overlapping 2D pixel rectangles. -/
theorem grid_disjoint_cells_non_overlapping (rows cols : List Nat)
    (r1 c1 rs1 cs1 r2 c2 rs2 cs2 : Nat)
    (hdis : c1 + cs1 ≤ c2 ∨ c2 + cs2 ≤ c1 ∨ r1 + rs1 ≤ r2 ∨ r2 + rs2 ≤ r1) :
    rectDisjoint (gridCellRect rows cols r1 c1 rs1 cs1) (gridCellRect rows cols r2 c2 rs2 cs2) := by
  unfold gridCellRect rectDisjoint
  dsimp only
  have hx1 : trackOffset cols c1 ≤ trackOffset cols (c1 + cs1) := track_offset_monotone cols _ _ (by omega)
  have hx2 : trackOffset cols c2 ≤ trackOffset cols (c2 + cs2) := track_offset_monotone cols _ _ (by omega)
  have hy1 : trackOffset rows r1 ≤ trackOffset rows (r1 + rs1) := track_offset_monotone rows _ _ (by omega)
  have hy2 : trackOffset rows r2 ≤ trackOffset rows (r2 + rs2) := track_offset_monotone rows _ _ (by omega)
  rcases hdis with h | h | h | h
  · have hm := track_offset_monotone cols (c1 + cs1) c2 h; omega
  · have hm := track_offset_monotone cols (c2 + cs2) c1 h; omega
  · have hm := track_offset_monotone rows (r1 + rs1) r2 h; omega
  · have hm := track_offset_monotone rows (r2 + rs2) r1 h; omega

/-- Multi-line `WrapPanel` horizontal strip layout placing items on consecutive lines. -/
def wrapArrangeLine (lineY itemSpacing curX : Nat) : List (Nat × Nat) → List LayoutRect
  | [] => []
  | (w, h) :: rest =>
    ⟨curX, lineY, w, h⟩ :: wrapArrangeLine lineY itemSpacing (curX + w + itemSpacing) rest

def wrapLineHeight (items : List (Nat × Nat)) : Nat :=
  items.foldl (fun acc p => max acc p.2) 0

def wrapArrangeLinesAux (itemSpacing lineSpacing curY : Nat) : List (List (Nat × Nat)) → List LayoutRect
  | [] => []
  | line :: rest =>
    let lh := wrapLineHeight line
    wrapArrangeLine curY itemSpacing 0 line ++ wrapArrangeLinesAux itemSpacing lineSpacing (curY + lh + lineSpacing) rest

def wrapArrangeLines (itemSpacing lineSpacing : Nat) (lines : List (List (Nat × Nat))) : List LayoutRect :=
  wrapArrangeLinesAux itemSpacing lineSpacing 0 lines

private theorem wrap_line_y_bounds (lineY itemSpacing curX : Nat) (items : List (Nat × Nat)) :
    ∀ r ∈ wrapArrangeLine lineY itemSpacing curX items,
      r.y = lineY ∧ r.height ≤ wrapLineHeight items ∧ curX ≤ r.x := by
  have hmax_init : ∀ (init : Nat) (xs : List (Nat × Nat)),
      init ≤ xs.foldl (fun acc p => max acc p.2) init := by
    intro init xs
    induction xs generalizing init with
    | nil => exact Nat.le_refl _
    | cons p ps ihp =>
      simp only [List.foldl]
      exact Nat.le_trans (Nat.le_max_left _ _) (ihp _)
  have hmax_mem : ∀ (init : Nat) (xs : List (Nat × Nat)) (p : Nat × Nat),
      p ∈ xs → p.2 ≤ xs.foldl (fun acc q => max acc q.2) init := by
    intro init xs p hp
    induction xs generalizing init with
    | nil => cases hp
    | cons q qs ihq =>
      simp only [List.foldl]
      rcases List.mem_cons.mp hp with rfl | hm
      · exact Nat.le_trans (Nat.le_max_right _ _) (hmax_init _ qs)
      · exact ihq _ hm
  suffices hgen : ∀ (ys : List (Nat × Nat)) (cx : Nat) (r : LayoutRect),
      r ∈ wrapArrangeLine lineY itemSpacing cx ys →
        r.y = lineY ∧ (∃ w, (w, r.height) ∈ ys) ∧ cx ≤ r.x by
    intro r hr
    obtain ⟨hy, ⟨w, hw⟩, hx⟩ := hgen items curX r hr
    exact ⟨hy, hmax_mem 0 items (w, r.height) hw, hx⟩
  intro ys
  induction ys with
  | nil => intro cx r hr; cases hr
  | cons p ps ih =>
    intro cx r hr
    rcases p with ⟨w, h⟩
    simp only [wrapArrangeLine, List.mem_cons] at hr
    rcases hr with rfl | hm
    · exact ⟨rfl, ⟨w, List.mem_cons_self ..⟩, Nat.le_refl _⟩
    · obtain ⟨hy, ⟨w', hw'⟩, hx⟩ := ih (cx + w + itemSpacing) r hm
      exact ⟨hy, ⟨w', List.mem_cons_of_mem _ hw'⟩, by omega⟩

private theorem wrap_line_disjoint (lineY itemSpacing curX : Nat) (items : List (Nat × Nat)) :
    pairwiseDisjoint (wrapArrangeLine lineY itemSpacing curX items) := by
  induction items generalizing curX with
  | nil => trivial
  | cons p ps ih =>
    rcases p with ⟨w, h⟩
    simp only [wrapArrangeLine, pairwiseDisjoint]
    refine ⟨?_, ih (curX + w + itemSpacing)⟩
    intro q hq
    have hb := wrap_line_y_bounds lineY itemSpacing (curX + w + itemSpacing) ps q hq
    unfold rectDisjoint
    dsimp only
    omega

private theorem wrap_lines_y_ge (itemSpacing lineSpacing curY : Nat) (lines : List (List (Nat × Nat))) :
    ∀ r ∈ wrapArrangeLinesAux itemSpacing lineSpacing curY lines, curY ≤ r.y := by
  induction lines generalizing curY with
  | nil => intro r hr; cases hr
  | cons line rest ih =>
    intro r hr
    simp only [wrapArrangeLinesAux, List.mem_append] at hr
    rcases hr with h1 | h2
    · have hb := wrap_line_y_bounds curY itemSpacing 0 line r h1
      omega
    · have hrec := ih (curY + wrapLineHeight line + lineSpacing) r h2
      omega

private theorem pairwise_disjoint_append (xs ys : List LayoutRect)
    (hx : pairwiseDisjoint xs) (hy : pairwiseDisjoint ys)
    (hcross : ∀ a ∈ xs, ∀ b ∈ ys, rectDisjoint a b) :
    pairwiseDisjoint (xs ++ ys) := by
  induction xs with
  | nil => exact hy
  | cons a as ih =>
    simp only [List.cons_append, pairwiseDisjoint] at hx ⊢
    refine ⟨?_, ih hx.2 (fun x hx' b hb => hcross x (List.mem_cons_of_mem a hx') b hb)⟩
    intro q hq
    rcases List.mem_append.mp hq with ha | hb
    · exact hx.1 q ha
    · exact hcross a (List.mem_cons_self ..) q hb

/-- Multi-line `WrapPanel` layout is pairwise non-overlapping within every line and across all lines. -/
theorem wrap_arrange_lines_non_overlapping (itemSpacing lineSpacing : Nat)
    (lines : List (List (Nat × Nat))) :
    pairwiseDisjoint (wrapArrangeLines itemSpacing lineSpacing lines) ∧
    checkNonOverlapping (wrapArrangeLines itemSpacing lineSpacing lines) = true := by
  have haux : ∀ curY ls, pairwiseDisjoint (wrapArrangeLinesAux itemSpacing lineSpacing curY ls) := by
    intro curY ls
    induction ls generalizing curY with
    | nil => trivial
    | cons line rest ih =>
      simp only [wrapArrangeLinesAux]
      apply pairwise_disjoint_append
      · exact wrap_line_disjoint curY itemSpacing 0 line
      · exact ih (curY + wrapLineHeight line + lineSpacing)
      · intro a ha b hb
        have hba := wrap_line_y_bounds curY itemSpacing 0 line a ha
        have hbb := wrap_lines_y_ge itemSpacing lineSpacing (curY + wrapLineHeight line + lineSpacing) rest b hb
        unfold rectDisjoint
        omega
  have h := haux 0 lines
  exact ⟨h, (check_non_overlapping_sound_complete _).mpr h⟩

end FerroLean.Src.FerroUIVerified.LayoutInvariantsPart02
