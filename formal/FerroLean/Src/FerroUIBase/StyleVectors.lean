import FerroLean.Src.FerroUIBase.StyleMachine

/-!
  # FerroLean.Src.FerroUIBase.StyleVectors

  Writes trees, styles and what happens to them with the values the specification gives, as `formal/style_vectors.txt`
  has them and `src/FerroUI.Base/styling/spec_tests.rs` replays them. `StyleCases` makes the cases.

  A word is a number, a sign or a letter; a tree of words is written from the front. `-` is none. After each event come
  the elements that are different now (`=`: value, priority and whether it is a current value for each property), and what
  was told at each (`!`).
-/

namespace FerroLean.Src.FerroUIBase.StyleVectors
open FerroLean.Src.FerroUIBase.StyleSelectors FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleStore
open FerroLean.Src.FerroUIBase.StyleMachine

def words (l : List String) : String := String.intercalate " " l
def opt (x : Option Nat) : String := match x with | some n => toString n | none => "-"
def bit (b : Bool) : String := if b then "1" else "0"

def selectorText : Selector → String
  | .any => "."
  | .node b t n cs => words ["N", match t with | some (t, x) => s!"{t} {if x then "=" else "~"}" | none => "- -", opt n, toString cs.length,
      words (cs.map toString ++ [selectorText b])]
  | .prop b p v => words ["P", toString p, toString v, selectorText b]
  | .nth b s o l => words ["C", toString s, toString o, bit l, selectorText b]
  | .not b a => words ["X", selectorText a, selectorText b]
  | .or a b => words ["O", selectorText a, selectorText b]
  | .nesting => "^"
  | .child b => words [">", selectorText b]
  | .descendant b => words ["_", selectorText b]
  | .template b => words ["/", selectorText b]

def queryText : Query → String
  | .width op v => s!"w {op} {v}" | .height op v => s!"h {op} {v}"
  | .and a b => words ["&", queryText a, queryText b] | .or a b => words ["|", queryText a, queryText b]

def settersText (s : Setters) : String := words (toString s.length :: s.map (fun (p, v) => match v with
  | .plain v => s!"{p} p {v}" | .bound s => s!"{p} b {s}" | .made v => s!"{p} m {v}"))

def docText : Doc → String
  | .done => "]"
  | .style id s v n r => words ["S", toString id, match s with | some s => selectorText s | none => "-", settersText v, docText n, docText r]
  | .query id q k v n r => words ["Q", toString id, queryText q, opt k, settersText v, docText n, docText r]

def eventText : Event → String
  | .enter e => s!"enter {e}" | .insert p i e => s!"insert {p} {i} {e}" | .leave e => s!"leave {e}"
  | .addClass e c => s!"class+ {e} {c}" | .removeClass e c => s!"class- {e} {c}"
  | .set e p v => s!"set {e} {p} {v}" | .current e p v => s!"current {e} {p} {v}" | .clear e p => s!"clear {e} {p}"
  | .size e w h => s!"size {e} {w} {h}" | .source s v => words ["source", toString s, match v with | some v => toString v | none => "-"]
  | .theme e t => words ["theme", toString e, opt t] | .addStyle h i d => words ["style+", toString h, toString i, docText d]
  | .removeStyle h i => s!"style- {h} {i}" | .apply e => s!"apply {e}"

def boxText : Option Box → String
  | none => "-"
  | some b => words ["B", opt b.name, bit b.hasWidth, bit b.hasHeight, toString b.width, toString b.height]

/-- The properties of the vectors. Styles never give the last one: selectors ask for it. -/
def properties : List Nat := [0, 1, 2, 3]

def stateOf (m : Machine) (e : Nat) : String := words (properties.map (fun p =>
  s!"{m.value e p} {(m.store e).priorityOf p} {bit ((m.store e).isCurrent p)}"))

def startText (m : Machine) : List String :=
  m.elements.zipIdx.map (fun (x, i) => words (["element", toString i, toString x.key, opt x.name, opt x.parent, opt x.templated, boxText x.box,
      toString x.classes.length] ++ x.classes.map toString)) ++
  m.sources.zipIdx.map (fun (v, i) => words ["source", toString i, match v with | some v => toString v | none => "-"]) ++
  m.themes.map (fun t => words ["theme", toString t.id, toString t.target, opt t.basedOn, settersText t.setters, docText t.nested]) ++
  m.themeOf.zipIdx.filterMap (fun (t, i) => t.map (fun t => s!"themeof {i} {t}")) ++
  m.stylesOf.zipIdx.flatMap (fun (l, i) => l.map (fun d => words ["styles", toString i, docText d]))

/-- One event: the machine after it, and the lines for it. -/
def eventLines (m : Machine) (event : Event) : Machine × List String :=
  let quiet := { m with stores := m.stores.map (fun (s : Store) => { s with told := [] }) }
  let after := quiet.step event
  let all := List.range m.elements.length
  (after, [words [">", eventText event]] ++
    (all.filter (fun e => stateOf after e != stateOf m e)).map (fun e => words ["=", toString e, stateOf after e]) ++
    (all.filter (fun e => !(after.store e).told.isEmpty)).map (fun e =>
      words ("!" :: toString e :: (after.store e).told.map (fun c => s!"{c.property} {c.value}"))))

def caseText (name : String) (m : Machine) (events : List Event) : String :=
  let (_, lines) := events.foldl (fun (m, lines) event => let (m, more) := eventLines m event; (m, lines ++ more)) (m, [])
  String.intercalate "\n" ([s!"case {name}"] ++ startText m ++ lines ++ ["end"])

theorem a_document_is_written_from_the_front :
    docText (.style 1 (some (.node (.child .nesting) (some (0, false)) none [2])) [(0, .plain 5)] .done .done) =
      "S 1 N 0 ~ - 1 2 > ^ 1 0 p 5 ] ]" := by decide

end FerroLean.Src.FerroUIBase.StyleVectors
