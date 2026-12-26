import FerroLean.Src.FerroUIBase.StyleCases
import FerroLean.Src.FerroUIBase.StyleHandlers

/-!
  # FerroLean.Src.FerroUIBase.StyleHandlerCases

  Vectors with handlers, in the form of `StyleVectors` with one more line: `when 2 p v <event>` has the event happen when
  the property `p` of element 2 is told to have the value `v`, once. The element is in a panel, whose classes some of the
  styles ask for.
-/

namespace FerroLean.Src.FerroUIBase.StyleHandlerCases
open FerroLean.Src.FerroUIBase.StyleVectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleHandlers
open FerroLean.Src.FerroUIBase.StyleCases (Chance outOf pick some_)

/-- The frames are ordered by their priority, the styles as they were written: the place of a frame's style in its list. -/
def written (rules : List Rule) (i : Nat) : Nat :=
  (((rules.zipIdx.filter (·.1.asks.isEmpty)) ++ rules.zipIdx.filter (!·.1.asks.isEmpty)).map (·.2)).getD i 0

def ruleText (id : Nat) (r : Rule) : String := docText
  (.style id (some (if r.ofParent then .node (.child (.node .any (some (2, true)) none r.asks)) (some (0, false)) none [] else .node .any (some (0, false)) none r.asks)) (r.setters.map (fun (p, v) => (p, .plain v))) .done .done)

def text (rules : List Rule) : Event → String
  | .enter => "enter 1" | .addClass c => s!"class+ 2 {c}" | .removeClass c => s!"class- 2 {c}"
  | .addParentClass c => s!"class+ 1 {c}" | .removeParentClass c => s!"class- 1 {c}" | .removeRule i => s!"style- 0 {written rules i}"
  | .addRule r => words ["style+", "0", "0", ruleText 100 r] | .apply => "apply 1"
  | .set p v => s!"set 2 {p} {v}" | .current p v => s!"current 2 {p} {v}" | .clear p => s!"clear 2 {p}"

def stateOf (s : State) : String := words (properties.map (fun p => let (v, k, c) := s.value p; s!"{v} {k} {bit c}"))

def caseText (name : String) (rules : List Rule) (handlers : List Handler) (events : List Event) : String :=
  let styles := rules.zipIdx.map (fun (r, i) => words ["styles", "0", ruleText (i + 1) r])
  let (_, lines) := events.foldl (fun (s, lines) e =>
    let after := act handlers.length { s with changes := [] } e
    (after, lines ++ [words [">", text rules e]] ++ (if stateOf after = stateOf s then [] else [words ["=", "2", stateOf after]]) ++
      (if after.changes.isEmpty then [] else [words ("!" :: "2" :: after.changes.map (fun (p, v) => s!"{p} {v}"))]))) (start rules handlers, [])
  String.intercalate "\n" ([s!"case {name}", "element 0 5 - - - - 0", "element 1 2 - 0 - - 0", "element 2 0 - 1 - - 0"] ++ styles ++
    handlers.map (fun h => words ["when", "2", toString h.property, toString h.value, text rules h.event]) ++ lines ++ ["end"])

def named : List (String × List Rule × List Handler × List Event) := [
  ("a-style-that-a-handler-turned-off-gives-nothing-more", [{ asks := [0], setters := [(0, 5), (1, 6)] }], [⟨0, 5, .removeClass 0⟩], [.enter, .addClass 0, .addClass 1]),
  ("a-handler-turns-on-a-stronger-style", [{ asks := [0], setters := [(0, 5), (1, 6)] }, { asks := [1], setters := [(1, 7), (2, 8)] }], [⟨0, 5, .addClass 1⟩], [.enter, .addClass 0, .removeClass 0]),
  ("a-handler-sets-what-was-not-told-yet", [{ asks := [0], setters := [(0, 5), (1, 6)] }], [⟨0, 5, .set 1 9⟩], [.enter, .addClass 0, .clear 1]),
  ("a-handler-hears-that-a-value-ends", [{ asks := [0], setters := [(0, 5), (1, 6)] }], [⟨1, 101, .addClass 0⟩], [.enter, .addClass 0, .removeClass 0]),
  ("a-handler-of-the-first-styling", [{ asks := [], setters := [(0, 5), (1, 6)] }, { asks := [0], setters := [(1, 7)] }], [⟨0, 5, .addClass 0⟩], [.enter, .removeClass 0]),
  ("a-handler-writes-the-value-it-hears", [{ asks := [0], setters := [(0, 5), (1, 6)] }], [⟨0, 5, .current 0 9⟩], [.enter, .addClass 0, .removeClass 0, .clear 0]),
  ("a-value-that-a-handler-began-stays", [{ asks := [0], setters := [(0, 5)] }], [⟨0, 5, .removeClass 0⟩, ⟨0, 100, .addClass 0⟩], [.enter, .addClass 0]),
  ("what-was-seen-and-never-told-goes-too", [{ asks := [0, 2], setters := [(0, 2), (1, 2)] }, { asks := [0], setters := [(2, 3), (1, 0)] }], [⟨0, 2, .removeClass 2⟩],
    [.enter, .addClass 2, .addClass 0]),
  ("a-handler-removes-the-style-that-gives", [{ asks := [0], setters := [(0, 5), (1, 6)] }, { asks := [], setters := [(1, 3)] }], [⟨0, 5, .removeRule 1⟩], [.enter, .addClass 0]),
  ("a-handler-removes-a-weaker-style", [{ asks := [], setters := [(2, 3)] }, { asks := [0], setters := [(0, 5), (1, 6)] }], [⟨0, 5, .removeRule 0⟩], [.enter, .addClass 0]),
  ("a-handler-adds-a-style", [{ asks := [0], setters := [(0, 5), (1, 6)] }, { asks := [], setters := [(1, 3)] }], [⟨0, 5, .addRule { asks := [], setters := [(1, 4), (2, 8)] }⟩], [.enter, .addClass 0, .apply]),
  ("a-handler-changes-the-parent", [{ asks := [0], setters := [(0, 5), (1, 6)] }, { asks := [1], setters := [(1, 7), (2, 8)], ofParent := true }], [⟨0, 5, .addParentClass 1⟩, ⟨0, 100, .removeParentClass 1⟩],
    [.enter, .addClass 0, .removeClass 0])]

def rule : Chance Rule := do
  let asks ← if ← outOf 25 then pure [] else some_ 2 3
  let setters ← (← some_ 3 3).mapM (fun p => do
    let v : Int := (← StyleCases.below 5 : Nat)
    return (p, v))
  return { asks, setters, ofParent := !asks.isEmpty && (← outOf 25) }

def event (first : Bool) : Chance Event := do
  let p ← StyleCases.below 3; let c ← StyleCases.below 3; let v := (← StyleCases.below 5 : Nat)
  match ← StyleCases.below (if first then 13 else 10) with
  | 0 | 1 | 2 => return .addClass c
  | 3 | 4 => return .removeClass c
  | 5 => return .set p v
  | 6 => return .current p v
  | 7 => return .clear p
  | 8 => return .addParentClass c
  | 9 => return .removeParentClass c
  | _ => return if ← outOf 60 then .addClass c else .removeClass c

/-- A case by its number: `handlers` is how many there are at most. -/
def chance (handlers : Nat) (seed : Nat) : String := StateT.run' (m := Id) (do
  let mut rules : List Rule := []
  for _ in [0:2 + (← StyleCases.below 4)] do rules := rules ++ [← rule]
  let mut heard : List Handler := []
  for _ in [0:← StyleCases.below (handlers + 1)] do
    let p ← StyleCases.below 3; let v ← StyleCases.below 5
    heard := heard ++ [⟨p, if ← outOf 20 then default_ p else v, ← event false⟩]
  -- One style at most goes or comes, for its place in the list is written down.
  let goes ← outOf 35
  if handlers > 0 && goes then
    let p ← StyleCases.below 3; let v ← StyleCases.below 5
    let place ← StyleCases.below rules.length; let other ← rule; let removes ← outOf 50
    heard := heard ++ [⟨p, v, if removes then .removeRule place else .addRule other⟩]
  let mut events : List Event := [.enter]
  for _ in [0:12] do events := events ++ [← event true] ++ (if ← outOf 15 then [.apply] else [])
  return caseText s!"handlers-{seed}" rules heard events) (seed * 6151 + 29)

def vectors (first count handlers : Nat) : String :=
  String.intercalate "\n" ((if first = 0 then named.map (fun (n, r, h, e) => caseText n r h e) else []) ++
    (List.range count).map (fun i => chance handlers (first + i))) ++ "\n"

theorem cases_have_their_own_names : (named.map (·.1)).Nodup := by decide

end FerroLean.Src.FerroUIBase.StyleHandlerCases
