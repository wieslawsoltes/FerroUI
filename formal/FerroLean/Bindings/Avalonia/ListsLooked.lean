/-!
  # FerroLean.Bindings.Avalonia.ListsLooked

  The elements .NET has objects for are in two lists (`bindings/avalonia/native/src/managed_collected.rs`). A look takes one of them whole, so that
  .NET reads it without a lock while new elements come to the empty one. What .NET says of each element then decides where it goes: back to its list,
  to the elements only a full collection takes, or back to FerroUI. Nothing is lost on the way, and nothing is given back twice.
-/

namespace FerroLean.Bindings.Avalonia.ListsLooked

/-- What a look says of an element. -/
inductive Found where
  | stays
  | grown
  | gone
  deriving DecidableEq

structure Lists where
  young : List Nat := []
  old : List Nat := []
  /-- Those .NET looks at now. -/
  seen : List Nat := []
  /-- Those given back to FerroUI. -/
  gone : List Nat := []

inductive Step where
  | add (element : Nat)
  | look (isFull : Bool)
  | looked (isFull : Bool) (says : Nat → Found)

def found (says : Nat → Found) (what : Found) (elements : List Nat) : List Nat := elements.filter (fun element => says element == what)

/-- `meanwhile`: what came to the list during the look stays in it. -/
def step (meanwhile : Bool) (s : Lists) : Step → Lists
  | .add element => { s with young := element :: s.young }
  | .look true => { s with old := [], seen := s.old ++ s.seen }
  | .look false => { s with young := [], seen := s.young ++ s.seen }
  | .looked true says =>
    { young := s.young
      old := (if meanwhile then s.old else []) ++ found says .stays s.seen ++ found says .grown s.seen
      seen := []
      gone := found says .gone s.seen ++ s.gone }
  | .looked false says =>
    { young := (if meanwhile then s.young else []) ++ found says .stays s.seen
      old := s.old ++ found says .grown s.seen
      seen := []
      gone := found says .gone s.seen ++ s.gone }

def run (meanwhile : Bool) (steps : List Step) : Lists := steps.foldl (step meanwhile) {}

/-- How often an element is anywhere. -/
def anywhere (s : Lists) (element : Nat) : Nat :=
  s.young.count element + s.old.count element + s.seen.count element + s.gone.count element

/-- How often a step brings it. -/
def came (element : Nat) : Step → Nat
  | .add one => if one = element then 1 else 0
  | .look _ => 0
  | .looked _ _ => 0

/-- What is said of an element puts it into one part. -/
theorem each_is_in_one_part (says : Nat → Found) (x : Nat) : ∀ elements : List Nat,
    (found says .stays elements).count x + (found says .grown elements).count x + (found says .gone elements).count x = elements.count x
  | [] => rfl
  | e :: rest => by
    have ih := each_is_in_one_part says x rest
    unfold found at ih ⊢
    cases h : says e <;> simp [h, List.count_cons] <;> omega

theorem step_keeps_all (s : Lists) (a : Step) (x : Nat) : anywhere (step true s a) x = anywhere s x + came x a := by
  cases a with
  | add e => simp only [step, anywhere, came, List.count_cons, beq_iff_eq]; omega
  | look isFull => cases isFull <;> simp only [step, anywhere, came, List.count_append, List.count_nil] <;> omega
  | looked isFull says =>
    have parts := each_is_in_one_part says x s.seen
    cases isFull <;> simp only [step, anywhere, came, List.count_append, List.count_nil, ite_true] <;> omega

/-- In whatever order elements come and .NET looks: each is as often in a list or given back as it came. -/
theorem nobody_is_lost (steps : List Step) (x : Nat) : anywhere (run true steps) x = (steps.map (came x)).sum := by
  suffices all : ∀ s, anywhere (steps.foldl (step true) s) x = anywhere s x + (steps.map (came x)).sum by
    have is := all {}
    have nothing : anywhere {} x = 0 := rfl
    unfold run
    omega
  induction steps with
  | nil => intro s; rfl
  | cons a rest ih =>
    intro s
    rw [List.foldl_cons, ih, step_keeps_all, List.map_cons, List.sum_cons]
    omega

/-- An element that came once is given back once at most, and is in no list after that. -/
theorem given_back_once (steps : List Step) (x : Nat) (once : (steps.map (came x)).sum ≤ 1) :
    (run true steps).gone.count x ≤ 1 ∧ ((run true steps).gone.count x = 1 →
      (run true steps).young.count x + (run true steps).old.count x + (run true steps).seen.count x = 0) := by
  have all := nobody_is_lost steps x
  unfold anywhere at all
  exact ⟨by omega, fun _ => by omega⟩

/-- Counterexample: a list that is what the look left of it loses the element that came during the look, whose memory is never given back. -/
theorem without_what_came_meanwhile_one_is_lost :
    anywhere (run false [.look false, .add 1, .looked false (fun _ => .stays)]) 1 = 0 := by decide

end FerroLean.Bindings.Avalonia.ListsLooked
