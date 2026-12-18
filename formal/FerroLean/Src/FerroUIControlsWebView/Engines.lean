/-!
  # FerroLean.Src.FerroUIControlsWebView.Engines
-/

namespace FerroLean.Src.FerroUIControlsWebView.Engines

def parseWire : List Char → Except (List Char) (List Char)
  | 'v' :: rest => .ok rest
  | 'e' :: rest => .error rest
  | _ => .error []

theorem webview_bridge_tagged_result_disjoint_roundtrip (p : List Char) :
    parseWire ('v' :: p) = .ok p ∧
    parseWire ('e' :: p) = .error p ∧
    parseWire [] = .error [] ∧
    ('v' :: p) ≠ ('e' :: p) := by
  refine ⟨rfl, rfl, rfl, ?_⟩
  intro h
  injection h with hc
  exact Bool.noConfusion (by simp at hc : false = true)

/-- Android WebView frame producer constants (`android_frames.rs` + `FrameHost.java`). -/
def androidWebViewSourceId : Nat := 0x57454256
def androidFramePollMs : Nat := 8
def androidSharedGlContextThreshold : Nat := 2 ^ 32
def androidFrameDrawnCallbackId : Nat := 20

def supportsSharedGlContext (ctxId : Nat) (hasSharedGlHandle : Bool) : Bool :=
  decide (ctxId ≥ androidSharedGlContextThreshold) && hasSharedGlHandle

/-- `android_frames.rs`: shared GL texture import requires BOTH a 64-bit high-word context
    id (`>= 2^32`) and `SHARED_GL_TEXTURE` capability, with positive 8ms poll interval and
    non-zero `"WEBV"` frame source tag. -/
theorem android_frames_shared_gl_context_and_poll_invariants (ctxId : Nat) (hasHandle : Bool) :
    androidWebViewSourceId = 0x57454256 ∧
    0 < androidFramePollMs ∧
    androidFrameDrawnCallbackId = 20 ∧
    (supportsSharedGlContext ctxId hasHandle = true ↔
      ctxId ≥ androidSharedGlContextThreshold ∧ hasHandle = true) := by
  refine ⟨rfl, by decide, rfl, ?_⟩
  unfold supportsSharedGlContext
  cases hasHandle <;> simp

/-- Exact pointer-kind, pointer-device, button-mask, meta-mask, and Android keycode mapping
    shared between `android_input.rs` and `FrameHost.java`. -/
def pointerKindCodes : List Nat := [0, 1, 2, 3, 4, 5, 6]
def pointerDeviceCodes : List Nat := [0, 1, 2]
def buttonBitMasks : List Nat := [1, 2, 4]
def metaBitMasks : List Nat := [0x1, 0x2, 0x1000, 0x10000]

def androidPageDim (raw : Nat) : Nat :=
  if raw < 1 then 1 else raw

def androidAlphaKeyCode (offsetFromA : Nat) : Nat := 29 + offsetFromA
def androidDigitKeyCode (offsetFrom0 : Nat) : Nat := 7 + offsetFrom0

/-- `android_input.rs` <-> `FrameHost.java`: pointer kinds (`0..6`), device kinds (`0..2`),
    non-overlapping button bitmasks (`1, 2, 4`) and meta bitmasks (`0x1, 0x2, 0x1000, 0x10000`),
    disjoint digit (`7..16`) vs letter (`29..54`) keycodes, and strictly positive clamped page dims. -/
theorem android_input_frame_host_protocol_and_keycodes
    (w h dIdx aIdx : Nat) (hd : dIdx ≤ 9) (ha : aIdx ≤ 25) :
    pointerKindCodes.length = 7 ∧
    pointerDeviceCodes.length = 3 ∧
    (1 &&& 2 = 0 ∧ 1 &&& 4 = 0 ∧ 2 &&& 4 = 0) ∧
    (0x1 &&& 0x2 = 0 ∧ 0x1 &&& 0x1000 = 0 ∧ 0x1 &&& 0x10000 = 0 ∧
     0x2 &&& 0x1000 = 0 ∧ 0x2 &&& 0x10000 = 0 ∧ 0x1000 &&& 0x10000 = 0) ∧
    androidDigitKeyCode dIdx < androidAlphaKeyCode aIdx ∧
    androidAlphaKeyCode aIdx ≤ 54 ∧
    1 ≤ androidPageDim w ∧
    1 ≤ androidPageDim h := by
  refine ⟨rfl, rfl, by decide, by decide, ?_, ?_, ?_, ?_⟩
  · unfold androidDigitKeyCode androidAlphaKeyCode; omega
  · unfold androidAlphaKeyCode; omega
  · unfold androidPageDim; by_cases hw : w < 1 <;> simp [hw] <;> omega
  · unfold androidPageDim; by_cases hh : h < 1 <;> simp [hh] <;> omega

/-- WebView target family modeled for `engines/mod.rs` and `engines/bridge.rs`. -/
inductive WebViewTarget where
  | wasmUnknown
  | wasmEmscripten
  | windows
  | nativeOther
  deriving DecidableEq

def usesBrowserIframeEngine : WebViewTarget → Bool
  | .wasmUnknown | .wasmEmscripten => true
  | .windows | .nativeOther => false

def usesBridgeDeliverScript : WebViewTarget → Bool
  | .nativeOther => true
  | .wasmUnknown | .wasmEmscripten | .windows => false

/-- `engines/mod.rs` + `engines/bridge.rs` (#555): every `wasm32` target (both
    `wasm32-unknown-unknown` and `wasm32-unknown-emscripten`) enables the browser
    iframe engine and skips script-based message delivery, while Windows also
    skips script delivery without enabling the browser iframe engine. -/
theorem wasm32_browser_engine_target_selection (t : WebViewTarget) :
    usesBrowserIframeEngine .wasmUnknown = true ∧
    usesBrowserIframeEngine .wasmEmscripten = true ∧
    usesBrowserIframeEngine .windows = false ∧
    usesBrowserIframeEngine .nativeOther = false ∧
    (usesBrowserIframeEngine t = true → usesBridgeDeliverScript t = false) ∧
    (usesBridgeDeliverScript t = true ↔ t = .nativeOther) := by
  refine ⟨rfl, rfl, rfl, rfl, ?_, ?_⟩
  · cases t <;> decide
  · cases t <;> decide

end FerroLean.Src.FerroUIControlsWebView.Engines
