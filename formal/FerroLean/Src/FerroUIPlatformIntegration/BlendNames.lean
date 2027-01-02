/-!
  # FerroUI.Platform.Integration: the names of blend modes in style sheets

  The model of `css_name` in `browser_svg_page.rs`, which writes `ColorDodge` as `color-dodge`. The
  names are lists of characters here.
-/

namespace FerroLean.Src.FerroUIPlatformIntegration.BlendNames

/-- One turn of the loop: a hyphen in front of a capital that is not the first letter. -/
def step (out : List Char) (letter : Char) : List Char :=
  (if letter.isUpper && !out.isEmpty then out ++ ['-'] else out) ++ [letter.toLower]

def cssName (name : List Char) : List Char := name.foldl step []

theorem lower_is_no_capital (letter : Char) : letter.toLower.isUpper = false := by
  unfold Char.toLower Char.isUpper
  split
  · rename_i h
    have h_low := UInt32.le_iff_toNat_le.mp h.1
    have h_high := UInt32.le_iff_toNat_le.mp h.2
    simp only [ge_iff_le, decide_eq_false_iff_not, UInt32.le_iff_toNat_le, UInt32.toNat_add]
    simp at h_low h_high ⊢
    omega
  · rename_i h
    simpa using h

theorem foldl_has_no_capital (name out : List Char) (h : ∀ c ∈ out, c.isUpper = false) :
    ∀ c ∈ name.foldl step out, c.isUpper = false := by
  induction name generalizing out with
  | nil => simpa using h
  | cons letter rest ih =>
    rw [List.foldl_cons]
    apply ih
    intro c h_c
    unfold step at h_c
    split at h_c
    · simp only [List.append_assoc, List.mem_append, List.mem_singleton] at h_c
      rcases h_c with h_c | h_c | h_c
      · exact h c h_c
      · subst h_c; decide
      · subst h_c; exact lower_is_no_capital letter
    · simp only [List.mem_append, List.mem_singleton] at h_c
      rcases h_c with h_c | h_c
      · exact h c h_c
      · subst h_c; exact lower_is_no_capital letter

/-- `browser_svg_page.rs`: a name in a style sheet has no capitals. -/
theorem platform_blend_names_have_no_capitals (name : List Char) :
    ∀ c ∈ cssName name, c.isUpper = false :=
  foldl_has_no_capital name [] (by simp)

theorem foldl_keeps_the_first (name out : List Char) (first : Char) (h : out.head? = some first) :
    (name.foldl step out).head? = some first := by
  induction name generalizing out with
  | nil => simpa using h
  | cons letter rest ih =>
    rw [List.foldl_cons]
    apply ih
    obtain ⟨tail, rfl⟩ : ∃ tail, out = first :: tail := by
      cases out with
      | nil => simp at h
      | cons a tail => simp at h; exact ⟨tail, by rw [h]⟩
    unfold step
    split <;> simp

/-- `browser_svg_page.rs`: a name begins with its first letter, and with no hyphen before it. -/
theorem platform_blend_names_begin_with_their_letter (letter : Char) (rest : List Char) :
    (cssName (letter :: rest)).head? = some letter.toLower := by
  unfold cssName
  rw [List.foldl_cons]
  apply foldl_keeps_the_first
  simp [step]

end FerroLean.Src.FerroUIPlatformIntegration.BlendNames
