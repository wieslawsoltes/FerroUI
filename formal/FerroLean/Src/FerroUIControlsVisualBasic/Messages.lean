/-!
  # FerroUI.Controls.VisualBasic: the number for the buttons of a message box

  The model of `MessageOptions::of` in `boxes.rs`, with divisions for the shifts and the masks.
-/

namespace FerroLean.Src.FerroUIControlsVisualBasic.Messages

/-- How many buttons a message box has. -/
def count (number : Nat) : Nat :=
  match number % 16 with
  | 1 => 2
  | 2 => 3
  | 3 => 3
  | 4 => 2
  | 5 => 2
  | _ => 1

/-- The place of the button that Enter presses. -/
def usual (number : Nat) : Nat := min (number / 256 % 4) (count number - 1)

/-- The digit of the number that chooses the picture. -/
def icon (number : Nat) : Nat := number / 16 % 16

/-- There is always a button. -/
theorem has_a_button (number : Nat) : 0 < count number := by
  unfold count
  split <;> decide

/-- `MessageOptions::of`: the button that Enter presses is one of those that are there. -/
theorem basic_message_has_its_usual_button (number : Nat) : usual number < count number := by
  have h := has_a_button number
  simp only [usual]
  omega

/-- `MessageOptions::of`: the buttons, the picture and the usual button do not change each other. -/
theorem basic_message_parts_are_apart (buttons picture place : Nat)
    (h_buttons : buttons < 16) (h_picture : picture < 16) (h_place : place < 4) :
    let number := place * 256 + picture * 16 + buttons
    number % 16 = buttons ∧ icon number = picture ∧ number / 256 % 4 = place := by
  simp only [icon]
  omega

end FerroLean.Src.FerroUIControlsVisualBasic.Messages
