/-!
  # FerroLean.Src.Tools.FerroUICApiGenerator.PureBodies

  The bodies `src/tools/FerroUI.CApi.Generator/pure.rs` keeps of functions that only compute, which a binding writes in its
  own language instead of a call:
  - a body each path of which ends with `return` or `fail` always has an answer, whatever its parameters are;
  - the statements of a loop over a fixed array, written once for each element, do what the loop does.
-/

namespace FerroLean.Src.Tools.FerroUICApiGenerator.PureBodies

/-- The parameters and locals of a function, by number. -/
abbrev Env := Nat → Int

/-- The statements of a body, each with what follows it; `other` is empty for an `if` without another side. -/
inductive Body where
  | done
  | set (name : Nat) (value : Env → Int) (rest : Body)
  | choice (test : Env → Bool) (one other rest : Body)
  | result (value : Env → Int)
  | fail

inductive Outcome where
  | fell (env : Env)
  | value (result : Int)
  | failed

def update (env : Env) (name : Nat) (value : Int) : Env := fun at_ => if at_ = name then value else env at_

/-- What follows a side is done where the side did not end the function. -/
def Outcome.andThen (outcome : Outcome) (next : Env → Outcome) : Outcome :=
  match outcome with
  | .fell env => next env
  | .value result => .value result
  | .failed => .failed

def run : Body → Env → Outcome
  | .done, env => .fell env
  | .set name value rest, env => run rest (update env name (value env))
  | .choice test one other rest, env => (if test env then run one env else run other env).andThen (run rest)
  | .result value, env => .value (value env)
  | .fail, _ => .failed

/-- Each path ends the function: what `Writer::block` makes with `returns`. -/
def ends : Body → Bool
  | .done => false
  | .set _ _ rest => ends rest
  | .choice _ one other rest => (ends one && ends other) || ends rest
  | .result _ => true
  | .fail => true

def isAnswer : Outcome → Bool
  | .fell _ => false
  | .value _ => true
  | .failed => true

theorem answer_goes_on (outcome : Outcome) (next : Env → Outcome) (h : isAnswer outcome = true) :
    isAnswer (outcome.andThen next) = true := by
  cases outcome <;> simp_all [Outcome.andThen, isAnswer]

theorem answer_of_the_rest (outcome : Outcome) (next : Env → Outcome) (h : ∀ env, isAnswer (next env) = true) :
    isAnswer (outcome.andThen next) = true := by
  cases outcome <;> simp_all [Outcome.andThen, isAnswer]

/-- A body that ends on each path has an answer for all parameters: no code of a binding falls out of it. -/
theorem capi_gen_pure_body_that_ends_answers (body : Body) (h : ends body = true) : ∀ env, isAnswer (run body env) = true := by
  induction body with
  | done => simp [ends] at h
  | set name value rest ih => intro env; exact ih h _
  | choice test one other rest ihOne ihOther ihRest =>
    intro env
    rw [ends, Bool.or_eq_true, Bool.and_eq_true] at h
    rw [run]
    cases h with
    | inl both =>
      apply answer_goes_on
      by_cases t : test env = true
      · rw [ite_eq_left t]; exact ihOne both.1 env
      · rw [ite_eq_right t]; exact ihOther both.2 env
    | inr later => exact answer_of_the_rest _ _ (ihRest later)
  | result value => intro env; rfl
  | fail => intro env; rfl

/-- One body after another. -/
def append : Body → Body → Body
  | .done, next => next
  | .set name value rest, next => .set name value (append rest next)
  | .choice test one other rest, next => .choice test one other (append rest next)
  | .result value, _ => .result value
  | .fail, _ => .fail

theorem run_append (first next : Body) : ∀ env, run (append first next) env = (run first env).andThen (run next) := by
  induction first with
  | done => intro env; rfl
  | set name value rest ih => intro env; exact ih _
  | choice test one other rest _ _ ih =>
    intro env
    simp only [append, run]
    cases (if test env then run one env else run other env) with
    | fell after => exact ih after
    | value result => rfl
    | failed => rfl
  | result value => intro env; rfl
  | fail => intro env; rfl

/-- The statements of a loop, once for each element of a fixed array. -/
def unrolled (elements : List Nat) (each : Nat → Body) : Body := elements.foldr (fun element rest => append (each element) rest) .done

/-- The loop itself: an element after the other, until one ends the function. -/
def looped (each : Nat → Body) : List Nat → Env → Outcome
  | [], env => .fell env
  | element :: rest, env => (run (each element) env).andThen (looped each rest)

theorem capi_gen_pure_loop_is_its_statements (elements : List Nat) (each : Nat → Body) :
    ∀ env, run (unrolled elements each) env = looped each elements env := by
  induction elements with
  | nil => intro env; rfl
  | cons element rest ih =>
    intro env
    have step : run (unrolled (element :: rest) each) env = (run (each element) env).andThen (run (unrolled rest each)) :=
      run_append (each element) (unrolled rest each) env
    rw [step, looped]
    cases run (each element) env with
    | fell after => exact ih after
    | value result => rfl
    | failed => rfl

end FerroLean.Src.Tools.FerroUICApiGenerator.PureBodies
