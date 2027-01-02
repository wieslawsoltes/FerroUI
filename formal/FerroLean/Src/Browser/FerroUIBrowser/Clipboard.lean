/-!
  # src/Browser/FerroUI.Browser :: where the text of a paste comes from (#2668)

  `webapp/modules/ferroui/input.ts`:

  - `readClipboard`: a paste with the keyboard needs no permission: unless the permission is given
    and the browser has a function to read with, its text comes from the paste event of that key
    press. The page reads the clipboard itself where it can and may, where no key is pressed, and
    where no paste event came although the permission is not refused.
  - `readClipboardFromPaste`: the request is answered by the paste event, or refused when
    `pasteEventWait` is over. Without a key press it is refused at once.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.Clipboard

/-- The permission to read the clipboard, as far as the browser tells. -/
inductive Permission
  | granted
  | denied
  | prompt
  | unknown
  deriving DecidableEq, Repr

/-- What `readClipboard` finds: the permission, whether a paste key press is being handled, and the
    functions `navigator.clipboard` has. -/
structure Page where
  permission : Permission
  pasteKey : Bool
  hasRead : Bool
  hasReadText : Bool
  deriving DecidableEq, Repr

inductive Answer
  /-- What the paste event of the key press brought. -/
  | pasted
  /-- `clipboard.read()` or `clipboard.readText()`, which may ask. -/
  | api
  | refused
  deriving DecidableEq, Repr

def pasteEventWait : Nat := 500

/-- The part of `readClipboard` after the paste event. -/
def asked (page : Page) : Answer :=
  if page.hasRead || page.hasReadText then .api else .refused

def canRead (page : Page) : Bool :=
  page.permission = .granted && (page.hasRead || page.hasReadText)

/-- `readClipboard`, where `comes` tells whether a paste event comes in time. -/
def read (page : Page) (comes : Bool) : Answer :=
  if !canRead page && page.pasteKey then
    if comes then .pasted
    else if page.permission = .denied then .refused
    else asked page
  else asked page

/-- `input.ts` (`readClipboard`): a paste with the keyboard whose event comes is never lost where the
    permission is not given or there is no function to read with, and nobody is asked for it. The
    page reads only with the permission, without a key, or after no event came where it is not
    refused. -/
theorem ts_paste_route (page : Page) (comes : Bool) :
    (page.pasteKey = true → canRead page = false → read page true = .pasted) ∧
    (read page comes = .pasted → page.pasteKey = true ∧ comes = true) ∧
    (read page comes = .api ↔
      (page.hasRead = true ∨ page.hasReadText = true) ∧
        (page.permission = .granted ∨ page.pasteKey = false ∨
          (comes = false ∧ page.permission ≠ .denied))) ∧
    (page.permission = .granted → page.hasRead = true → read page comes = .api) := by
  rcases page with ⟨p, k, r, t⟩
  cases p <;> cases k <;> cases r <;> cases t <;> cases comes <;>
    simp [read, asked, canRead]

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
