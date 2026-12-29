/-!
  # FerroLean.Src.FerroUIBase.PlainTextLine

  A layout of one line of plain text holds its characters and glyphs itself and has a line with runs when something asks for it
  (`src/FerroUI.Base/media/text_formatting/plain_text_line.rs`). Both are the same text: the runs have its characters, each glyph stands for
  the character at its place, the widths are those of the characters, and the line draws with the platform glyph run the layout drew with.

  Trusted: the advances add up as whole numbers do. The line adds the same floating point numbers in the same order.
-/

namespace FerroLean.Src.FerroUIBase.PlainTextLine

structure Glyph where
  cluster : Nat
  advance : Int

/-- The space, as a byte of the text. -/
def space : Nat := 32

/-- `is_one_glyph_a_character`. -/
def one_a_character (length : Nat) (glyphs : List Glyph) : Prop :=
  glyphs.length = length ∧ ∀ (place : Nat) (glyph : Glyph), glyphs[place]? = some glyph → glyph.cluster = place

/-- A run of a line: its characters, and the glyphs, if it has any. -/
structure Run where
  characters : List Nat
  glyphs : List Glyph

structure Line where
  runs : List Run
  length : Nat

/-- `line_of`: the bytes as characters of 16 bits, and the end of the paragraph. -/
def line_of (text : List Nat) (glyphs : List Glyph) (end_of_paragraph : Run) : Line :=
  ⟨[⟨text, glyphs⟩, end_of_paragraph], text.length + end_of_paragraph.characters.length⟩

/-- The characters of a line, run by run. -/
def Line.characters (line : Line) : List Nat := line.runs.flatMap Run.characters

/-- The line made of the text in one piece has its characters, in their order, and the end of the paragraph behind them; and it is as long as
its runs. -/
theorem the_line_has_the_characters_of_the_text (text : List Nat) (glyphs : List Glyph) (last : Run) :
    (line_of text glyphs last).characters.take text.length = text ∧
    (line_of text glyphs last).characters.drop text.length = last.characters ∧
    (line_of text glyphs last).length = (line_of text glyphs last).characters.length := by
  simp [line_of, Line.characters]

/-- The characters the glyphs stand for, one after the other, are the text: none is left out, none is there twice. -/
theorem the_glyphs_are_the_text (text : List Nat) (glyphs : List Glyph) (one : one_a_character text.length glyphs) :
    glyphs.filterMap (fun glyph => text[glyph.cluster]?) = text := by
  obtain ⟨length, place⟩ := one
  have each : glyphs.map (fun glyph => text[glyph.cluster]?) = text.map some := by
    apply List.ext_getElem?
    intro at_
    rw [List.getElem?_map, List.getElem?_map]
    cases is : glyphs[at_]? with
    | some glyph =>
      obtain ⟨inside, _⟩ := List.getElem?_eq_some_iff.mp is
      rw [Option.map_some, place at_ glyph is, List.getElem?_eq_getElem (length ▸ inside), Option.map_some]
    | none =>
      have outside := List.getElem?_eq_none_iff.mp is
      rw [List.getElem?_eq_none (length ▸ outside)]
      rfl
  have all := congrArg (List.filterMap id) each
  rw [List.filterMap_map, List.filterMap_map] at all
  simpa [Function.comp_def] using all

def total (glyphs : List Glyph) : Int := (glyphs.map Glyph.advance).sum

/-- How many characters of white space the text ends with. -/
def trailing (text : List Nat) : Nat := (text.reverse.takeWhile (· == space)).length

/-- `PlainTextWidths::new`: the width, and the one with the white space at the end. -/
def widths (text : List Nat) (glyphs : List Glyph) : Int × Int :=
  let all := glyphs.foldl (fun width glyph => width + glyph.advance) 0
  let run := (glyphs.drop (glyphs.length - trailing text)).foldl (fun width glyph => width - glyph.advance) all
  (if trailing text > 0 then all - (all - run) else all, all)

theorem added (glyphs : List Glyph) : ∀ width : Int, glyphs.foldl (fun width glyph => width + glyph.advance) width = width + total glyphs := by
  induction glyphs with
  | nil => intro width; simp [total]
  | cons glyph rest ih => intro width; rw [List.foldl_cons, ih]; simp [total]; omega

theorem taken_off (glyphs : List Glyph) : ∀ width : Int, glyphs.foldl (fun width glyph => width - glyph.advance) width = width - total glyphs := by
  induction glyphs with
  | nil => intro width; simp [total]
  | cons glyph rest ih => intro width; rw [List.foldl_cons, ih]; simp [total]; omega

/-- The width of the line is that of the characters before the white space at its end, and the other one that of all. -/
theorem the_width_leaves_out_the_white_space_at_the_end (text : List Nat) (glyphs : List Glyph) :
    widths text glyphs = (total (glyphs.take (glyphs.length - trailing text)), total glyphs) := by
  have split : total glyphs = total (glyphs.take (glyphs.length - trailing text)) + total (glyphs.drop (glyphs.length - trailing text)) := by
    rw [total, total, total, ← List.sum_append, ← List.map_append, List.take_append_drop]
  simp only [widths, added, taken_off, Int.zero_add]
  split
  · refine Prod.ext ?_ rfl
    show _ = _
    omega
  · next none =>
    have all : glyphs.length - trailing text = glyphs.length := by omega
    rw [all, List.take_length]

/-- What is left out is white space, and what is before it does not end with any. -/
theorem only_white_space_is_left_out (text : List Nat) :
    (∀ character ∈ text.drop (text.length - trailing text), character = space) ∧
    (text.take (text.length - trailing text)).getLast? ≠ some space := by
  have both := List.takeWhile_append_dropWhile (p := (· == space)) (l := text.reverse)
  have text_is : text = (text.reverse.dropWhile (· == space)).reverse ++ (text.reverse.takeWhile (· == space)).reverse := by
    rw [← List.reverse_append, both, List.reverse_reverse]
  have before : text.length - trailing text = (text.reverse.dropWhile (· == space)).reverse.length := by
    have lengths := congrArg List.length both
    simp only [List.length_append, List.length_reverse] at lengths ⊢
    unfold trailing
    omega
  have parts : ∀ a b : List Nat, text = a ++ b → text.drop a.length = b ∧ text.take a.length = a := by
    rintro a b rfl
    simp
  obtain ⟨white, others⟩ := parts _ _ text_is
  rw [before, white, others]
  constructor
  · intro character there
    exact eq_of_beq (List.all_eq_true.mp (List.all_takeWhile (p := (· == space))) character (List.mem_reverse.mp there))
  · intro ends
    have first := List.head?_dropWhile_not (· == space) text.reverse
    rw [List.getLast?_reverse] at ends
    rw [ends] at first
    simp at first

/-- The platform glyph run a layout keeps (`platform_impl`), and what it answers: `made` is what the platform makes of the glyphs the next time, and
`kept` whether it is to be kept. -/
def platform_run (held : Option Nat) (made : Nat) (kept : Bool) : Nat × Option Nat :=
  match held with
  | some run => (run, some run)
  | none => (made, if kept then some made else none)

/-- A layout is drawn once more: the runs it was drawn with, and the one it keeps. -/
def drawn (all : List Nat × Option Nat) (next : Nat × Bool) : List Nat × Option Nat :=
  (all.1 ++ [(platform_run all.2 next.1 next.2).1], (platform_run all.2 next.1 next.2).2)

/-- What the layout draws with from the first time the platform lets it keep a run is what the line draws with that is made after it
(`text_line`, `adopt_platform_impl`). -/
theorem the_line_draws_with_what_was_drawn (made : Nat) (later : List (Nat × Bool)) :
    let first := platform_run none made true
    let after := later.foldl drawn ([first.1], first.2)
    after.2 = some made ∧ ∀ run ∈ after.1, run = made := by
  suffices all : ∀ runs : List Nat, (∀ run ∈ runs, run = made) →
      (later.foldl drawn (runs, some made)).2 = some made ∧ ∀ run ∈ (later.foldl drawn (runs, some made)).1, run = made from
    all [made] (by simp)
  induction later with
  | nil => exact fun runs same => ⟨rfl, same⟩
  | cons next rest ih =>
    intro runs same
    refine ih (runs ++ [made]) fun run there => ?_
    rcases List.mem_append.mp there with there | there
    · exact same run there
    · exact List.mem_singleton.mp there

end FerroLean.Src.FerroUIBase.PlainTextLine
