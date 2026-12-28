import FerroLean.Src.FerroUIBase.StyleVectors

/-!
  # FerroLean.Src.FerroUIBase.StyleCases

  The cases of the vectors: some that are named for what they show, and many that are made by chance, always the same.

  Classes of the elements: 0, 1 (derived from 0), 2 (a panel, which tells places), 3 (another one) and 5, the root. The
  root has styles and is not styled itself; element 1 is below it and holds the others.
-/

namespace FerroLean.Src.FerroUIBase.StyleCases
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore
open FerroLean.Src.FerroUIBase.StyleMachine FerroLean.Src.FerroUIBase.StyleVectors

def classes : List (Option Nat) := [none, some 0, none, none, none, none]

/-- The children of the elements, from their parents. -/
def linked (elements : List Element) : List Element := elements.zipIdx.map (fun (x, i) =>
  { x with kids := (elements.zipIdx.filter (fun (y, _) => y.parent == some i)).map (·.2), tells := x.key == 2 })

def machine (elements : List Element) (themes : List Theme) (themeOf : List (Option Nat)) (stylesOf : List (List Doc)) (sources : List (Option Int)) : Machine :=
  { base := classes, elements := linked elements, themes, themeOf, stylesOf, defaults := [100, 101, 102, 103], sources
    stores := elements.map (fun _ => {}), applied := elements.map (fun _ => []) }

/-! ## By chance -/

abbrev Chance := StateM Nat

def below (n : Nat) : Chance Nat := do
  let s := ((← get) * 1103515245 + 12345) % 2147483648
  set s
  return s / 65536 % (max n 1)
def outOf (percent : Nat) : Chance Bool := do return (← below 100) < percent
def pick {α : Type} (first : α) (l : List α) : Chance α := do return l.getD (← below l.length) first
def some_ (n limit : Nat) : Chance (List Nat) := do
  let mut l := []
  for _ in [0:n] do
    let x ← below limit
    if !l.contains x then l := l ++ [x]
  return l

/-- A part of a selector that stands for one element, behind `before`. -/
def simple (before : Selector) (more : Nat) : Chance Selector := do
  let type ← if ← outOf 65 then do pure (some (← below 4, ← outOf 50)) else pure none
  let name ← if ← outOf 12 then do pure (some (← below 3)) else pure none
  let more_ ← below 3
  let cs ← some_ (if type.isNone && name.isNone then 1 else more_) 4
  let mut s : Selector := .node before type name cs
  if ← outOf 10 then s := .prop s 3 (← below 3)
  if ← outOf 14 then s := .nth s (← pick 0 [0, 1, 2, 3, -1, -2]) (← pick 0 [0, 1, 2, -1, 3]) (← outOf 40)
  if more > 0 then if ← outOf 14 then
    s := .not s (.node .any (some (← below 4, ← outOf 50)) none (← some_ 1 4))
  return s

def behind (before : Selector) (parts : Nat) : Chance Selector := do
  let mut s := before
  for _ in [0:parts] do
    s ← simple (← pick (.child s) [.child s, .descendant s, .descendant s, .template s]) 1
  return s

def selector : Chance Selector := do
  let one ← behind (← simple .any 1) (← pick 0 [0, 0, 1, 1, 2])
  if ← outOf 15 then return .or one (← behind (← simple .any 1) (← below 2)) else return one

/-- A selector of a nested style: it begins with `^`. One directly in a theme goes to the parts of a template or nowhere. -/
def nested (inTheme : Bool) : Chance Selector := do
  let start : Selector := .node .nesting none none (← some_ 1 4)
  let start ← if ← outOf 30 then pure .nesting else pure start
  if inTheme then
    if ← outOf 45 then behind (← simple (.template start) 0) 0 else
      if start matches .nesting then return .node .nesting none none [← below 4] else return start
  else behind start (← pick 1 [0, 1, 1])

def setters (n : Nat) : Chance Setters := do
  (← some_ n 3).mapM (fun p => do
    let v := (← below 900 : Nat)
    let kind ← below 100; let source ← below 2
    return (p, if kind < 12 then Value.bound source else if kind < 24 then .made v else .plain v))

def query : Nat → Chance Query
  | 0 => do
    let op ← below 5; let v ← pick 0 [100, 200, 300]
    return if ← outOf 50 then .width op v else .height op v
  | n + 1 => do
    if ← outOf 60 then query n else if ← outOf 50 then return .and (← query n) (← query n) else return .or (← query n) (← query n)

/-- A style with some nested in it. Ids go up in the order of the document. -/
def style (depth : Nat) (theme : Bool) (inner : Bool) : Chance (Nat → Doc × Nat) := do
  let sel ← if inner then nested theme else selector
  let has ← setters (1 + (← below 3))
  let count ← if depth = 0 then pure 0 else pick 0 [0, 0, 1, 2]
  match depth with
  | 0 => return fun id => (.style id (some sel) has .done .done, id + 1)
  | d + 1 =>
    let mut kids : List (Nat → Doc × Nat) := []
    for _ in [0:count] do kids := kids ++ [← style d false true]
    let inside := kids
    return fun id =>
      let (docs, next) := inside.foldl (fun (l, id) k => let (d, n) := k id; (l ++ [d], n)) (([] : List Doc), id + 1)
      (.style id (some sel) has (docs.foldr Doc.then .done) .done, next)

def theme (id : Nat) (basedOn : Option Nat) : Chance Theme := do
  let mut docs : List Doc := []
  let mut next := id * 100 + 1
  for _ in [0:← below 4] do
    let (d, n) := (← style 1 true true) next
    if ← outOf 25 then
      docs := docs ++ [.query n (← query 1) (← if ← outOf 30 then pure (some 0) else pure none) [] d .done]
      next := n + 1
    else
      docs := docs ++ [d]
      next := n
  return { id, target := ← pick 0 [0, 0, 1, 3], basedOn, setters := ← setters 3, nested := docs.foldr Doc.then .done }

/-- A tree of eight at most, of which one may come later. -/
def tree : Chance (List Element) := do
  let mut l : List Element := [{ key := 5 }, { key := ← pick 2 [0, 2, 2, 3], parent := some 0 }]
  for i in [2:5 + (← below 3)] do
    let parent := 1 + (← below (i - 1))
    let templated ← if ← outOf 25 then pure (some parent) else pure none
    let named ← outOf 20; let called ← below 3
    let name := if named then some called else none
    l := l ++ [{ key := ← below 4, parent := some parent, templated, classes := ← some_ 2 4, name }]
  let w ← pick 0 [100, 200, 300]; let h ← pick 0 [100, 200, 300]
  let at_ ← below 3
  let box : Option Box := if ← outOf 45 then some ⟨if at_ = 0 then some 0 else none, at_ != 1, at_ != 2, w, h⟩ else none
  return l.modify 1 ({ · with box })

def event (elements docs : Nat) (hosts : List Nat) (newStyle : Nat → Doc) (round : Nat) : Chance Event := do
  let e := 1 + (← below (elements - 1))
  let p ← below 3; let c ← below 4; let v := (← below 900 : Nat)
  match ← below 20 with
  | 0 | 1 | 2 | 3 | 4 => return .addClass e c
  | 5 | 6 | 7 | 8 => return .removeClass e c
  | 9 | 10 => return .set e p v
  | 11 => return .clear e p
  | 12 | 13 => return .current e p v
  | 14 => return .set e 3 (← below 3)
  | 15 => return .size 1 (← pick 0 [100, 200, 300]) (← pick 0 [100, 200, 300])
  | 16 => return .source (← below 2) (some v)
  | 17 => return .removeStyle (← pick 0 hosts) (← below docs)
  | 18 => return .addStyle (← pick 0 hosts) (← below docs) (newStyle (9000 + 100 * round))
  | _ => return .apply 1

/-- A case by its number. -/
def chance (seed : Nat) : String := StateT.run' (m := Id) (do
  let elements ← tree
  let one ← theme 1 none; let two ← theme 2 (some 1); let three ← theme 3 (← pick none [none, some 2, some 3])
  let themes := if ← outOf 60 then [one, two, three] else []
  let themeOf ← elements.mapM (fun _ => do if themes.isEmpty || (← outOf 45) then pure none else do return some (1 + (← below 3)))
  let mut stylesOf : List (List Doc) := elements.map (fun _ => [])
  let mut id := 1000
  for _ in [0:3 + (← below 5)] do
    let host ← pick 0 [0, 0, 0, 1, 2]
    let (one, n) := (← style 2 false false) id
    let ask ← query 1; let inQuery ← outOf 10
    let d := if inQuery then .query n ask none [] one .done else one
    id := n + 1
    stylesOf := stylesOf.modify host (· ++ [d])
  let m := machine elements themes themeOf stylesOf [some 500, some 501]
  let mut events : List Event := [.enter 1]
  let mut lengths := stylesOf.map (·.length)
  -- Children of a panel may leave it, and come back to another place.
  let parentOf : Nat → Nat := fun e => ((elements.getD e { key := 0 }).parent).getD 0
  let movable := (List.range elements.length).filter (fun e => e > 1 && (elements.getD (parentOf e) { key := 0 }).key == 2)
  let mut out : Option Nat := none
  for round in [0:14] do
    if !movable.isEmpty then if ← outOf 12 then
      match out with
      | none =>
        let e ← pick 0 movable
        events := events ++ [.leave e]; out := some e
      | some e =>
        let others := (movable.filter (fun x => x != e && parentOf x == parentOf e)).length
        events := events ++ [.insert (parentOf e) (← below (others + 1)) e]; out := none
    let new ← style 1 false false
    let e ← event elements.length 4 [0, 0, 1, 2] (fun id => (new id).1) round
    match e with
    | .removeStyle h i => if i < lengths.getD h 0 then
        events := events ++ [e, .apply 1]
        lengths := lengths.modify h (· - 1)
    | .addStyle h i d =>
        events := events ++ [.addStyle h (min i (lengths.getD h 0)) d] ++ (if ← outOf 70 then [.apply 1] else [])
        lengths := lengths.modify h (· + 1)
    | .size .. => if (elements.getD 1 default).box.isSome then events := events ++ [e]
    | _ => events := events ++ [e]
  return caseText s!"chance-{seed}" m events) (seed * 7919 + 17)

theorem chance_is_always_the_same : ((below 100).run 17 : Nat × Nat).1 = 7 := by decide

/-! ## Named -/

def node (type : Nat) (cs : List Nat) : Selector := .node .any (some (type, false)) none cs
def rule (id : Nat) (s : Selector) (setters : Setters) : Doc := .style id (some s) setters .done .done
/-- A panel with two children of class 0, and styles at the root. -/
def pair (styles : List Doc) (themes : List Theme := []) (theme : Option Nat := none) (source : Option Int := some 500) : Machine :=
  machine [{ key := 5 }, { key := 2, parent := some 0 }, { key := 0, parent := some 1 }, { key := 1, parent := some 1 }]
    themes [none, none, theme, theme] [styles, [], [], []] [source, some 501]

def named : List (String × Machine × List Event) := [
  ("a-current-value-stays-while-its-style-is-off", pair [rule 1 (node 0 [0]) [(0, .plain 5)]],
    [.enter 1, .addClass 2 0, .current 2 0 7, .removeClass 2 0, .addClass 2 0, .clear 2 0]),
  ("a-weaker-style-takes-a-current-value-over-when-all-is-looked-at",
    pair [rule 1 (node 0 []) [(0, .plain 4)], rule 2 (node 0 []) [(0, .plain 5)], rule 3 (node 0 [1]) [(1, .plain 6), (2, .plain 7)], rule 4 (node 0 [2]) [(1, .plain 8)]],
    [.enter 1, .current 2 0 9, .addClass 2 2, .addClass 2 1, .removeClass 2 1]),
  ("two-rules-that-turn-look-twice-at-a-current-value",
    pair [rule 1 (node 0 []) [(0, .plain 4)], rule 2 (node 0 []) [(0, .plain 5)], rule 3 (node 0 [1]) [(1, .plain 6), (2, .plain 7)], rule 4 (node 0 [1]) [(1, .plain 8), (2, .plain 9)]],
    [.enter 1, .current 2 0 9, .addClass 2 1, .current 2 0 10, .removeClass 2 1]),
  ("a-current-value-is-told-where-its-giver-stands",
    pair [rule 1 (node 0 [1]) [(1, .plain 6), (2, .plain 7)], rule 2 (node 0 [0]) [(0, .plain 4)], rule 3 (node 0 [0]) [(0, .plain 5)]],
    [.enter 1, .addClass 2 0, .current 2 0 9, .addClass 2 1, .current 2 0 10, .removeClass 2 1]),
  ("a-current-value-over-nothing-goes-with-the-first-style", pair [rule 1 (node 0 [0]) [(0, .plain 5)]],
    [.enter 1, .current 2 0 7, .addClass 2 0, .removeClass 2 0]),
  ("a-made-value-is-another-one-after-the-styles-were-taken-off", pair [rule 1 (node 0 []) [(0, .plain 5), (1, .made 6), (2, .bound 0)]],
    [.enter 1, .current 2 0 7, .current 2 1 8, .current 2 2 9, .addStyle 0 0 (rule 2 (node 3 []) [(0, .plain 1)]), .apply 1]),
  ("a-binding-without-a-value-lets-the-weaker-one-through", pair [rule 1 (node 0 []) [(0, .plain 5)], rule 2 (node 0 []) [(0, .bound 0)]] (source := none),
    [.enter 1, .source 0 (some 8), .source 0 (some 9), .set 2 0 1, .source 0 (some 10), .clear 2 0]),
  ("a-class-asked-for-twice-is-never-there", pair [rule 1 (node 0 [0, 0]) [(0, .plain 5)], rule 2 (node 0 [0, 1]) [(1, .plain 6)]],
    [.enter 1, .addClass 2 0, .addClass 2 1, .removeClass 2 0]),
  ("a-selector-without-conditions-is-a-style-and-not-a-trigger",
    pair [rule 1 (.not (node 0 []) (node 1 [])) [(0, .plain 5)], rule 2 (.not (node 0 []) (node 0 [1])) [(0, .plain 6)], rule 3 (node 0 []) [(0, .plain 7)]],
    [.enter 1, .addClass 2 1, .removeClass 2 1]),
  ("one-branch-that-is-always-there-makes-an-or-a-style", pair [rule 1 (.or (node 0 [0]) (node 1 [])) [(0, .plain 5)], rule 2 (node 0 []) [(0, .plain 6)]],
    [.enter 1, .addClass 2 0, .addClass 3 0]),
  ("a-value-a-style-gives-turns-another-style",
    pair [rule 1 (node 2 [0]) [(0, .plain 5)], rule 2 (.node (.child (.prop (node 2 []) 0 5)) (some (0, false)) none []) [(1, .plain 6)]],
    [.enter 1, .addClass 1 0, .set 1 0 4, .clear 1 0, .removeClass 1 0]),
  ("a-style-inserted-before-another-loses-to-it", pair [rule 2 (node 0 []) [(0, .plain 5)]],
    [.enter 1, .addStyle 0 0 (rule 1 (node 0 []) [(0, .plain 4), (1, .plain 3)]), .apply 1, .removeStyle 0 1, .removeStyle 0 0]),
  ("a-theme-based-on-itself-is-taken-once",
    pair [] [{ id := 1, target := 0, basedOn := some 2, setters := [(0, .plain 4), (1, .plain 5)] }, { id := 2, target := 0, basedOn := some 1, setters := [(0, .plain 6), (2, .plain 7)] }] (some 1),
    [.enter 1, .theme 2 (some 2), .apply 1, .theme 2 none, .apply 1]),
  -- The two where upstream has the second element get the frame of the first, which is always on.
  ("a-style-below-an-or-keeps-its-condition",
    pair [.style 1 (some (.or (node 0 [0]) (.node .any (some (0, true)) none []))) [(0, .plain 5)] (.style 2 (some .nesting) [(1, .plain 6)] .done .done) .done],
    [.enter 1, .addClass 3 0, .removeClass 3 0]),
  ("a-style-with-a-not-keeps-its-condition", pair [rule 1 (.not (node 0 []) (.node .any (some (1, true)) none [0])) [(0, .plain 5)]],
    [.enter 1, .addClass 3 0]),
  ("places-among-the-children", pair [rule 1 (.nth (node 0 []) 2 1 false) [(0, .plain 5)], rule 2 (.nth (node 0 []) 0 1 true) [(1, .plain 6)], rule 3 (.nth (node 0 []) (-1) 2 false) [(2, .plain 7)]],
    [.enter 1, .leave 2, .insert 1 1 2, .leave 3, .insert 1 0 3])]

/-- All that is written to the file: the named cases and so many by chance. -/
def vectors (first count : Nat) : String :=
  String.intercalate "\n" ((if first = 0 then named.map (fun (n, m, e) => caseText n m e) else []) ++ (List.range count).map (fun i => chance (first + i))) ++ "\n"

theorem cases_have_their_own_names : (named.map (·.1)).Nodup := by decide

end FerroLean.Src.FerroUIBase.StyleCases
