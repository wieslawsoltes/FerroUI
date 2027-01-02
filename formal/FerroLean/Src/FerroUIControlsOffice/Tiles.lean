/-!
  # FerroUI.Controls.Office: the tiles of a gallery

  The model of `TileGallery` in `tiles.rs` and of `TableSizePicker` in `table_size.rs`.
-/

namespace FerroLean.Src.FerroUIControlsOffice.Tiles

/-- `place`: the column and the row of a tile. -/
def placeOf (columns index : Nat) : Nat × Nat := (index % columns, index / columns)

/-- `tiles.rs`: every tile has a place of its own, in a column there is. -/
theorem gallery_tiles_have_their_own_place (columns a b : Nat) (h : 0 < columns) :
    (placeOf columns a).1 < columns ∧ (placeOf columns a = placeOf columns b → a = b) := by
  refine ⟨Nat.mod_lt _ h, ?_⟩
  intro h_same
  have h_col : a % columns = b % columns := congrArg Prod.fst h_same
  have h_row : a / columns = b / columns := congrArg Prod.snd h_same
  rw [← Nat.div_add_mod a columns, ← Nat.div_add_mod b columns, h_col, h_row]

/-- `tiles.rs`: the height that a group gets has a row for each of its tiles. -/
theorem gallery_rows_hold_all_tiles (columns count index : Nat) (h : 0 < columns) (h_in : index < count) :
    (placeOf columns index).2 < (count + columns - 1) / columns := by
  have h_row : index / columns * columns ≤ index := Nat.div_mul_le_self _ _
  show index / columns < (count + columns - 1) / columns
  rw [Nat.lt_iff_add_one_le, Nat.le_div_iff_mul_le h, Nat.add_mul, Nat.one_mul]
  omega

/-- `key_down`: where the keys go from a tile, when there is one. -/
def left (at' : Nat) : Nat := at' - 1
def right (count at' : Nat) : Nat := min (at' + 1) (count - 1)

/-- `tiles.rs`: keys do not leave the gallery, and go to its ends and back. -/
theorem gallery_keys_stay_inside (count at' : Nat) (h : at' < count) :
    left at' < count ∧ right count at' < count ∧ at' ≤ right count at' ∧
    (at' + 1 < count → left (right count at') = at') := by
  simp only [left, right]
  omega

/-- `size_at`: the number of columns under a place, in cells of a size. -/
def sizeAt (cell most place : Nat) : Nat := if place < cell * most then place / cell + 1 else 0

/-- `table_size.rs`: a size that is pointed at is one that a table can have, and none outside. -/
theorem table_size_is_inside (cell most place : Nat) :
    sizeAt cell most place ≤ most ∧ (place < cell * most → 0 < sizeAt cell most place) := by
  simp only [sizeAt]
  refine ⟨?_, ?_⟩
  · split
    · rename_i h_in
      exact Nat.div_lt_of_lt_mul h_in
    · omega
  · intro h_in
    simp [h_in]

end FerroLean.Src.FerroUIControlsOffice.Tiles
