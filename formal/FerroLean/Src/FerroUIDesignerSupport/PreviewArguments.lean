/-!
  # FerroLean.Src.FerroUIDesignerSupport.PreviewArguments

  What a designer starts the previewer with (`remote/command_line_args.rs`): options with a value each, and the application. The value of an option
  is the next argument, whatever that looks like. Without an application or a transport there is nothing to preview, and an option at the end is
  without its value. That the texts of the transport and of the page are addresses is not part of this.
-/

namespace FerroLean.Src.FerroUIDesignerSupport.PreviewArguments

inductive Name where
  | transport
  | method
  | htmlUrl
  | sessionId
  deriving DecidableEq

inductive Argument where
  | name (option : Name)
  | text (value : Nat)

structure Parsed where
  app : Option Nat := none
  values : Name → Option Argument := fun _ => none
  /-- The option whose value is the next argument. -/
  next : Option Name := none

def step (s : Parsed) (argument : Argument) : Option Parsed := match s.next with
  | some option => some { s with values := fun name => if name = option then some argument else s.values name, next := none }
  | none => match argument with
    | .name option => some { s with next := some option }
    | .text value => match s.app with
      | none => some { s with app := some value }
      | some _ => none

def read : List Argument → Parsed → Option Parsed
  | [], s => some s
  | argument :: rest, s => (step s argument).bind (read rest)

def isWhole (s : Parsed) : Bool := s.app.isSome && (s.values .transport).isSome && s.next.isNone

def parse (arguments : List Argument) : Option Parsed := match read arguments {} with
  | some s => if isWhole s = true then some s else none
  | none => none

/-- What is parsed has an application and a transport, and no option waits for its value. -/
theorem what_is_parsed_has_both (arguments : List Argument) (parsed : Parsed) (is : parse arguments = some parsed) : isWhole parsed = true := by
  unfold parse at is
  split at is
  · split at is
    · rename_i whole
      cases is
      exact whole
    · cases is
  · cases is

/-- The value of an option is the argument after it, also where that is the name of another one. -/
theorem a_value_is_taken_as_it_is (s : Parsed) (option : Name) (argument : Argument) (waits : s.next = some option) :
    ∃ after, step s argument = some after ∧ after.values option = some argument ∧ after.next = none := by
  refine ⟨{ s with values := fun name => if name = option then some argument else s.values name, next := none }, ?_, ?_, rfl⟩
  · simp only [step, waits]
  · simp

theorem read_append (first second : List Argument) : ∀ s, read (first ++ second) s = (read first s).bind (read second) := by
  induction first with
  | nil => intro s; simp [read]
  | cons argument rest ih =>
    intro s
    simp only [List.cons_append, read]
    cases step s argument with
    | none => rfl
    | some after => exact ih after

/-- An option at the end has no value, which is refused. -/
theorem an_option_needs_its_value (arguments : List Argument) (s : Parsed) (option : Name) (before : read arguments {} = some s)
    (nothing : s.next = none) : parse (arguments ++ [.name option]) = none := by
  have after : read (arguments ++ [.name option]) {} = some { s with next := some option } := by
    rw [read_append, before]
    simp [read, step, nothing]
  unfold parse
  rw [after]
  simp [isWhole]

/-- A second application is refused. -/
theorem there_is_one_application (s : Parsed) (first second : Nat) (has : s.app = some first) (nothing : s.next = none) :
    step s (.text second) = none := by simp only [step, nothing, has]

end FerroLean.Src.FerroUIDesignerSupport.PreviewArguments
