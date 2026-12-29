/-!
  # src/FerroUI.Base :: `platform/i_platform_picker_impl.rs` (#1852)

  The pickers of the platform as an optional feature of a top level: the five kinds of picker
  (`PlatformPickerKind`, with the values the C ABI gives them), the default `pick_*` of
  `IPlatformPickerImpl` that shows nothing and drops the request without its `completed`, and the
  protocol of a shown picker: its `completed` runs once, with the picked value or `None` when it is
  dismissed, and `dismiss` of a closed picker does nothing.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.PlatformPickers

/-- `PlatformPickerKind`, in the order of its declaration. -/
inductive PickerKind
  | date | time | color | font | item
  deriving DecidableEq, Repr

/-- The value of a kind (`platform_picker_kind_to` of the C ABI). -/
def PickerKind.code : PickerKind → Nat
  | .date => 0 | .time => 1 | .color => 2 | .font => 3 | .item => 4

/-- The kind of a value (`platform_picker_kind_from`); `none` for a value no kind has. -/
def PickerKind.ofCode : Nat → Option PickerKind
  | 0 => some .date | 1 => some .time | 2 => some .color | 3 => some .font | 4 => some .item
  | _ => none

def allKinds : List PickerKind := [.date, .time, .color, .font, .item]

/-- `i_platform_picker_impl.rs` (L12-L25): the five kinds have the values 0..4 without a gap,
    each is found again from its value, and a value above 4 names no kind. -/
theorem picker_kind_codes_roundtrip (k : PickerKind) (n : Nat) (h : 4 < n) :
    allKinds.map PickerKind.code = List.range 5 ∧
    PickerKind.ofCode k.code = some k ∧
    PickerKind.ofCode n = none ∧
    allKinds.Nodup := by
  refine ⟨rfl, by cases k <;> rfl, ?_, by decide⟩
  match n, h with
  | n + 5, _ => rfl

/-- What a `pick_*` call did: whether the picker is shown, and the values its `completed` got. -/
structure Pick where
  shown : Bool
  completions : List (Option Nat)
  deriving DecidableEq, Repr

/-- The default `pick_date`, `pick_time`, `pick_color`, `pick_font` and `pick_item` of the trait:
    `let _ = request; false`; the request, with its `completed`, is dropped. -/
def defaultPick (_kind : PickerKind) (_value : Option Nat) : Pick := ⟨false, []⟩

/-- The control that asked: it opens its drawn flyout exactly when the picker is not shown. -/
def opensDrawnFlyout (p : Pick) : Bool := !p.shown

/-- `i_platform_picker_impl.rs` (L139-L175): a platform that overrides no `pick_*` shows no picker
    of any kind, never runs a `completed`, and the control opens its drawn flyout. -/
theorem default_pick_fails_closed (k : PickerKind) (v : Option Nat) :
    (defaultPick k v).shown = false ∧ (defaultPick k v).completions = [] ∧
    opensDrawnFlyout (defaultPick k v) = true := ⟨rfl, rfl, rfl⟩

/-- A shown picker: still open (its `completed` not yet run), and what its `completed` got. -/
structure Shown where
  open_ : Bool
  completions : List (Option Nat)
  deriving DecidableEq, Repr

/-- What can happen to a shown picker. -/
inductive Event
  | picked (value : Nat)
  | dismissedByUser
  | dismiss
  deriving DecidableEq, Repr

/-- The protocol of the trait: the first pick or dismissal runs `completed` and closes the
    picker; once closed, nothing runs it again (`dismiss` of a closed picker does nothing). -/
def step (s : Shown) : Event → Shown
  | .picked v => if s.open_ then ⟨false, s.completions ++ [some v]⟩ else s
  | .dismissedByUser => if s.open_ then ⟨false, s.completions ++ [none]⟩ else s
  | .dismiss => if s.open_ then ⟨false, s.completions ++ [none]⟩ else s

def shownPicker : Shown := ⟨true, []⟩

theorem closed_stays (es : List Event) (cs : List (Option Nat)) :
    es.foldl step ⟨false, cs⟩ = ⟨false, cs⟩ := by
  induction es with
  | nil => rfl
  | cons e es ih => cases e <;> simpa [step] using ih

/-- `i_platform_picker_impl.rs` (L136-L180): whatever happens to a shown picker, its `completed`
    runs at most once; a pick reports its value, a `dismiss` reports `None`, and the picker is then
    no longer open. -/
theorem picker_completed_at_most_once (e : Event) (es : List Event) (v : Nat) :
    ((e :: es).foldl step shownPicker).completions.length = 1 ∧
    ((e :: es).foldl step shownPicker).open_ = false ∧
    ((Event.picked v :: es).foldl step shownPicker).completions = [some v] ∧
    ((Event.dismiss :: es).foldl step shownPicker).completions = [none] := by
  have h : ∀ f : Event, ∃ c, step shownPicker f = ⟨false, [c]⟩ := by
    intro f; cases f <;> exact ⟨_, rfl⟩
  obtain ⟨c, hc⟩ := h e
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp only [List.foldl_cons, hc, closed_stays]; rfl
  · simp only [List.foldl_cons, hc, closed_stays]
  · simp only [List.foldl_cons]
    exact congrArg Shown.completions (closed_stays es [some v])
  · simp only [List.foldl_cons]
    exact congrArg Shown.completions (closed_stays es [none])

end FerroLean.Src.FerroUIWindowingContracts.PlatformPickers
