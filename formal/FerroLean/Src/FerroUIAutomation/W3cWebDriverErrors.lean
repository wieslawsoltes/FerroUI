/-!
  # FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors

  Complete formal specification of:
  1. W3C WebDriver Level 1 & Level 2 §6.6 Table of Error Codes (all 28 codes),
     wire-string bijection, injectivity, and HTTP status code partition `{400, 404, 405, 500}`.
  2. W3C WebDriver §15.4.2 Unicode Private Use Area special keys (`U+E000..U+E05D`).
  3. `AutomationError` 8-variant partition and deterministic mapping onto W3C error codes.

  Rust anchors:
  - `src/FerroUI.Automation/appium/mod.rs`
  - `src/FerroUI.Automation/error.rs`
-/

namespace FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors

/-- All 28 standard W3C WebDriver Level 1 & Level 2 §6.6 error codes. -/
inductive W3cErrorCode
  | detachedShadowRoot
  | elementClickIntercepted
  | elementNotInteractable
  | insecureCertificate
  | invalidArgument
  | invalidCookieDomain
  | invalidElementState
  | invalidSelector
  | invalidSessionId
  | javascriptError
  | moveTargetOutOfBounds
  | noSuchAlert
  | noSuchCookie
  | noSuchElement
  | noSuchFrame
  | noSuchShadowRoot
  | noSuchWindow
  | scriptTimeout
  | sessionNotCreated
  | staleElementReference
  | timeout
  | unableToCaptureScreen
  | unableToSetCookie
  | unexpectedAlertOpen
  | unknownCommand
  | unknownError
  | unknownMethod
  | unsupportedOperation
  deriving DecidableEq, Repr

def allW3cErrorCodes : List W3cErrorCode := [
  .detachedShadowRoot, .elementClickIntercepted, .elementNotInteractable,
  .insecureCertificate, .invalidArgument, .invalidCookieDomain,
  .invalidElementState, .invalidSelector, .invalidSessionId,
  .javascriptError, .moveTargetOutOfBounds, .noSuchAlert,
  .noSuchCookie, .noSuchElement, .noSuchFrame,
  .noSuchShadowRoot, .noSuchWindow, .scriptTimeout,
  .sessionNotCreated, .staleElementReference, .timeout,
  .unableToCaptureScreen, .unableToSetCookie, .unexpectedAlertOpen,
  .unknownCommand, .unknownError, .unknownMethod,
  .unsupportedOperation
]

def errorCodeStr : W3cErrorCode → String
  | .detachedShadowRoot      => "detached shadow root"
  | .elementClickIntercepted => "element click intercepted"
  | .elementNotInteractable  => "element not interactable"
  | .insecureCertificate     => "insecure certificate"
  | .invalidArgument         => "invalid argument"
  | .invalidCookieDomain     => "invalid cookie domain"
  | .invalidElementState     => "invalid element state"
  | .invalidSelector         => "invalid selector"
  | .invalidSessionId        => "invalid session id"
  | .javascriptError         => "javascript error"
  | .moveTargetOutOfBounds   => "move target out of bounds"
  | .noSuchAlert             => "no such alert"
  | .noSuchCookie            => "no such cookie"
  | .noSuchElement           => "no such element"
  | .noSuchFrame             => "no such frame"
  | .noSuchShadowRoot        => "no such shadow root"
  | .noSuchWindow            => "no such window"
  | .scriptTimeout           => "script timeout"
  | .sessionNotCreated       => "session not created"
  | .staleElementReference   => "stale element reference"
  | .timeout                 => "timeout"
  | .unableToCaptureScreen   => "unable to capture screen"
  | .unableToSetCookie       => "unable to set cookie"
  | .unexpectedAlertOpen     => "unexpected alert open"
  | .unknownCommand          => "unknown command"
  | .unknownError            => "unknown error"
  | .unknownMethod           => "unknown method"
  | .unsupportedOperation    => "unsupported operation"

def errorCodeFromStr : String → Option W3cErrorCode
  | "detached shadow root"      => some .detachedShadowRoot
  | "element click intercepted" => some .elementClickIntercepted
  | "element not interactable"  => some .elementNotInteractable
  | "insecure certificate"      => some .insecureCertificate
  | "invalid argument"          => some .invalidArgument
  | "invalid cookie domain"     => some .invalidCookieDomain
  | "invalid element state"     => some .invalidElementState
  | "invalid selector"          => some .invalidSelector
  | "invalid session id"        => some .invalidSessionId
  | "javascript error"          => some .javascriptError
  | "move target out of bounds" => some .moveTargetOutOfBounds
  | "no such alert"             => some .noSuchAlert
  | "no such cookie"            => some .noSuchCookie
  | "no such element"           => some .noSuchElement
  | "no such frame"             => some .noSuchFrame
  | "no such shadow root"       => some .noSuchShadowRoot
  | "no such window"            => some .noSuchWindow
  | "script timeout"            => some .scriptTimeout
  | "session not created"       => some .sessionNotCreated
  | "stale element reference"   => some .staleElementReference
  | "timeout"                   => some .timeout
  | "unable to capture screen"  => some .unableToCaptureScreen
  | "unable to set cookie"      => some .unableToSetCookie
  | "unexpected alert open"     => some .unexpectedAlertOpen
  | "unknown command"           => some .unknownCommand
  | "unknown error"             => some .unknownError
  | "unknown method"            => some .unknownMethod
  | "unsupported operation"     => some .unsupportedOperation
  | _                           => none

def errorHttpStatus : W3cErrorCode → Nat
  | .elementClickIntercepted | .elementNotInteractable | .insecureCertificate
  | .invalidArgument | .invalidCookieDomain | .invalidElementState
  | .invalidSelector => 400
  | .detachedShadowRoot | .invalidSessionId | .noSuchAlert | .noSuchCookie
  | .noSuchElement | .noSuchFrame | .noSuchShadowRoot | .noSuchWindow
  | .staleElementReference | .unknownCommand => 404
  | .unknownMethod => 405
  | .javascriptError | .moveTargetOutOfBounds | .scriptTimeout | .sessionNotCreated
  | .timeout | .unableToCaptureScreen | .unableToSetCookie | .unexpectedAlertOpen
  | .unknownError | .unsupportedOperation => 500

/-- Exact count of standard W3C WebDriver §6.6 error codes (28 codes). -/
theorem w3c_error_code_count_exact : allW3cErrorCodes.length = 28 := by
  decide

/-- Every W3C WebDriver error code roundtrips bijectively through its wire string. -/
theorem w3c_error_code_str_roundtrip (c : W3cErrorCode) :
    errorCodeFromStr (errorCodeStr c) = some c := by
  cases c <;> rfl

/-- Distinct W3C WebDriver error codes have pairwise-distinct wire strings. -/
theorem w3c_error_code_str_injective (a b : W3cErrorCode)
    (h : errorCodeStr a = errorCodeStr b) : a = b := by
  have ha := w3c_error_code_str_roundtrip a
  have hb := w3c_error_code_str_roundtrip b
  rw [h] at ha
  rw [ha] at hb
  injection hb

/-- Every W3C WebDriver error code maps strictly to its W3C §6.6 HTTP status `{400, 404, 405, 500}`. -/
theorem w3c_error_http_status_partition (c : W3cErrorCode) :
    errorHttpStatus c = 400 ∨ errorHttpStatus c = 404 ∨
    errorHttpStatus c = 405 ∨ errorHttpStatus c = 500 := by
  cases c <;> simp [errorHttpStatus]

/-- W3C §15.4.2 Unicode Private Use Area special key range (`0xE000..=0xE05D`). -/
def isW3cPuaKey (cp : Nat) : Bool :=
  (0xE001 ≤ cp && cp ≤ 0xE029) || (0xE031 ≤ cp && cp ≤ 0xE03D) || (0xE050 ≤ cp && cp ≤ 0xE05D)

/-- `U+E000` (NULL modifier reset) is disjoint from decoded special keystrokes and all valid keys lie inside BMP PUA `0xE000..=0xE05D`. -/
theorem w3c_pua_key_range_sound (cp : Nat) :
    isW3cPuaKey 0xE000 = false ∧
    (isW3cPuaKey cp = true → 0xE001 ≤ cp ∧ cp ≤ 0xE05D) := by
  constructor
  · decide
  · intro h
    unfold isW3cPuaKey at h
    simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq] at h
    omega

/-- All 8 `AutomationError` variants (`src/FerroUI.Automation/error.rs`). -/
inductive AutomationErrKind
  | transport | protocol | notFound | assertion | timeout | invalidInput | unsupported | io
  deriving DecidableEq, Repr

def automationErrToW3c (e : AutomationErrKind) (isStale isSelector isNotInteractable : Bool) : W3cErrorCode :=
  if isStale then .staleElementReference
  else if isNotInteractable then .elementNotInteractable
  else if isSelector then .invalidSelector
  else match e with
    | .notFound     => .noSuchElement
    | .invalidInput => .invalidArgument
    | .timeout      => .timeout
    | .unsupported  => .unsupportedOperation
    | _             => .unknownError

/-- Every `AutomationError` deterministically maps into a valid 4xx/5xx W3C WebDriver HTTP error status,
    with stale-element detection taking precedence over generic `no such element`. -/
theorem automation_error_w3c_mapping_sound (e : AutomationErrKind) (s sel ni : Bool) :
    let code := automationErrToW3c e s sel ni
    400 ≤ errorHttpStatus code ∧ errorHttpStatus code ≤ 500 ∧
    (s = true → code = .staleElementReference ∧ errorHttpStatus code = 404) := by
  cases e <;> cases s <;> cases sel <;> cases ni <;> decide

end FerroLean.Src.FerroUIAutomation.W3cWebDriverErrors
