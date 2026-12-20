import FerroLean.Src.FerroUIBase.StyleCases
import FerroLean.Src.FerroUIBase.StyleHandlers

/-!
  # FerroLean.Src.FerroUIBase.StyleHandlerCases

  Vectors with handlers, in the form of `StyleVectors` with one more line: `when 1 p v <event>` has the event happen at
  element 1 when its property `p` is told to have the value `v`, once.
-/

namespace FerroLean.Src.FerroUIBase.StyleHandlerCases
open FerroLean.Src.FerroUIBase.StyleVectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleHandlers
open FerroLean.Src.FerroUIBase.StyleCases (Chance outOf pick some_)

def text : Event → String
  | .enter => "enter 1" | .addClass c => s!"class+ 1 {c}" | .removeClass c => s!"class- 1 {c}"
  | .set p v => s!"set 1 {p} {v}" | .current p v => s!"current 1 {p} {v}" | .clear p => s!"clear 1 {p}"

def stateOf (s : State) : String := words (properties.map (fun p => let (v, k, c) := s.value p; s!"{v} {k} {bit c}"))

def caseText (name : String) (rules : List Rule) (handlers : List Handler) (events : List Event) : String :=
  let styles := rules.zipIdx.map (fun (r, i) => words ["styles", "0", docText
    (.style (i + 1) (some (.node .any (some (0, false)) none r.asks)) (r.setters.map (fun (p, v) => (p, .plain v))) .done .done)])
  let (_, lines) := events.foldl (fun (s, lines) e =>
    let after := act handlers.length { s with changes := [] } e
    (after, lines ++ [words [">", text e]] ++ (if stateOf after = stateOf s then [] else [words ["=", "1", stateOf after]]) ++
      (if after.changes.isEmpty then [] else [words ("!" :: "1" :: after.changes.map (fun (p, v) => s!"{p} {v}"))]))) (start rules handlers, [])
  String.intercalate "\n" ([s!"case {name}", "element 0 5 - - - - 0", "element 1 0 - 0 - - 0"] ++ styles ++
    handlers.map (fun h => words ["when", "1", toString h.property, toString h.value, text h.event]) ++ lines ++ ["end"])

def named : List (String × List Rule × List Handler × List Event) := [
  ("a-style-that-a-handler-turned-off-gives-nothing-more", [⟨[0], [(0, 5), (1, 6)]⟩], [⟨0, 5, .removeClass 0⟩], [.enter, .addClass 0, .addClass 1]),
  ("a-handler-turns-on-a-stronger-style", [⟨[0], [(0, 5), (1, 6)]⟩, ⟨[1], [(1, 7), (2, 8)]⟩], [⟨0, 5, .addClass 1⟩], [.enter, .addClass 0, .removeClass 0]),
  ("a-handler-sets-what-was-not-told-yet", [⟨[0], [(0, 5), (1, 6)]⟩], [⟨0, 5, .set 1 9⟩], [.enter, .addClass 0, .clear 1]),
  ("a-handler-hears-that-a-value-ends", [⟨[0], [(0, 5), (1, 6)]⟩], [⟨1, 101, .addClass 0⟩], [.enter, .addClass 0, .removeClass 0]),
  ("a-handler-of-the-first-styling", [⟨[], [(0, 5), (1, 6)]⟩, ⟨[0], [(1, 7)]⟩], [⟨0, 5, .addClass 0⟩], [.enter, .removeClass 0]),
  ("a-handler-writes-the-value-it-hears", [⟨[0], [(0, 5), (1, 6)]⟩], [⟨0, 5, .current 0 9⟩], [.enter, .addClass 0, .removeClass 0, .clear 0])]

def event (first : Bool) : Chance Event := do
  let p ← StyleCases.below 3; let c ← StyleCases.below 3; let v := (← StyleCases.below 5 : Nat)
  match ← StyleCases.below (if first then 12 else 9) with
  | 0 | 1 | 2 => return .addClass c
  | 3 | 4 => return .removeClass c
  | 5 => return .set p v
  | 6 => return .current p v
  | 7 => return .clear p
  | 8 => return .addClass c
  | _ => return if ← outOf 60 then .addClass c else .removeClass c

def rule : Chance Rule := do
  let asks ← if ← outOf 25 then pure [] else some_ 2 3
  let setters ← (← some_ 3 3).mapM (fun p => do
    let v : Int := (← StyleCases.below 5 : Nat)
    return (p, v))
  return ⟨asks, setters⟩

/-- A case by its number: `handlers` is how many there are at most. -/
def chance (handlers : Nat) (seed : Nat) : String := StateT.run' (m := Id) (do
  let mut rules : List Rule := []
  for _ in [0:2 + (← StyleCases.below 4)] do rules := rules ++ [← rule]
  let mut heard : List Handler := []
  for _ in [0:← StyleCases.below (handlers + 1)] do
    let p ← StyleCases.below 3; let v ← StyleCases.below 5
    heard := heard ++ [⟨p, if ← outOf 20 then default_ p else v, ← event false⟩]
  let mut events : List Event := [.enter]
  for _ in [0:12] do events := events ++ [← event true]
  return caseText s!"handlers-{seed}" rules heard events) (seed * 6151 + 29)

def vectors (first count handlers : Nat) : String :=
  String.intercalate "\n" ((if first = 0 then named.map (fun (n, r, h, e) => caseText n r h e) else []) ++
    (List.range count).map (fun i => chance handlers (first + i))) ++ "\n"

theorem cases_have_their_own_names : (named.map (·.1)).Nodup := by decide

end FerroLean.Src.FerroUIBase.StyleHandlerCases
