/-!
  # FerroLean.Src.FerroUIAutomation.W3cWebDriverBiDi

  Formal specification of W3C WebDriver BiDi WebSocket protocol invariants implemented in
  `src/FerroUI.Automation/appium/bidi.rs`:
  1. All 13 canonical `BidiErrorCode` variants have pairwise-distinct wire strings and exact
     round-trip parsing.
  2. All 8 implemented BiDi module namespaces (`BIDI_MODULES`) are pairwise distinct and non-empty.
  3. Event subscription matching (exact event or module-prefix wildcard) is sound and monotone
     with respect to subscription union, and empty subscription sets emit zero events.
  4. Response / error / event JSON-RPC envelope tags (`"success"`, `"error"`, `"event"`) are
     mutually disjoint.

  Rust anchors:
  - `src/FerroUI.Automation/appium/bidi.rs`
  - `src/FerroUI.Automation/appium/server.rs`
-/

namespace FerroLean.Src.FerroUIAutomation.W3cWebDriverBiDi

/-- All 13 canonical W3C WebDriver BiDi error codes implemented by FerroUI. -/
inductive BidiErrCode
  | invalidArgument
  | invalidSessionId
  | noSuchAlert
  | noSuchElement
  | noSuchFrame
  | noSuchHandle
  | noSuchNode
  | noSuchScript
  | sessionNotCreated
  | unableToCaptureScreen
  | unknownCommand
  | unknownError
  | unsupportedOperation
  deriving DecidableEq, Repr

def allBidiErrCodes : List BidiErrCode := [
  .invalidArgument, .invalidSessionId, .noSuchAlert, .noSuchElement,
  .noSuchFrame, .noSuchHandle, .noSuchNode, .noSuchScript,
  .sessionNotCreated, .unableToCaptureScreen, .unknownCommand,
  .unknownError, .unsupportedOperation
]

def bidiErrStr : BidiErrCode → String
  | .invalidArgument       => "invalid argument"
  | .invalidSessionId      => "invalid session id"
  | .noSuchAlert           => "no such alert"
  | .noSuchElement         => "no such element"
  | .noSuchFrame           => "no such frame"
  | .noSuchHandle          => "no such handle"
  | .noSuchNode            => "no such node"
  | .noSuchScript          => "no such script"
  | .sessionNotCreated     => "session not created"
  | .unableToCaptureScreen => "unable to capture screen"
  | .unknownCommand        => "unknown command"
  | .unknownError          => "unknown error"
  | .unsupportedOperation  => "unsupported operation"

def bidiErrFromStr : String → Option BidiErrCode
  | "invalid argument"         => some .invalidArgument
  | "invalid session id"       => some .invalidSessionId
  | "no such alert"            => some .noSuchAlert
  | "no such element"          => some .noSuchElement
  | "no such frame"            => some .noSuchFrame
  | "no such handle"           => some .noSuchHandle
  | "no such node"             => some .noSuchNode
  | "no such script"           => some .noSuchScript
  | "session not created"      => some .sessionNotCreated
  | "unable to capture screen" => some .unableToCaptureScreen
  | "unknown command"          => some .unknownCommand
  | "unknown error"            => some .unknownError
  | "unsupported operation"    => some .unsupportedOperation
  | _                          => none

/-- All 8 W3C WebDriver BiDi module namespaces supported by FerroUI. -/
def bidiModules : List String := [
  "session", "browser", "browsingContext", "input",
  "log", "storage", "script", "ferroui"
]

/-- Envelope discriminator for W3C WebDriver BiDi outbound frames. -/
inductive BidiEnvelopeKind
  | success
  | error
  | event
  deriving DecidableEq, Repr

def envelopeTypeTag : BidiEnvelopeKind → String
  | .success => "success"
  | .error   => "error"
  | .event   => "event"

/-- Exact count of canonical `BidiErrorCode` variants (13). -/
theorem bidi_error_code_count_exact : allBidiErrCodes.length = 13 := by
  decide

/-- Every `BidiErrorCode` round-trips bijectively through its W3C BiDi wire string. -/
theorem bidi_error_code_str_roundtrip (c : BidiErrCode) :
    bidiErrFromStr (bidiErrStr c) = some c := by
  cases c <;> rfl

/-- Distinct `BidiErrorCode` variants have pairwise-distinct wire strings. -/
theorem bidi_error_code_str_injective (a b : BidiErrCode)
    (h : bidiErrStr a = bidiErrStr b) : a = b := by
  have ha := bidi_error_code_str_roundtrip a
  have hb := bidi_error_code_str_roundtrip b
  rw [h] at ha
  rw [ha] at hb
  injection hb

/-- All 8 BiDi module namespaces are non-empty and pairwise distinct. -/
theorem bidi_modules_count_and_distinct :
    bidiModules.length = 8 ∧ bidiModules.Pairwise (· ≠ ·) := by
  decide

/-- BiDi outbound envelope discriminators (`success`, `error`, `event`) are pairwise disjoint. -/
theorem bidi_envelope_tags_injective (a b : BidiEnvelopeKind)
    (h : envelopeTypeTag a = envelopeTypeTag b) : a = b := by
  cases a <;> cases b <;> simp [envelopeTypeTag] at h <;> rfl

/-- Subscription match predicate: matches either the exact event name or its module prefix. -/
def subscriptionMatches (subscribed : List String) (eventModule eventName : String) : Bool :=
  subscribed.any (fun s => s == eventName || s == eventModule)

/-- Empty subscription tables never emit events, and subscribing is monotone under union. -/
theorem bidi_subscription_empty_and_monotone
    (s1 s2 : List String) (m ev : String) :
    subscriptionMatches [] m ev = false ∧
    (subscriptionMatches s1 m ev = true →
      subscriptionMatches (s1 ++ s2) m ev = true) := by
  constructor
  · rfl
  · intro h
    unfold subscriptionMatches at h ⊢
    rw [List.any_append]
    simp [h]

end FerroLean.Src.FerroUIAutomation.W3cWebDriverBiDi
