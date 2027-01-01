/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `notifications/show_app_notification_action.rs` (#1866)

  `ShowAppNotificationAction`: the system notification it builds from its properties
  (`build_notification`: the title first, then the text and the additional text that are set;
  the arguments, tag, group, channel, sound, scenario and the buttons in their order) and what it answers when it
  runs (`execute`: `false` without showing anything while disabled, else whether the manager showed
  the notification). A button definition is a button with its content, its encoded arguments and
  its style and activation type (`to_button`; the arguments are pairs separated by `;`, empty pairs left out).
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AppNotificationAction

/-- The texts of `build_notification`: the title (empty when unset), then the text and the
    additional text where they are set. -/
def texts (title text additional : Option String) : List String :=
  [title.getD ""] ++ text.toList ++ additional.toList

/-- `AppNotificationButtonDefinition`: content, arguments (as characters), style as a number, and
    whether it activates the application in the background. -/
structure ButtonDefinition where
  content : Option String
  arguments : Option (List Char)
  style : Nat
  background : Bool
  deriving DecidableEq, Repr

/-- `text.split(';')` of `parse_arguments`. -/
def splitSemicolons : List Char → List (List Char)
  | [] => [[]]
  | c :: cs =>
    if c = ';' then [] :: splitSemicolons cs
    else match splitSemicolons cs with
      | w :: ws => (c :: w) :: ws
      | [] => [[c]]

/-- `to_button`: the content (empty when unset), the pairs of the arguments (empty ones left
    out), the style and the activation type. -/
def toButton (b : ButtonDefinition) : String × List (List Char) × Nat × Bool :=
  (b.content.getD "", (splitSemicolons (b.arguments.getD [])).filter (fun p => !p.isEmpty), b.style,
    b.background)

/-- `show_app_notification_action.rs` (L96-L100, L252-L276): the notification has its title first
    and one to three texts, the text before the additional text, each only where set; its buttons
    are the definitions in their order, one each; a button without content or arguments has an
    empty content and no argument pairs, and empty pairs of the arguments are left out. -/
theorem build_texts_and_buttons (title text additional : Option String)
    (defs : List ButtonDefinition) :
    (texts title text additional).head? = some (title.getD "") ∧
    1 ≤ (texts title text additional).length ∧ (texts title text additional).length ≤ 3 ∧
    texts none (some "a") none = ["", "a"] ∧
    texts (some "T") none (some "b") = ["T", "b"] ∧
    (defs.map toButton).length = defs.length ∧
    toButton ⟨none, none, 0, false⟩ = ("", [], 0, false) ∧
    toButton ⟨none, none, 0, true⟩ = ("", [], 0, true) ∧
    (toButton ⟨some "Reply", some "a=r;;id=7".toList, 2, false⟩).2.1 = ["a=r".toList, "id=7".toList] := by
  refine ⟨rfl, ?_, ?_, rfl, rfl, by simp, by decide, by decide, by decide⟩
  · simp [texts]
  · cases text <;> cases additional <;> simp [texts]

/-- What `execute` answers and how often it asked the manager to show. -/
def execute (enabled : Bool) (shown : Bool) : Bool × Nat :=
  if !enabled then (false, 0) else (shown, 1)

/-- `show_app_notification_action.rs` (L230-L237): a disabled action shows nothing and answers
    `false`; an enabled one asks the manager once and answers whether it showed the notification
    (`false` where notifications are not supported). -/
theorem execute_disabled_shows_nothing (shown : Bool) :
    execute false shown = (false, 0) ∧ execute true shown = (shown, 1) ∧
    ((execute true shown).1 = true → shown = true) := by
  refine ⟨rfl, rfl, fun h => by simpa [execute] using h⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AppNotificationAction
