/-!
  # FerroLean.Src.FerroUIControls.GivenMenuHandlers

  A menu is attached to the handler of its input when it enters a tree, and detached when it leaves. A binding of another language makes its
  menus as FerroUI does and gives them the handler of an application after that (`src/FerroUI.Controls/language_binding/menus.rs`), once and
  before they are in a tree. So the handler that is detached is the one that was attached.
-/

namespace FerroLean.Src.FerroUIControls.GivenMenuHandlers

structure Menu where
  /-- The handler it was made with. -/
  own : Nat
  given : Option Nat := none
  /-- The handlers that are attached to it. -/
  attached : List Nat := []

/-- `MenuBase::handler`. -/
def handler (m : Menu) : Nat := m.given.getD m.own

inductive Act where
  | give (handler : Nat)
  | attach
  | detach

def step (m : Menu) : Act → Menu
  | .give one => { m with given := some (m.given.getD one) }
  | .attach => { m with attached := handler m :: m.attached }
  | .detach => { m with attached := m.attached.erase (handler m) }

/-- A menu gets a handler once: the first stays, whatever happens after it. -/
theorem the_first_one_stays (acts : List Act) : ∀ (m : Menu) (one : Nat), m.given = some one → (acts.foldl step m).given = some one := by
  induction acts with
  | nil => intro m one is; exact is
  | cons act rest ih =>
    intro m one is
    refine ih _ one ?_
    cases act with
    | give other => simp [step, is]
    | attach => exact is
    | detach => exact is

/-- The handler that is detached is the one that was attached, whoever tries to give the menu another one between. -/
theorem detached_from_the_one_it_was_attached_to (m : Menu) (one : Nat) (is : m.given = some one) (gives : List Nat) :
    (step ((gives.map Act.give).foldl step (step m .attach)) .detach).attached = m.attached := by
  have same : ∀ (gives : List Nat) (m : Menu), ((gives.map Act.give).foldl step m).attached = m.attached := by
    intro gives
    induction gives with
    | nil => intro m; rfl
    | cons other rest ih => intro m; exact ih _
  have stays := the_first_one_stays (gives.map Act.give) (step m .attach) one is
  show List.erase _ (Option.getD _ _) = _
  rw [same, stays]
  show ((m.given.getD m.own) :: m.attached).erase one = m.attached
  rw [is]
  exact List.erase_cons_head one m.attached

/-- Counterexample: a menu that gets one while it is in a tree is detached from that, and the first stays attached. -/
theorem given_in_a_tree_it_is_too_late : (step (step (step ⟨1, none, []⟩ .attach) (.give 2)) .detach).attached = [1] := by decide

end FerroLean.Src.FerroUIControls.GivenMenuHandlers
