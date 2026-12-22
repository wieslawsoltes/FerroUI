/-!
  # FerroLean.Bindings.Avalonia.SharedAnswers

  A resource .NET reads where FerroUI wrote it (`ferro_avalonia_resource_answers` in `native/src/managed_resources.rs`, `NativeResources.Find`
  in `ResourcesRuntime.cs`).

  .NET gives a key a number for the next question, and asks no more for one it remembers at that number. FerroUI has the keys at the numbers,
  each with what hosts answered for it, and writes where an answer is into a memory both sides read: with the element, the number and
  the version. .NET takes the answer from there when all three are those of its question.

  An answer is in a box of its own, which more answers do not move: the model has the place in the list for its address. The
  version is another one whenever a resource changes, and whenever an answer goes that the memory may name: the key gives its
  number to another one, or drops its answers. For every history of questions, with any numbers and any places in the memory, and
  of changes, .NET reads what the elements answer at that time.
-/

namespace FerroLean.Bindings.Avalonia.SharedAnswers

variable {K O A : Type} [DecidableEq K] [DecidableEq O]

/-- A key with a number, and what was answered for it. -/
structure Known (K O A : Type) where
  key : K
  answers : List (O × A) := []
  isShared : Bool := false

/-- What a place in the memory names: the answer of an element for a number, in the list of that. -/
structure Cell (O : Type) where
  version : Nat
  object : O
  number : Nat
  index : Nat

structure State (K O A : Type) where
  /-- What the elements answer now. -/
  tells : O → K → A
  version : Nat := 0
  known : Nat → Option (Known K O A) := fun _ => none
  cells : Nat → Option (Cell O) := fun _ => none
  /-- The keys .NET remembers at their numbers. -/
  names : Nat → Option K := fun _ => none

def put {V : Type} (all : Nat → Option V) (at' : Nat) (value : Option V) : Nat → Option V := fun n => if n = at' then value else all n

/-- One more where an answer goes that the memory may name. -/
def after (version : Nat) (known : Option (Known K O A)) : Nat := if (known.map (·.isShared)).getD false then version + 1 else version

/-- .NET gives a key a number, and remembers it there, or does not. -/
def State.name (s : State K O A) (number : Nat) (key : K) (remembers : Bool) : State K O A :=
  if s.names number = some key then s
  else
    let s := { s with names := put s.names number (if remembers then some key else none) }
    if (s.known number).map (·.key) = some key then s
    else { s with known := put s.known number (some { key }), version := after s.version (s.known number) }

/-- What .NET finds at a place of the memory. -/
def State.look (s : State K O A) (place : Nat) (object : O) (number : Nat) : Option A :=
  match s.cells place with
  | some c => if c.version = s.version ∧ c.object = object ∧ c.number = number then ((s.known number).bind (·.answers[c.index]?)).map (·.2) else none
  | none => none

/-- FerroUI asks the element, notes the answer, for which it may drop those before it, and writes where it is. -/
def State.find (s : State K O A) (place : Nat) (object : O) (number : Nat) (key : K) (drops : Bool) : State K O A :=
  let before := ((s.known number).map (·.answers)).getD []
  let version := if drops then after s.version (s.known number) else s.version
  let kept := if drops then [] else before
  { s with
    version
    known := put s.known number (some { key, answers := kept ++ [(object, s.tells object key)], isShared := true })
    cells := put s.cells place (some { version, object, number, index := kept.length }) }

inductive Act (K O A : Type) where
  /-- A question, with the number and the place both sides use for it. -/
  | ask (object : O) (key : K) (number place : Nat) (remembers drops : Bool)
  | change (tells : O → K → A)

def State.step (s : State K O A) : Act K O A → Option A × State K O A
  | .change tells => (none, { s with tells, version := s.version + 1 })
  | .ask object key number place remembers drops =>
    let s := s.name number key remembers
    match s.look place object number with
    | some answer => (some answer, s)
    | none => (some (s.tells object key), s.find place object number key drops)

def State.run (s : State K O A) : List (Act K O A) → List (Option A)
  | [] => []
  | act :: rest => (s.step act).1 :: (s.step act).2.run rest

/-- Each question asked of the element itself. -/
def direct (tells : O → K → A) : List (Act K O A) → List (Option A)
  | [] => []
  | .change tells :: rest => none :: direct tells rest
  | .ask object key .. :: rest => some (tells object key) :: direct tells rest

/-- A place of the memory that holds names an answer that is there, and is the one of now. What .NET remembers at a number is there. -/
structure Holds (s : State K O A) : Prop where
  old : ∀ p c, s.cells p = some c → c.version ≤ s.version
  now : ∀ p c, s.cells p = some c → c.version = s.version →
    ∃ r, s.known c.number = some r ∧ r.isShared = true ∧ r.answers[c.index]? = some (c.object, s.tells c.object r.key)
  named : ∀ n k, s.names n = some k → ∃ r, s.known n = some r ∧ r.key = k

omit [DecidableEq K] [DecidableEq O] in
theorem no_one_before_the_first (tells : O → K → A) : Holds ({ tells } : State K O A) :=
  ⟨by simp, by simp, by simp⟩

omit [DecidableEq K] [DecidableEq O] in
theorem never_less (version : Nat) (known : Option (Known K O A)) : version ≤ after version known := by
  unfold after; split <;> omega

omit [DecidableEq K] [DecidableEq O] in
theorem the_same_where_nothing_is_named (version : Nat) (known : Option (Known K O A)) (same : after version known = version) :
    ∀ r, known = some r → r.isShared = false := by
  intro r is
  subst is
  cases shared : r.isShared with
  | false => rfl
  | true => simp [after, shared] at same

omit [DecidableEq O] in
/-- The key has the number after that, and all holds. -/
theorem a_name_holds (s : State K O A) (number : Nat) (key : K) (remembers : Bool) (ok : Holds s) :
    Holds (s.name number key remembers) ∧ (∃ r, (s.name number key remembers).known number = some r ∧ r.key = key)
      ∧ (s.name number key remembers).tells = s.tells := by
  unfold State.name
  by_cases is : s.names number = some key
  · simp only [is, ite_true]
    exact ⟨ok, ok.named _ _ is, trivial⟩
  · simp only [is, ite_false]
    by_cases there : (s.known number).map (·.key) = some key
    · simp only [there, ite_true]
      obtain ⟨r, known, same⟩ := Option.map_eq_some_iff.mp there
      refine ⟨⟨ok.old, ok.now, ?_⟩, ⟨r, known, same⟩, trivial⟩
      intro n k named
      by_cases at' : n = number
      · subst at'
        cases remembers with
        | false => simp [put] at named
        | true => simp [put] at named; exact ⟨r, known, by rw [same, named]⟩
      · simp only [put, at', ite_false] at named
        exact ok.named n k named
    · simp only [there, ite_false]
      refine ⟨⟨?_, ?_, ?_⟩, ⟨{ key }, by simp [put], rfl⟩, trivial⟩
      · intro p c cell
        exact Nat.le_trans (ok.old p c cell) (never_less _ _)
      · intro p c cell version
        have least := ok.old p c cell
        have more := never_less s.version (s.known number)
        have same : after s.version (s.known number) = s.version := by simp only at version; omega
        obtain ⟨r, known, shared, answer⟩ := ok.now p c cell (by simp only at version; omega)
        have other : c.number ≠ number := by
          intro at'
          have none_shared := the_same_where_nothing_is_named _ _ same r (at' ▸ known)
          simp [none_shared] at shared
        exact ⟨r, by simp [put, other, known], shared, answer⟩
      · intro n k named
        by_cases at' : n = number
        · subst at'
          cases remembers with
          | false => simp [put] at named
          | true => simp [put] at named; exact ⟨{ key }, by simp [put], named⟩
        · simp only [put, at', ite_false] at named ⊢
          exact ok.named n k named

omit [DecidableEq K] in
/-- What .NET finds in the memory is what the element answers. -/
theorem what_is_found_is_the_answer (s : State K O A) (place : Nat) (object : O) (number : Nat) (key : K) (answer : A) (ok : Holds s)
    (named : ∃ r, s.known number = some r ∧ r.key = key) (found : s.look place object number = some answer) : answer = s.tells object key := by
  unfold State.look at found
  cases cell : s.cells place with
  | none => simp [cell] at found
  | some c =>
    simp only [cell] at found
    by_cases is : c.version = s.version ∧ c.object = object ∧ c.number = number
    · obtain ⟨version, objects, numbers⟩ := is
      obtain ⟨r, known, _, there⟩ := ok.now place c cell version
      obtain ⟨r', known', same⟩ := named
      subst objects numbers
      rw [known] at known'
      cases known'
      simp only [version, and_self, ite_true, known, Option.bind_some, there, Option.map_some, Option.some.injEq] at found
      rw [← found, same]
    · simp [is] at found

omit [DecidableEq K] [DecidableEq O] in
theorem an_answer_holds (s : State K O A) (place : Nat) (object : O) (number : Nat) (key : K) (drops : Bool) (ok : Holds s)
    (named : ∃ r, s.known number = some r ∧ r.key = key) : Holds (s.find place object number key drops) := by
  obtain ⟨own, known, same⟩ := named
  have more : s.version ≤ (s.find place object number key drops).version := by
    unfold State.find; cases drops <;> simp [never_less]
  refine ⟨?_, ?_, ?_⟩
  · intro p c cell
    by_cases at' : p = place
    · simp only [State.find, put, at', ite_true, Option.some.injEq] at cell
      subst cell
      exact Nat.le_refl _
    · simp only [State.find, put, at', ite_false] at cell
      exact Nat.le_trans (ok.old p c cell) more
  · intro p c cell version
    by_cases at' : p = place
    · simp only [State.find, put, at', ite_true, Option.some.injEq] at cell
      subst cell
      exact ⟨{ key, answers := (if drops then [] else ((s.known number).map (·.answers)).getD []) ++ [(object, s.tells object key)], isShared := true },
        by simp [State.find, put], rfl, by simp [State.find]⟩
    · simp only [State.find, put, at', ite_false] at cell
      have least := ok.old p c cell
      obtain ⟨r, known', shared, answer⟩ := ok.now p c cell (by omega)
      by_cases numbers : c.number = number
      · have own_is : own = r := by rw [numbers, known] at known'; exact Option.some.inj known'
        subst own_is
        cases drops with
        | true =>
          have same' : after s.version (s.known number) = s.version := by
            have : (s.find place object number key true).version = after s.version (s.known number) := by simp [State.find]
            omega
          have not_shared := the_same_where_nothing_is_named _ _ same' own known
          simp [not_shared] at shared
        | false =>
          have room := (List.getElem?_eq_some_iff.mp answer).1
          refine ⟨{ key, answers := own.answers ++ [(object, s.tells object key)], isShared := true }, by simp [State.find, put, numbers, known], rfl, ?_⟩
          simp only [State.find]
          rw [List.getElem?_append_left room, answer, same]
      · exact ⟨r, by simp only [State.find, put, numbers, ite_false, known'], shared, answer⟩
  · intro n k names
    simp only [State.find] at names
    obtain ⟨r, there, is⟩ := ok.named n k names
    by_cases at' : n = number
    · subst at'
      rw [known] at there
      cases there
      exact ⟨{ key, answers := (if drops then [] else ((s.known n).map (·.answers)).getD []) ++ [(object, s.tells object key)], isShared := true },
        by simp [State.find, put], by rw [← same, is]⟩
    · exact ⟨r, by simp only [State.find, put, at', ite_false, there], is⟩

theorem each_question_has_its_answer (acts : List (Act K O A)) (s : State K O A) (ok : Holds s) : s.run acts = direct s.tells acts := by
  induction acts generalizing s with
  | nil => rfl
  | cons act rest ih =>
    cases act with
    | change tells =>
      have after' : Holds { s with tells, version := s.version + 1 } :=
        ⟨fun p c cell => Nat.le_succ_of_le (ok.old p c cell),
          fun p c cell version => absurd (ok.old p c cell) (by simp only at version; omega), ok.named⟩
      simp only [State.run, State.step, direct, ih _ after']
    | ask object key number place remembers drops =>
      obtain ⟨holds, named, tells⟩ := a_name_holds s number key remembers ok
      simp only [State.run, State.step, direct]
      cases found : (s.name number key remembers).look place object number with
      | some answer =>
        simp only [ih _ holds, tells, what_is_found_is_the_answer _ _ _ _ key _ holds named found]
      | none =>
        have next := an_answer_holds _ place object number key drops holds named
        have same : ((s.name number key remembers).find place object number key drops).tells = s.tells := by simp [State.find, tells]
        simp only [ih _ next, same, tells]

/-- With any numbers for the keys and any places for the answers, .NET reads what the elements answer at that time. -/
theorem what_is_read_is_what_is_answered (tells : O → K → A) (acts : List (Act K O A)) :
    ({ tells } : State K O A).run acts = direct tells acts :=
  each_question_has_its_answer acts _ (no_one_before_the_first tells)

/-- The version is needed: a key that gave its number to another one would answer for it. -/
theorem without_the_version_another_key_answers :
    let s : State Nat Nat Nat := { tells := fun _ key => key }
    let s := (s.name 0 7 true).find 0 1 0 7 false
    let other := { (s.name 0 8 true) with version := s.version, known := put s.known 0 (some { key := 8, answers := [(1, 7)] }) }
    other.look 0 1 0 = some 7 ∧ other.tells 1 8 = 8 := by decide

end FerroLean.Bindings.Avalonia.SharedAnswers
