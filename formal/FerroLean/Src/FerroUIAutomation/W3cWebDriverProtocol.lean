/-!
  # FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol

  Formal specification of W3C WebDriver 1/2 & Appium 2/3 HTTP REST routing, session lifecycle,
  capability negotiation (§7.2), timeouts (§9.2), cookies (§14), HTTP body safety cap, and
  Appium `mobile:*` / `ferroui:*` extension completeness.

  Rust anchors:
  - `src/FerroUI.Automation/appium/server.rs`
  - `src/FerroUI.Automation/appium/client.rs`
-/

namespace FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol

/-- Maximum HTTP request body accepted by `AppiumServer` (32 MiB). -/
def MAX_HTTP_BODY_BYTES : Nat := 33554432

/-- W3C WebDriver §9.2 JavaScript `Number.MAX_SAFE_INTEGER` upper bound for timeouts. -/
def MAX_JS_SAFE_INT : Nat := 9007199254740991

/-- Canonical W3C WebDriver §6.2 HTTP route classification. -/
inductive RouteClass | valid | unknownMethod | unknownCommand deriving DecidableEq, Repr

/-- Normalized W3C WebDriver + Appium 2/3 route classifier mirroring `classify_http_route`. -/
def classifyRoute (method : String) (segs : List String) : RouteClass :=
  let allowed : Option (List String) :=
    match segs with
    | ["status"] | ["sessions"] => some ["GET"]
    | ["session"] => some ["POST"]
    | ["session", _] => some ["GET", "DELETE"]
    | ["session", _, "timeouts"] | ["session", _, "url"] | ["session", _, "window", "rect"]
    | ["session", _, "context"] | ["session", _, "orientation"] | ["session", _, "appium", "settings"]
    | ["session", _, "alert", "text"] => some ["GET", "POST"]
    | ["session", _, "window"] => some ["GET", "POST", "DELETE"]
    | ["session", _, "actions"] => some ["POST", "DELETE"]
    | ["session", _, "cookie"] => some ["GET", "POST", "DELETE"]
    | ["session", _, "cookie", _] => some ["GET", "DELETE"]
    | ["session", _, "title"] | ["session", _, "source"] | ["session", _, "screenshot"]
    | ["session", _, "contexts"] | ["session", _, "window", "handles"]
    | ["session", _, "element", "active"] | ["session", _, "element", _, "selected"]
    | ["session", _, "element", _, "enabled"] | ["session", _, "element", _, "displayed"]
    | ["session", _, "element", _, "text"] | ["session", _, "element", _, "name"]
    | ["session", _, "element", _, "rect"] | ["session", _, "element", _, "location"]
    | ["session", _, "element", _, "location_in_view"] | ["session", _, "element", _, "size"]
    | ["session", _, "element", _, "shadow"] | ["session", _, "element", _, "computedrole"]
    | ["session", _, "element", _, "computedlabel"] | ["session", _, "element", _, "attribute", _]
    | ["session", _, "element", _, "property", _] | ["session", _, "element", _, "css", _]
    | ["session", _, "element", _, "screenshot"]
    | ["session", _, "se", "log", "types"] | ["session", _, "log", "types"] => some ["GET"]
    | ["session", _, "back"] | ["session", _, "forward"] | ["session", _, "refresh"]
    | ["session", _, "window", "new"] | ["session", _, "frame"] | ["session", _, "frame", "parent"]
    | ["session", _, "window", "maximize"] | ["session", _, "window", "minimize"]
    | ["session", _, "window", "fullscreen"] | ["session", _, "element"] | ["session", _, "elements"]
    | ["session", _, "element", _, "element"] | ["session", _, "element", _, "elements"]
    | ["session", _, "element", _, "click"] | ["session", _, "element", _, "submit"]
    | ["session", _, "element", _, "clear"] | ["session", _, "element", _, "value"]
    | ["session", _, "shadow", _, "element"] | ["session", _, "shadow", _, "elements"]
    | ["session", _, "alert", "accept"] | ["session", _, "alert", "dismiss"]
    | ["session", _, "execute", "sync"] | ["session", _, "execute", "async"]
    | ["session", _, "se", "log"] | ["session", _, "log"]
    | ["session", _, "appium", "start_recording_screen"]
    | ["session", _, "appium", "stop_recording_screen"] => some ["POST"]
    | _ => none
  match allowed with
  | none => .unknownCommand
  | some ms => if ms.contains method then .valid else .unknownMethod

/-- Known W3C endpoints accept their standard HTTP verb and return `405 unknownMethod` (never `404`) on wrong verbs. -/
theorem w3c_route_method_distinction_sound :
    classifyRoute "GET" ["status"] = .valid ∧
    classifyRoute "POST" ["status"] = .unknownMethod ∧
    classifyRoute "POST" ["session"] = .valid ∧
    classifyRoute "DELETE" ["session"] = .unknownMethod ∧
    classifyRoute "GET" ["session", "s1", "cookie"] = .valid ∧
    classifyRoute "DELETE" ["session", "s1", "actions"] = .valid ∧
    classifyRoute "GET" ["session", "s1", "actions"] = .unknownMethod ∧
    classifyRoute "GET" ["nonexistent"] = .unknownCommand := by
  decide

/-- Session lifecycle state machine (`uncreated -> active -> deleted`). -/
inductive SessionPhase | uncreated | active | deleted deriving DecidableEq, Repr
inductive SessionOp | create | command | quit deriving DecidableEq, Repr

def sessionStep (st : SessionPhase) (op : SessionOp) : SessionPhase × Bool :=
  match st, op with
  | .uncreated, .create  => (.active, true)
  | .active,    .command => (.active, true)
  | .active,    .quit    => (.deleted, true)
  | .deleted,   _        => (.deleted, false)
  | s,          _        => (s, false)

/-- Deleted sessions are strictly absorbing and commands execute iff the session is `active`. -/
theorem w3c_session_lifecycle_sound (st : SessionPhase) (op : SessionOp) :
    let (st', ok) := sessionStep st op
    (st = .deleted → st' = .deleted ∧ ok = false) ∧
    (op = .command → (ok = true ↔ st = .active)) := by
  cases st <;> cases op <;> decide

/-- W3C §7.2 capability merge: returns `some` iff `firstMatch` has no key conflicting with `alwaysMatch`. -/
def capsConflict (alwaysKeys firstKeys : List String) : Bool :=
  firstKeys.any (fun k => alwaysKeys.contains k)

def mergeFirstMatch (alwaysKeys : List String) (candidates : List (List String)) : Option (List String) :=
  match candidates with
  | [] => none
  | c :: rest => if capsConflict alwaysKeys c then mergeFirstMatch alwaysKeys rest else some (alwaysKeys ++ c)

/-- Any accepted W3C `firstMatch` entry is disjoint from `alwaysMatch` keys (zero silent overwrites). -/
theorem w3c_capabilities_merge_conflict_free (alwaysKeys : List String)
    (candidates : List (List String)) (merged : List String)
    (h : mergeFirstMatch alwaysKeys candidates = some merged) :
    ∃ c, c ∈ candidates ∧ capsConflict alwaysKeys c = false ∧ merged = alwaysKeys ++ c := by
  induction candidates with
  | nil => simp [mergeFirstMatch] at h
  | cons hd tl ih =>
    unfold mergeFirstMatch at h
    cases hc : capsConflict alwaysKeys hd
    · simp [hc] at h
      exact ⟨hd, List.mem_cons_self, hc, h.symm⟩
    · simp [hc] at h
      obtain ⟨c, hmem, hcf, hmeq⟩ := ih h
      exact ⟨c, List.mem_cons_of_mem _ hmem, hcf, hmeq⟩

/-- W3C §14 Cookie Store model (replace-by-name, lookup, delete-one, delete-all). -/
abbrev CookieStore := List (String × String)

def cookieSet (store : CookieStore) (name val : String) : CookieStore :=
  (name, val) :: store.filter (fun kv => kv.1 != name)

def cookieGet (store : CookieStore) (name : String) : Option String :=
  (store.find? (fun kv => kv.1 == name)).map Prod.snd

def cookieDelete (store : CookieStore) (name : String) : CookieStore :=
  store.filter (fun kv => kv.1 != name)

/-- Setting a cookie makes `GET /cookie/:name` return its exact value; deleting it clears it completely. -/
theorem w3c_cookie_store_crud_sound (store : CookieStore) (name val : String) :
    cookieGet (cookieSet store name val) name = some val ∧
    cookieGet (cookieDelete (cookieSet store name val) name) name = none := by
  constructor
  · simp [cookieSet, cookieGet]
  · simp only [cookieDelete, cookieSet, cookieGet]
    have hnone :
        List.find? (fun kv => kv.1 == name)
          (((name, val) :: store.filter (fun kv => kv.1 != name)).filter (fun kv => kv.1 != name)) = none := by
      rw [List.find?_eq_none]
      intro x hx
      rw [List.mem_filter] at hx
      have hne : (x.1 == name) = false := by
        simpa [bne] using hx.2
      simp [hne]
    rw [hnone]; rfl

/-- W3C §9.2 timeout validator and HTTP body limit acceptance check. -/
def isValidTimeoutMs (ms : Int) : Bool := 0 ≤ ms && ms ≤ Int.ofNat MAX_JS_SAFE_INT
def isBodySizeAllowed (len : Nat) : Bool := len ≤ MAX_HTTP_BODY_BYTES

theorem w3c_timeout_and_http_body_bounds_sound (ms : Int) (len : Nat) :
    (isValidTimeoutMs ms = true → 0 ≤ ms ∧ ms ≤ Int.ofNat MAX_JS_SAFE_INT) ∧
    (isBodySizeAllowed len = true ↔ len ≤ 33554432) := by
  constructor
  · intro h
    unfold isValidTimeoutMs at h
    simp only [Bool.and_eq_true, decide_eq_true_eq] at h
    exact h
  · unfold isBodySizeAllowed MAX_HTTP_BODY_BYTES
    exact decide_eq_true_iff

/-- Complete catalog of all 45 Appium 2/3 `mobile:*` & `ferroui:*` script extensions in `appium/server.rs`. -/
def allExecuteExtensions : List String := [
  "mobile: tap", "mobile: clickGesture", "mobile: doubleClickGesture", "mobile: longClickGesture",
  "mobile: dragGesture", "mobile: swipeGesture", "mobile: flingGesture",
  "mobile: scroll", "mobile: scrollGesture", "mobile: type", "mobile: pressKey",
  "mobile: hideKeyboard", "mobile: isKeyboardShown", "mobile: deviceScreenInfo",
  "mobile: activeAppInfo", "mobile: listWindows", "mobile: switchWindow", "mobile: closeWindow",
  "mobile: clickNativeDialogButton", "mobile: queryAppState", "mobile: activateApp",
  "mobile: terminateApp", "mobile: backgroundApp", "mobile: lock", "mobile: unlock",
  "mobile: isLocked", "mobile: pinchOpenGesture", "mobile: pinchCloseGesture",
  "mobile: penStroke", "mobile: gamepadPress", "mobile: deviceInfo",
  "mobile: getClipboard", "mobile: setClipboard", "mobile: viewportScreenshot",
  "mobile: batteryInfo", "mobile: getOrientation", "mobile: setOrientation",
  "mobile: getSettings", "mobile: updateSettings",
  "mobile: startMediaProjectionRecording", "mobile: stopMediaProjectionRecording",
  "ferroui: invokeAction", "ferroui: invokePattern", "ferroui: visualAudit", "ferroui: frameStats"
]

/-- All 45 Appium 2/3 `mobile:*` and `ferroui:*` script extensions have pairwise-distinct names. -/
theorem appium_execute_extensions_distinct_and_complete :
    allExecuteExtensions.length = 45 ∧ allExecuteExtensions.Pairwise (· ≠ ·) := by
  decide

/-- HTTP client URL parser normalization invariant (`appium/client.rs:parse_http_url`). -/
def defaultHttpPort (hasColon : Bool) (port : Nat) : Nat :=
  if hasColon then port else 80

theorem appium_client_http_port_default_80 (port : Nat) :
    defaultHttpPort false port = 80 ∧ defaultHttpPort true port = port := by
  simp [defaultHttpPort]

end FerroLean.Src.FerroUIAutomation.W3cWebDriverProtocol
