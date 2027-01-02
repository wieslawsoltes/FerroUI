/-!
  # src/Browser/FerroUI.Browser :: where the text of a paste comes from (#2668)

  `webapp/modules/ferroui/input.ts`:

  - `readClipboard`: the page reads the clipboard itself where it has the asynchronous Clipboard
    API and may use it. A paste with the keyboard needs no such permission: where the permission is
    refused, or the API is missing, its text comes from the paste event of that key press.
  - `readClipboardFromPaste`: the request is answered by the paste event, or refused when its time
    is over: in the next task without the API, after `pasteEventWait` where the permission is
    refused. Without a key press it is refused at once.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Clipboard

/-- What `readClipboard` finds: whether the permission is known to be refused, whether a paste key
    press is being handled, and the functions `navigator.clipboard` has. -/
structure Page where
  readDenied : Bool
  pasteKey : Bool
  hasRead : Bool
  hasReadText : Bool
  deriving DecidableEq, Repr

inductive Route
  /-- `clipboard.read()` or `clipboard.readText()`. -/
  | api
  /-- The paste event of the key press, waited for this many milliseconds. -/
  | pasteEvent (wait : Nat)
  /-- Refused at once. -/
  | refused
  deriving DecidableEq, Repr

def pasteEventWait : Nat := 500

/-- `readClipboardFromPaste` up to its promise. -/
def fromPaste (page : Page) (wait : Nat) : Route :=
  if page.pasteKey then .pasteEvent wait else .refused

/-- `readClipboard`. -/
def route (page : Page) : Route :=
  if page.readDenied && page.pasteKey then fromPaste page pasteEventWait
  else if page.hasRead || page.hasReadText then .api
  else fromPaste page 0

/-- `input.ts` (`readClipboard`): a paste with the keyboard is never refused at once; where the
    permission is refused it waits for the paste event whatever functions the page has, and the API
    is asked only when the permission is not known to be refused or no paste key is pressed.
    Without a refusal and with the API nothing else is asked. -/
theorem ts_paste_route (page : Page) :
    (page.pasteKey = true → route page ≠ .refused) ∧
    (page.pasteKey = true → page.readDenied = true → route page = .pasteEvent pasteEventWait) ∧
    (route page = .api ↔
      (page.hasRead = true ∨ page.hasReadText = true) ∧
        (page.readDenied = false ∨ page.pasteKey = false)) ∧
    (page.readDenied = false → page.hasRead = true → route page = .api) ∧
    (route page = .refused ↔
      page.pasteKey = false ∧ page.hasRead = false ∧ page.hasReadText = false) := by
  rcases page with ⟨d, k, r, t⟩
  cases d <;> cases k <;> cases r <;> cases t <;>
    simp [route, fromPaste, pasteEventWait]

/-- The answer to a request that waits `wait` milliseconds for a paste event which comes after
    `event` milliseconds, if it comes at all. -/
def answer (wait : Nat) (event : Option (Nat × String)) : Option String :=
  match event with
  | some (after, text) => if after ≤ wait then some text else none
  | none => none

/-- `input.ts` (`readClipboardFromPaste`): the request answers with the text of the event exactly
    when the event comes before its time is over, is refused when none comes, and a longer wait
    never loses a paste that a shorter one takes. -/
theorem ts_paste_answer (wait longer : Nat) (event : Option (Nat × String)) (text : String)
    (h : wait ≤ longer) :
    answer wait none = none ∧
    (answer wait event = some text ↔ ∃ after, event = some (after, text) ∧ after ≤ wait) ∧
    (answer wait event = some text → answer longer event = some text) := by
  refine ⟨rfl, ?_, ?_⟩
  · rcases event with _ | ⟨after, t⟩
    · simp [answer]
    · simp only [answer, Option.some.injEq, Prod.mk.injEq]
      constructor
      · intro answered
        split at answered
        · next ha => exact ⟨after, ⟨rfl, by simpa using answered⟩, ha⟩
        · cases answered
      · rintro ⟨_, ⟨rfl, rfl⟩, ha⟩
        simp [ha]
  · rcases event with _ | ⟨after, t⟩
    · simp [answer]
    · by_cases ha : after ≤ wait
      · simp [answer, ha, Nat.le_trans ha h]
      · simp [answer, ha]

end FerroLean.Src.Browser.FerroUIBrowser.Clipboard
