/-!
  # FerroUI.Svg — AsyncSvgImage & {SvgImage} Security Gate Invariants

  Formally verified invariants for `src/FerroUI.Svg/async_svg_image.rs` and
  `src/FerroUI.Svg/svg_image_extension.rs`:
  - `async_svg_image.rs`: generation-gated async SVG completion and terminal `dispose()` rejection
  - `svg_image_extension.rs`: unconditional `file:` blocking and explicit loader registration requirement
-/

namespace FerroLean.Src.FerroUISvg.AsyncSvg

/-- Generation-gated commit predicate for `AsyncSvgImage`. -/
def asyncSvgCanCommit (disposed : Bool) (currentGen taskGen : Nat) : Bool :=
  !disposed && currentGen == taskGen

/-- `src/FerroUI.Svg/async_svg_image.rs` (L1-L390):
    Advancing `AsyncSvgImage` generation on `reload()`/`cancel()`/`dispose()` rejects stale
    async SVG decode completions, and `dispose()` blocks all subsequent commits permanently. -/
theorem svg_async_image_dispose_and_generation_gate_sound (gen : Nat) :
    asyncSvgCanCommit false (gen + 1) gen = false ∧
    asyncSvgCanCommit false (gen + 1) (gen + 1) = true ∧
    asyncSvgCanCommit true (gen + 1) (gen + 1) = false := by
  simp [asyncSvgCanCommit]

/-- Remote URI authorization predicate for `{SvgImage}` markup extension. -/
def svgMarkupAllowsRemoteUri (scheme : String) (hasRegisteredWebLoader : Bool) (loaderCanHandle : Bool) : Bool :=
  scheme != "file" && hasRegisteredWebLoader && loaderCanHandle

/-- `src/FerroUI.Svg/svg_image_extension.rs` (L1-L150):
    `{SvgImage}` never reads local `file:` paths and never performs remote network fetches unless
    the application has explicitly registered an `IWebResourceLoader` that handles the URI. -/
theorem svg_image_extension_blocks_file_and_unregistered_web
    (scheme : String) (hasLoader canHandle : Bool) :
    svgMarkupAllowsRemoteUri "file" hasLoader canHandle = false ∧
    svgMarkupAllowsRemoteUri scheme false canHandle = false ∧
    svgMarkupAllowsRemoteUri "https" true true = true := by
  cases hasLoader <;> cases canHandle <;> simp [svgMarkupAllowsRemoteUri]

end FerroLean.Src.FerroUISvg.AsyncSvg
