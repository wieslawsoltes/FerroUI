/-!
  # FerroLean.Src.FerroUIRenderingContracts.BackspaceStart

  What backspace deletes (`src/FerroUI.Base/media/text_formatting/unicode/text_segmentation.rs`): the codepoint before the caret, and with it the
  ones that make no sense without it. The text is the list of the kinds of its codepoints from the caret back to the start.

  * Each press deletes something, and no more than there is: a caret that is not at the start always moves, and gets there.
  * A flag is deleted as one, a line break of two codepoints too, and a joiner that belongs to no emoji stays.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.BackspaceStart

inductive Kind where
  | lineFeed | carriageReturn | selector | indicator | tag | joiner | picture | extending | control | other
  deriving DecidableEq

/-- Whether a codepoint extends the cluster before it. -/
def extends_cluster : Kind → Bool
  | .selector | .tag | .extending => true
  | _ => false

/-- `can_take_variation_selector`. -/
def takes_selector : Kind → Bool
  | .picture | .indicator | .other => true
  | _ => false

/-- `ends_with_emoji_element`. -/
def ends_with_emoji : List Kind → Bool
  | [] => false
  | kind :: before => if extends_cluster kind then ends_with_emoji before else kind = .picture

/-- `regional_indicators_before`. -/
def indicators : List Kind → Nat
  | .indicator :: before => indicators before + 1
  | _ => 0

def tags : List Kind → Nat
  | .tag :: before => tags before + 1
  | _ => 0

/-- BS5: the joiner before a pictograph that joins it to another one. -/
def joiners (first : Kind) : List Kind → Nat
  | .joiner :: before => if first = .picture ∧ ends_with_emoji before = true then 1 else 0
  | _ => 0

/-- `TextSegmentation::backspace_start`: how many codepoints go. -/
def deleted : List Kind → Nat
  | [] => 0
  | .lineFeed :: .carriageReturn :: _ => 2
  | .lineFeed :: _ => 1
  | .carriageReturn :: _ => 1
  | .selector :: base :: before => if takes_selector base then 2 + joiners base before else 1
  | .selector :: [] => 1
  | .indicator :: before => if indicators before % 2 = 1 then 2 else 1
  | .tag :: before => 1 + tags before
  | first :: before => 1 + joiners first before

theorem indicators_are_there : ∀ text, indicators text ≤ text.length := by
  intro text
  induction text with
  | nil => exact Nat.le_refl _
  | cons kind before ih => cases kind <;> simp [indicators] <;> omega

theorem tags_are_there : ∀ text, tags text ≤ text.length := by
  intro text
  induction text with
  | nil => exact Nat.le_refl _
  | cons kind before ih => cases kind <;> simp [tags] <;> omega

theorem joiners_are_there (first : Kind) (text : List Kind) : joiners first text ≤ text.length := by
  unfold joiners
  split
  · split <;> simp
  · exact Nat.zero_le _

/-- Where there is text, a press deletes some of it, and no more than there is. -/
theorem something_goes (text : List Kind) (some_text : text ≠ []) : 1 ≤ deleted text ∧ deleted text ≤ text.length := by
  unfold deleted
  split
  · exact absurd rfl some_text
  · simp
  · simp
  · simp
  · rename_i base before
    have := joiners_are_there base before
    split <;> simp <;> omega
  · simp
  · rename_i before
    have := indicators_are_there before
    split <;> simp <;> omega
  · rename_i before
    have := tags_are_there before
    simp; omega
  · rename_i first before _ _ _ _ _ _ _
    have := joiners_are_there first before
    simp; omega

/-- The text after a press. -/
def press (text : List Kind) : List Kind := text.drop (deleted text)

def pressed : Nat → List Kind → List Kind
  | 0, text => text
  | times + 1, text => pressed times (press text)

/-- As many presses as there are codepoints delete everything. -/
theorem the_start_is_reached : ∀ (times : Nat) (text : List Kind), text.length ≤ times → pressed times text = [] := by
  intro times
  induction times with
  | zero => intro text short; exact List.eq_nil_of_length_eq_zero (Nat.le_zero.mp short)
  | succ times ih =>
    intro text short
    refine ih (press text) ?_
    by_cases none : text = []
    · subst none; simp [press]
    · have := something_goes text none
      simp only [press, List.length_drop]
      omega

/-- A flag goes as one: the second of a pair of regional indicators takes the first with it, and one without a partner goes alone. -/
theorem a_flag_goes_as_one (before : List Kind) (none : indicators before = 0) :
    deleted (.indicator :: .indicator :: before) = 2 ∧ deleted (.indicator :: before) = 1 := by
  simp [deleted, indicators, none]

/-- The joiner before a letter stays: only a pictograph takes one with it. -/
theorem a_joiner_of_letters_stays (before : List Kind) : deleted (.other :: .joiner :: before) = 1 := by
  simp [deleted, joiners]

end FerroLean.Src.FerroUIRenderingContracts.BackspaceStart
