/-!
  # FerroLean.Bindings.Avalonia.Followed

  What .NET follows in FerroUI: the value of a property (`ferro_avalonia_follow`) and the element a binding starts at
  (`ferro_avalonia_element_follow`), and the texts the nodes of a binding are made of (`ferro_avalonia_path`). An event
  tells all that heard it when it began (`HandlerList::snapshot`), and each of them may end others meanwhile. The last
  reference to an object that goes ends all that follow it.
-/

namespace FerroLean.Bindings.Avalonia.Followed

/-- What happened to who follows something. -/
inductive Entry where
  | told (who value : Nat)
  | ended (who : Nat)
  deriving DecidableEq, Repr

structure State where
  /-- Who has not ended; the code has `is_over`. -/
  isOpen : Nat → Bool
  /-- What happened, the last first. -/
  log : List Entry

def start : State := ⟨fun _ => true, []⟩

def finish (s : State) (who : Nat) : State := ⟨fun w => if w = who then false else s.isOpen w, .ended who :: s.log⟩

/-- An event tells those of its list. `ends` says whom each of them ends, and `asks` whether who has ended is left out. -/
def tell (asks : Bool) (ends : Nat → List Nat) (value : Nat) : List Nat → State → State
  | [], s => s
  | who :: rest, s =>
    if asks = true ∧ s.isOpen who = false then tell asks ends value rest s
    else tell asks ends value rest ((ends who).foldl finish ⟨s.isOpen, .told who value :: s.log⟩)

inductive Op where
  | change (value : Nat) (ends : Nat → List Nat)
  | finish (who : Nat)

def step (asks : Bool) (all : List Nat) (s : State) : Op → State
  | .change value ends => tell asks ends value (all.filter s.isOpen) s
  | .finish who => finish s who

def run (asks : Bool) (all : List Nat) (ops : List Op) (s : State) : State := ops.foldl (step asks all) s

/-- Nobody was told a value after its end. -/
def Quiet : List Entry → Prop
  | [] => True
  | .told who _ :: before => Entry.ended who ∉ before ∧ Quiet before
  | .ended _ :: before => Quiet before

structure Good (s : State) : Prop where
  over : ∀ who, Entry.ended who ∈ s.log → s.isOpen who = false
  quiet : Quiet s.log

theorem finish_is_good (s : State) (h : Good s) (who : Nat) : Good (finish s who) := by
  constructor
  · intro w hw
    simp only [finish, List.mem_cons, Entry.ended.injEq] at hw ⊢
    split
    · rfl
    · rename_i other
      cases hw with
      | inl e => exact absurd e other
      | inr m => exact h.over w m
  · simpa only [finish, Quiet] using h.quiet

theorem finishes_are_good (whos : List Nat) : ∀ s : State, Good s → Good (whos.foldl finish s) := by
  induction whos with
  | nil => intro s h; exact h
  | cons who rest ih => intro s h; exact ih _ (finish_is_good s h who)

theorem telling_is_good (ends : Nat → List Nat) (value : Nat) (list : List Nat) :
    ∀ s : State, Good s → Good (tell true ends value list s) := by
  induction list with
  | nil => intro s h; exact h
  | cons who rest ih =>
    intro s h
    simp only [tell]
    split
    · exact ih s h
    · rename_i open_
      refine ih _ (finishes_are_good _ _ ⟨?_, ?_⟩)
      · intro w hw
        simp only [List.mem_cons, reduceCtorEq, false_or] at hw
        exact h.over w hw
      · refine ⟨fun m => open_ ⟨trivial, h.over who m⟩, h.quiet⟩

/-- Nobody hears of a change after its end, whoever ends it, and when: also in the middle of the event that tells it. -/
theorem nobody_is_told_after_its_end (all : List Nat) (ops : List Op) : Quiet (run true all ops start).log := by
  suffices ∀ s, Good s → Good (run true all ops s) from (this start ⟨by simp [start], trivial⟩).quiet
  induction ops with
  | nil => exact fun _ h => h
  | cons op rest ih =>
    intro s h
    refine ih (step true all s op) ?_
    cases op with
    | change value ends => exact telling_is_good ends value _ s h
    | finish who => exact finish_is_good s h who

/-- Without the question, the event tells one that another one ended just before. -/
theorem event_tells_one_that_ended :
    ¬ Quiet (run false [1, 2] [.change 7 fun who => if who = 1 then [2] else []] start).log := by
  simp [run, step, tell, finish, start, Quiet]

/-- What somebody was told, the last first. -/
def toldTo (who : Nat) (log : List Entry) : List Nat :=
  log.filterMap fun | .told w value => if w = who then some value else none | .ended _ => none

def changes (ops : List Op) : List Nat := ops.filterMap fun | .change value _ => some value | .finish _ => none

theorem ends_tell_nothing (who : Nat) (whos : List Nat) :
    ∀ s : State, toldTo who (whos.foldl finish s).log = toldTo who s.log := by
  induction whos with
  | nil => intro s; rfl
  | cons w rest ih => intro s; rw [List.foldl_cons, ih]; simp [finish, toldTo]

theorem who_is_open_was (who : Nat) (whos : List Nat) :
    ∀ s : State, (whos.foldl finish s).isOpen who = true → s.isOpen who = true := by
  induction whos with
  | nil => intro s h; exact h
  | cons w rest ih =>
    intro s h
    have := ih _ h
    simp only [finish] at this
    split at this
    · cases this
    · exact this

theorem who_is_open_was_told (asks : Bool) (ends : Nat → List Nat) (value who : Nat) (list : List Nat) :
    ∀ s : State, (tell asks ends value list s).isOpen who = true → s.isOpen who = true := by
  induction list with
  | nil => intro s h; exact h
  | cons w rest ih =>
    intro s h
    simp only [tell] at h
    split at h
    · exact ih s h
    · exact who_is_open_was who (ends w) ⟨s.isOpen, .told w value :: s.log⟩ (ih _ h)

theorem others_are_told_nothing (asks : Bool) (ends : Nat → List Nat) (value who : Nat) (list : List Nat) (other : who ∉ list) :
    ∀ s : State, toldTo who (tell asks ends value list s).log = toldTo who s.log := by
  induction list with
  | nil => intro s; rfl
  | cons w rest ih =>
    intro s
    simp only [List.mem_cons, not_or] at other
    simp only [tell]
    split
    · exact ih other.2 s
    · rw [ih other.2, ends_tell_nothing]
      simp [toldTo, Ne.symm other.1]

theorem an_event_tells_once (ends : Nat → List Nat) (value who : Nat) (list : List Nat) (once : list.Nodup) (there : who ∈ list) :
    ∀ s : State, (tell true ends value list s).isOpen who = true →
      toldTo who (tell true ends value list s).log = value :: toldTo who s.log := by
  induction list with
  | nil => cases there
  | cons w rest ih =>
    intro s h
    have was := who_is_open_was_told true ends value who (w :: rest) s h
    rw [List.nodup_cons] at once
    simp only [tell] at h ⊢
    by_cases same : who = w
    · subst same
      rw [ite_eq_right (by simp [was])]
      rw [others_are_told_nothing true ends value who rest once.1, ends_tell_nothing]
      simp [toldTo]
    · have later : who ∈ rest := by simpa [same] using there
      split at h
      · rename_i over
        rw [ite_eq_left over]
        exact ih once.2 later s h
      · rename_i open_
        rw [ite_eq_right open_, ih once.2 later _ h, ends_tell_nothing]
        simp [toldTo, Ne.symm same]

theorem who_is_open_was_always (all : List Nat) (who : Nat) (ops : List Op) :
    ∀ s : State, (run true all ops s).isOpen who = true → s.isOpen who = true := by
  induction ops with
  | nil => intro s h; exact h
  | cons op rest ih =>
    intro s h
    have h := ih (step true all s op) h
    cases op with
    | change value ends => exact who_is_open_was_told true ends value who _ s h
    | finish w => exact who_is_open_was who [w] s h

/-- Who has not ended was told each change once, in the order of the changes. -/
theorem told_once_for_each_change (all : List Nat) (once : all.Nodup) (ops : List Op) (who : Nat) (there : who ∈ all)
    (still : (run true all ops start).isOpen who = true) :
    (toldTo who (run true all ops start).log).reverse = changes ops := by
  suffices ∀ s, (run true all ops s).isOpen who = true →
      toldTo who (run true all ops s).log = (changes ops).reverse ++ toldTo who s.log by
    rw [this start still]
    simp [start, toldTo]
  clear still
  induction ops with
  | nil => intro s _; simp [run, changes]
  | cons op rest ih =>
    intro s h
    have next := who_is_open_was_always all who rest (step true all s op) h
    have told := ih (step true all s op) h
    have same : run true all (op :: rest) s = run true all rest (step true all s op) := rfl
    rw [same, told]
    cases op with
    | change value ends =>
      have now := who_is_open_was_told true ends value who _ s next
      have mem : who ∈ all.filter s.isOpen := List.mem_filter.mpr ⟨there, now⟩
      have one := an_event_tells_once ends value who _ (List.Pairwise.filter _ once) mem s next
      simp only [step]
      rw [one]
      simp [changes]
    | finish w => simp [step, finish, toldTo, changes]

/-- Who followed first is told first: the property FerroUI shows has the value when .NET hears of the one beside it. -/
theorem first_followed_is_told_first (value : Nat) (list : List Nat) :
    ∀ s : State, (∀ who, s.isOpen who = true) →
      (tell true (fun _ => []) value list s).log = (list.map (Entry.told · value)).reverse ++ s.log := by
  induction list with
  | nil => intro s _; rfl
  | cons who rest ih =>
    intro s all
    simp only [tell, all who, Bool.true_eq_false, and_false, ite_false, List.foldl_nil]
    rw [ih ⟨s.isOpen, .told who value :: s.log⟩ all]
    simp

/-! ## The texts of a path -/

/-- The character between the texts (`NEXT`). A path that has it is refused. -/
def mark : Nat := 0x1f

def join : List (List Nat) → List Nat
  | [] => []
  | [text] => text
  | text :: next :: rest => text ++ mark :: join (next :: rest)

/-- What .NET does with them: `string.Split`. -/
def split : List Nat → List (List Nat)
  | [] => [[]]
  | c :: rest =>
    if c = mark then [] :: split rest
    else match split rest with
      | [] => [[c]]
      | text :: more => (c :: text) :: more

theorem split_of_one (text : List Nat) (plain : mark ∉ text) : split text = [text] := by
  induction text with
  | nil => rfl
  | cons c rest ih =>
    simp only [List.mem_cons, not_or] at plain
    simp [split, Ne.symm plain.1, ih plain.2]

theorem split_of_first (text rest : List Nat) (plain : mark ∉ text) : split (text ++ mark :: rest) = text :: split rest := by
  induction text with
  | nil => simp [split]
  | cons c more ih =>
    simp only [List.mem_cons, not_or] at plain
    simp [split, Ne.symm plain.1, ih plain.2]

/-- .NET has the texts FerroUI gave. -/
theorem texts_come_as_they_were_given (texts : List (List Nat)) (given : texts ≠ []) (plain : ∀ text ∈ texts, mark ∉ text) :
    split (join texts) = texts := by
  induction texts with
  | nil => exact absurd rfl given
  | cons text rest ih =>
    cases rest with
    | nil => exact split_of_one text (plain text (by simp))
    | cons next more =>
      have rest := ih (by simp) (fun t m => plain t (List.mem_cons_of_mem _ m))
      simp only [join]
      rw [split_of_first text _ (plain text (by simp)), rest]

inductive Word where
  | kind (number : Nat)
  | index
  | count (number : Nat)
  | text (characters : List Nat)
  deriving DecidableEq, Repr

/-- A node of a path: of a kind with a fixed number of texts, or an index, which has as many as it says. -/
inductive Node where
  | fixed (kind : Nat) (texts : List Word)
  | index (arguments : List Word)

def write : Node → List Word
  | .fixed kind texts => .kind kind :: texts
  | .index arguments => .index :: .count arguments.length :: arguments

/-- `NodeOf`, until there is no text left: `arity` says how many texts a kind has (`path_nodes`). -/
def read (arity : Nat → Nat) : Nat → List Word → Option (List Node)
  | _, [] => some []
  | n + 1, .kind kind :: rest => (read arity n (rest.drop (arity kind))).map (.fixed kind (rest.take (arity kind)) :: ·)
  | n + 1, .index :: .count number :: rest => (read arity n (rest.drop number)).map (.index (rest.take number) :: ·)
  | _, _ => none

/-- .NET makes the nodes FerroUI read, whatever the texts of an index are: also one that is the name of a kind. -/
theorem nodes_are_read_back (arity : Nat → Nat) (nodes : List Node)
    (right : ∀ node ∈ nodes, ∀ kind texts, node = .fixed kind texts → texts.length = arity kind) :
    read arity nodes.length (nodes.flatMap write) = some nodes := by
  induction nodes with
  | nil => simp [read]
  | cons node rest ih =>
    have others := ih (fun n m => right n (List.mem_cons_of_mem _ m))
    cases node with
    | fixed kind texts =>
      have length := right _ (by simp) kind texts rfl
      simp only [List.flatMap_cons, write, List.cons_append, List.length_cons, read]
      rw [List.drop_left' length, List.take_left' length, others]
      rfl
    | index arguments =>
      simp only [List.flatMap_cons, write, List.cons_append, List.length_cons, read]
      rw [List.drop_left' rfl, List.take_left' rfl, others]
      rfl

end FerroLean.Bindings.Avalonia.Followed
