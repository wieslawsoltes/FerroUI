/-!
  # FerroUI.Spreadsheet.Core: the letters of columns

  The model of `column_name` and `parse_column_name` in `address.rs`. A letter is a number from 0 to
  25, and the last letter is the first one of a list.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.Address

/-- The letters of `column_name` for `rest`, which is one more than the column. -/
def letters : Nat → List Nat
  | 0 => []
  | rest + 1 => rest % 26 :: letters (rest / 26)
termination_by rest => rest
decreasing_by omega

/-- The number of `parse_column_name` before one is taken away. -/
def number : List Nat → Nat
  | [] => 0
  | letter :: rest => number rest * 26 + letter + 1

/-- `address.rs`: the letters of a column name that column. -/
theorem sheet_column_name_round_trip (rest : Nat) : number (letters rest) = rest := by
  fun_induction letters rest with
  | case1 => rfl
  | case2 rest ih =>
    simp only [number, ih]
    omega

/-- `address.rs`: every letter is one of `A` to `Z`. -/
theorem sheet_column_letters_are_letters (rest : Nat) : ∀ letter ∈ letters rest, letter < 26 := by
  fun_induction letters rest with
  | case1 => simp
  | case2 rest ih =>
    intro letter h
    rcases List.mem_cons.mp h with rfl | h
    · omega
    · exact ih letter h

/-- `address.rs`: other letters are another column. -/
theorem sheet_column_names_differ (a b : List Nat) (h_a : ∀ letter ∈ a, letter < 26)
    (h_b : ∀ letter ∈ b, letter < 26) (h : number a = number b) : a = b := by
  induction a generalizing b with
  | nil =>
    cases b with
    | nil => rfl
    | cons letter b => simp only [number] at h; omega
  | cons x a ih =>
    cases b with
    | nil => simp only [number] at h; omega
    | cons y b =>
      simp only [number] at h
      have h_x := h_a x (by simp)
      have h_y := h_b y (by simp)
      have h_rest := ih b (fun l m => h_a l (by simp [m])) (fun l m => h_b l (by simp [m])) (by omega)
      have h_first : x = y := by omega
      rw [h_first, h_rest]

/-- `MAX_COLUMNS`: the last column is `XFD`, so three letters are enough for all of them. -/
theorem sheet_last_column_is_xfd : letters 16384 = [3, 5, 23] := by
  simp [letters]

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.Address
