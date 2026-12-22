/-!
  # FerroLean.Src.FerroUIBase.StyleFrames

  The frames of an element (`src/FerroUI.Base/styling`, `property_store/value_store.rs`), the one engine for the styles of FerroUI and of .NET
  (`bindings/avalonia/src/Avalonia.Base/Runtime/StylingEngineRuntime.cs` gives it the setters of .NET). A style gives its setters once,
  as a frame that all elements it matches share; an element has a list of the frames, from the weakest to the
  strongest, with a bit for each that says whether it is on.

  `rank` is `FramePriority`: three times the binding priority (trigger 1, template 2, style 3) and the kind (a style of
  the tree 0, the theme of the templated parent 1, the theme of the control 2). The lower one wins.
-/

namespace FerroLean.Src.FerroUIBase.StyleFrames

structure Frame where
  rank : Nat
  style : Nat
  /-- Property and value. A value that is an object of .NET is the number of its counted form. -/
  values : List (Nat × Nat)
  deriving DecidableEq, Repr

/-- The frames of an element with their bits. -/
abbrev Frames := List (Frame × Bool)

def rankOf (priority kind : Nat) : Nat := priority * 3 + kind
def trigger : Nat := 1
def template : Nat := 2
def style : Nat := 3
def ofTree : Nat := 0
def ofParent : Nat := 1
def ofTheme : Nat := 2

/-- `insert_frame`: behind all that are weaker or equal, so of two equal ones the later wins. -/
def add (f : Frame) (on : Bool) : Frames → Frames
  | [] => [(f, on)]
  | e :: rest => if f.rank ≤ e.1.rank then e :: add f on rest else (f, on) :: e :: rest

/-- The frame that gives a property its value: the strongest that is on and has it. -/
def winner (p : Nat) : Frames → Option Frame
  | [] => none
  | e :: rest => match winner p rest with
    | some w => some w
    | none => if e.2 && (e.1.values.lookup p).isSome then some e.1 else none

def valueOf (frames : Frames) (p : Nat) : Option Nat := (winner p frames).bind (·.values.lookup p)

/-- What a property is: an animation, the local value, a frame, else what is inherited or the default. -/
def effective (animated localValue : Option Nat) (frames : Frames) (below p : Nat) : Nat :=
  ((animated.orElse (fun _ => localValue)).orElse (fun _ => valueOf frames p)).getD below

/-- A class or a property that a selector watches turns a frame on or off: one bit of this element. -/
def turn (at_ : Nat) (on : Bool) : Frames → Frames
  | [] => []
  | e :: rest => match at_ with
    | 0 => (e.1, on) :: rest
    | n + 1 => e :: turn n on rest

def ordered (frames : Frames) : Prop := frames.Pairwise (fun a b => b.1.rank ≤ a.1.rank)

def has (f : Frame) (p : Nat) : Prop := (f.values.lookup p).isSome = true

theorem adding_keeps_the_order (f : Frame) (on : Bool) (frames : Frames) (h : ordered frames) : ordered (add f on frames) := by
  have members : ∀ l : Frames, ∀ x, x ∈ add f on l → x = (f, on) ∨ x ∈ l := by
    intro l
    induction l with
    | nil => intro x hx; exact .inl (by simpa [add] using hx)
    | cons e rest ih =>
      intro x hx
      unfold add at hx; split at hx
      · rcases List.mem_cons.mp hx with c | c
        · exact .inr (c ▸ List.mem_cons_self ..)
        · exact (ih x c).imp id (List.mem_cons_of_mem _)
      · exact (List.mem_cons.mp hx)
  induction frames with
  | nil => simp [add, ordered]
  | cons e rest ih =>
    obtain ⟨first, others⟩ := List.pairwise_cons.mp h
    unfold add; split
    · rename_i c
      refine List.pairwise_cons.mpr ⟨fun x hx => ?_, ih others⟩
      rcases members rest x hx with q | q
      · rw [q]; exact c
      · exact first x q
    · rename_i c
      refine List.pairwise_cons.mpr ⟨fun x hx => ?_, h⟩
      rcases List.mem_cons.mp hx with q | q
      · rw [q]; show e.1.rank ≤ f.rank; omega
      · have := first x q; show x.1.rank ≤ f.rank; omega

/-- The value comes from a frame that is on and has the property, and no such frame is stronger. -/
theorem winner_is_the_strongest (p : Nat) (frames : Frames) (h : ordered frames) (w : Frame) (won : winner p frames = some w) :
    (w, true) ∈ frames ∧ has w p ∧ ∀ f, (f, true) ∈ frames → has f p → w.rank ≤ f.rank := by
  induction frames with
  | nil => simp [winner] at won
  | cons e rest ih =>
    obtain ⟨first, others⟩ := List.pairwise_cons.mp h
    unfold winner at won
    split at won
    · rename_i v inRest
      cases won
      obtain ⟨a, b, c⟩ := ih others inRest
      refine ⟨List.mem_cons_of_mem _ a, b, fun f hf hp => ?_⟩
      rcases List.mem_cons.mp hf with q | q
      · have := first _ a; rw [← q] at this; exact this
      · exact c f q hp
    · rename_i noneInRest
      split at won
      · rename_i good
        cases won
        have on : e.2 = true ∧ (e.1.values.lookup p).isSome = true := by simpa using good
        refine ⟨by rw [← on.1]; exact List.mem_cons_self .., on.2, fun f hf hp => ?_⟩
        rcases List.mem_cons.mp hf with q | q
        · rw [← q]; exact Nat.le_refl _
        · -- Nothing in the rest is on and has it.
          exfalso
          have nothing : ∀ l : Frames, winner p l = none → ∀ g, (g, true) ∈ l → ¬ has g p := by
            intro l
            induction l with
            | nil => simp
            | cons x xs ihx =>
              intro hn g hg hgp
              unfold winner at hn
              split at hn
              · cases hn
              · rename_i tail
                rcases List.mem_cons.mp hg with r | r
                · rw [← r] at hn; simp [show (g.values.lookup p).isSome = true from hgp] at hn
                · exact ihx tail g r hgp
          exact nothing rest noneInRest f q hp
      · cases won

theorem no_frame_no_winner (p : Nat) (frames : Frames) (nobody : ∀ g, (g, true) ∈ frames → ¬ has g p) : winner p frames = none := by
  induction frames with
  | nil => rfl
  | cons x xs ih =>
    unfold winner
    rw [ih (fun g hg => nobody g (List.mem_cons_of_mem _ hg))]
    have : ¬(x.2 && (x.1.values.lookup p).isSome) = true := by
      intro both
      simp only [Bool.and_eq_true] at both
      exact nobody x.1 (by rw [← both.1]; exact List.mem_cons_self ..) both.2
    simp only [this, Bool.false_eq_true, ite_false]

/-- Of equal ones the one that came last wins: a frame that is added, is on and has the property gives the value unless a
    stronger one does. -/
theorem last_of_equals_wins (p : Nat) (f : Frame) (frames : Frames) (h : ordered frames) (hasIt : has f p)
    (noStronger : ∀ g, (g, true) ∈ frames → has g p → f.rank ≤ g.rank) : winner p (add f true frames) = some f := by
  induction frames with
  | nil => simp [add, winner, show (f.values.lookup p).isSome = true from hasIt]
  | cons e rest ih =>
    obtain ⟨first, others⟩ := List.pairwise_cons.mp h
    unfold add; split
    · unfold winner
      rw [ih others (fun g hg hp => noStronger g (List.mem_cons_of_mem _ hg) hp)]
    · rename_i c
      have nobody : ∀ g, (g, true) ∈ e :: rest → ¬ has g p := by
        intro g hg hp
        have := noStronger g hg hp
        rcases List.mem_cons.mp hg with q | q
        · rw [← q] at c; exact c this
        · have := first _ q; simp only at this; omega
      rw [winner, no_frame_no_winner p _ nobody]
      simp [show (f.values.lookup p).isSome = true from hasIt]

/-- Turning a frame on or off changes only properties it has setters for: those are all that have to be looked at. -/
theorem turning_changes_only_its_properties (p at_ : Nat) (on : Bool) (frames : Frames)
    (not_ : ∀ e, frames[at_]? = some e → ¬ has e.1 p) : winner p (turn at_ on frames) = winner p frames := by
  induction frames generalizing at_ with
  | nil => cases at_ <;> rfl
  | cons e rest ih =>
    cases at_ with
    | zero =>
      have : (e.1.values.lookup p).isSome = false := (Bool.not_eq_true _).mp (not_ e rfl)
      simp [turn, winner, this]
    | succ n =>
      simp only [turn, winner]
      rw [ih n (fun x hx => not_ x (by simpa using hx))]

/-- A local value or an animation is not touched by any frame. -/
theorem frames_do_not_reach_a_local_value (animated : Option Nat) (value : Nat) (frames other : Frames) (below p : Nat) :
    effective animated (some value) frames below p = effective animated (some value) other below p := by
  cases animated <;> rfl

/-- Some setters have to be made for each element (bindings, templates, resources that are looked up). They may go into
    a frame of their own beside the shared one: two frames of one rank, next to each other, that share no property give
    the same values as one with the setters of both. -/
theorem frame_may_be_split (p : Nat) (one two : List (Nat × Nat)) (rank id : Nat) (on : Bool) (weaker stronger : Frames)
    (apart : (one.lookup p).isSome = false ∨ (two.lookup p).isSome = false) :
    valueOf (weaker ++ (⟨rank, id, one⟩, on) :: (⟨rank, id, two⟩, on) :: stronger) p =
    valueOf (weaker ++ (⟨rank, id, one ++ two⟩, on) :: stronger) p := by
  have both : (one ++ two).lookup p = (one.lookup p).or (two.lookup p) := by
    induction one with
    | nil => simp
    | cons x xs ih =>
      simp only [List.cons_append, List.lookup]
      split
      · simp
      · rename_i c
        apply ih
        rcases apart with a | a
        · left; simpa [List.lookup, c] using a
        · exact .inr a
  unfold valueOf
  induction weaker with
  | nil =>
    simp only [List.nil_append, winner]
    cases winner p stronger with
    | some w => rfl
    | none =>
      cases on
      · simp
      · rcases apart with a | a
        · have a' : one.lookup p = none := by simpa using a
          cases c : two.lookup p <;> simp [a', both, c]
        · have a' : two.lookup p = none := by simpa using a
          cases c : one.lookup p <;> simp [a', both, c]
  | cons x xs ih =>
    simp only [List.cons_append, winner]
    generalize ga : winner p (xs ++ (⟨rank, id, one⟩, on) :: (⟨rank, id, two⟩, on) :: stronger) = a at ih ⊢
    generalize gb : winner p (xs ++ (⟨rank, id, one ++ two⟩, on) :: stronger) = b at ih ⊢
    cases a <;> cases b
    · rfl
    · rename_i w
      have := winner_has p _ w gb
      simp only [Option.bind] at ih
      rw [← ih] at this; cases this
    · rename_i w
      have := winner_has p _ w ga
      simp only [Option.bind] at ih
      rw [ih] at this; cases this
    · exact ih
where
  winner_has (p : Nat) (frames : Frames) (w : Frame) (won : winner p frames = some w) : (w.values.lookup p).isSome = true := by
    induction frames with
    | nil => cases won
    | cons e rest ih =>
      unfold winner at won
      split at won
      · rename_i v tail; cases won; exact ih tail
      · split at won
        · rename_i good; cases won; simp only [Bool.and_eq_true] at good; exact good.2
        · cases won

end FerroLean.Src.FerroUIBase.StyleFrames
