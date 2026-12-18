# PDFium for the PDF control

The PDF control of FerroUI (`ferroui-controls-pdf`, #285) uses [PDFium](https://pdfium.googlesource.com/pdfium/)
(BSD 3-Clause) to parse a document and interpret its content streams. PDFium does not draw the
pages for display: the control reads the page objects (paths, text, images, shadings and form
XObjects) and draws them through the FerroUI drawing context, so every render backend draws them
on the GPU. PDFium's own raster is used only as the reference image of the pixel tests.

This folder holds what FerroUI changes in PDFium and which revision it builds. PDFium's sources
are not copied into this repository: the CI workflow `.github/workflows/pdfium.yml` checks out the
pinned revision, applies the patch and builds a static library for each platform.

| File | What it is |
|------|------------|
| `REVISION` | The PDFium branch and commit, and the tag of the GitHub release that holds the built libraries. |
| `patches/0001-read-only-getters.patch` | The read-only patch: `public/fpdf_ferroui.h` and `fpdfsdk/fpdf_ferroui.cpp`, listed in two `BUILD.gn` files. |

## The read-only patch

PDFium's public API describes paths, text, images and form XObjects, but some of what a renderer
needs stays inside PDFium. The patch adds getters for it, under the prefix `FPDFFerroUI_`:

| Data | Functions | Why the public API is not enough |
|------|-----------|----------------------------------|
| Blend mode and constant alpha of a page object | `FPDFFerroUI_PageObj_GetBlendMode`, `FPDFFerroUI_PageObj_GetAlpha` | There is a setter for the blend mode and no getter; the alpha of a shading object or a form XObject is not returned. |
| Soft masks (`SMask` of the graphics state) | `FPDFFerroUI_PageObj_OpenSoftMask`, `FPDFFerroUI_SoftMask_*` | Not exposed. The mask group is parsed as PDFium's renderer parses it, and its objects are read with the usual page object functions. |
| Shadings (shading objects and shading patterns) | `FPDFFerroUI_PageObj_GetShading`, `FPDFFerroUI_PageObj_GetShadingMatrix`, `FPDFFerroUI_Shading_*` | Not exposed. Axial and radial shadings return their coordinates, domain, extension and their colours sampled from the shading functions, which become GPU gradients. |
| Glyphs of a text object | `FPDFFerroUI_TextObj_OpenGlyphs`, `FPDFFerroUI_Glyphs_*` | `FPDFFont_GetGlyphPath` maps a Unicode value back to a glyph, which loses glyphs without a Unicode mapping; these return each glyph as PDFium's text renderer positions it, with its outline and glyph index. |
| Clip paths: fill rule and text clips | `FPDFFerroUI_ClipPath_GetFillMode`, `FPDFFerroUI_ClipPath_CountTexts`, `FPDFFerroUI_ClipPath_GetText` | `FPDFClipPath_*` returns the segments of a clip path but neither its fill rule (`W` or `W*`) nor the text objects that clip (text render modes 4 to 7). |
| Image masks | `FPDFFerroUI_ImageObj_IsStencilMask`, `FPDFFerroUI_ImageObj_GetMaskBitmap` | `FPDFImageObj_GetBitmap` ignores an image's soft mask; `FPDFImageObj_GetRenderedBitmap` applies it only by rendering on the CPU. |
| Annotation appearances | `FPDFFerroUI_Annot_OpenAppearance`, `FPDFFerroUI_Appearance_*` | `FPDFAnnot_GetObjectCount` parses the appearance stream only after resetting its `Matrix` in the document; these parse it unchanged and return the matrix that places it in the annotation's rectangle. |

Every function only reads. None changes the document, a page, a page object or what another PDFium
function returns. Where PDFium's renderer loads something lazily before it draws (the functions of
a shading pattern, the content of a soft mask group), the getters load it the same way.
`scripts/pdfium/apply_patch.py --verify`, which CI runs, rejects a patch that removes a line, changes
a file other than the two new ones, or adds anything to the `BUILD.gn` files but the two new names.

## Applying it

```sh
python3 scripts/pdfium/apply_patch.py <pdfium-checkout>          # checks the commit, then applies
python3 scripts/pdfium/apply_patch.py <pdfium-checkout> --check  # only checks
python3 scripts/pdfium/apply_patch.py --verify                   # the read-only check, no checkout
```

Applying is idempotent. The checkout must be at the commit in `REVISION`.

## The built libraries

`.github/workflows/pdfium.yml` runs `scripts/pdfium/build.py` for each target: `checkout` (depot_tools'
`gclient`, the pinned commit, shallow), `build` (the patch, `gn gen`, `ninja pdfium`) and `package`. The
gn arguments are `pdf_enable_v8=false pdf_enable_xfa=false is_component_build=false
pdf_is_complete_lib=true`, a release build without symbols, with the platform's C++ library
(`use_custom_libcxx=false`). `python3 scripts/pdfium/build.py gn-args <target>` prints them.

| Target | Runner |
|--------|--------|
| `aarch64-apple-darwin`, `x86_64-apple-darwin` | macOS |
| `aarch64-apple-ios`, `aarch64-apple-ios-sim` | macOS |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | Windows |
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` (Chromium's arm64 sysroot) | Linux |
| `aarch64-linux-android`, `x86_64-linux-android` | Linux |

Each target gives `<release>-<target>.tar.gz` and its `.sha256`: `lib/` (`libpdfium.a`, or
`pdfium.lib`), `include/` (the public headers with `fpdf_ferroui.h`), `pdfium.link` (the system
libraries of the target), `REVISION` and PDFium's `LICENSE`. The archive is reproducible: entries
in a fixed order, without time stamps. With the input `publish`, the workflow uploads the archives
and a `SHA256SUMS` file to the release `release` of `REVISION` (a pre-release); without it they stay
workflow artifacts for 30 days.

PDFium's build bundles C and C++ libraries (FreeType, libjpeg-turbo, zlib, ICU, lcms2, OpenJPEG,
Abseil, PartitionAlloc) whose global symbols other libraries of the same binary define as well; Skia
carries its own libjpeg-turbo, FreeType, zlib and ICU. The build script of `ferroui-pdfium-sys`
therefore links a renamed copy of the library: every global symbol it defines, except PDFium's C
API (`FPDF*`, `FORM_*`, `FSDK_*`), gets the prefix `ferroui_pdfium_`, in its definitions and in the
references between PDFium's own objects. The names come from the symbol table of every object of
the archive (and its index). ELF and Mach-O libraries are renamed with `llvm-objcopy
--redefine-syms` (rustup's `rust-objcopy`, or `FERROUI_PDFIUM_OBJCOPY`); COFF libraries by the
build script itself, which appends the new names to each object's string table and writes both
linker members again, because llvm-objcopy drops the empty file-name record of the NASM objects
of libjpeg-turbo's SIMD code and leaves their symbol tables unreadable. The copy is read back
object by object: a global definition left unrenamed, a renamed name referenced but defined
nowhere, or an unreadable object is a build error. PDFium's code and the archives stay as built;
on Windows, names that a linker directive of an object names keep theirs, in definitions and
references alike.

The workflow runs only when started by hand (`workflow_dispatch`, optionally for a list of targets)
or called by another workflow (`workflow_call`), never on a pull request. The browser target
(`wasm32-unknown-emscripten`) is not built yet: PDFium's build has no Emscripten toolchain, and
adding one means patching its build files beyond the read-only patch.

The Windows targets use the dynamic C runtime (`/MD`), as Rust binaries do, in debug builds too:
Chromium's build gives desktop Windows the static one (`/MT`), and objects of both runtimes in one
link fail (LNK2038, LNK2005). `build.py` switches the default of `build/config/win/BUILD.gn`
(Chromium's build configuration, not PDFium's sources) from `static_crt` to `dynamic_crt` before
`gn gen`, and stops if that block changed. The archives of release `pdfium-7533-ferroui1` for the
two Windows targets were republished with it (same tag: the PDFium commit and the patch are
unchanged).

Open point for the validation: the C++ runtime the Android build links (`c++_shared`).

## Moving to a new revision

1. Change `branch` and `commit` in `REVISION`, and give `release` a new tag.
2. Run `apply_patch.py <checkout> --check` on a checkout of the new commit; regenerate the patch if
   the `BUILD.gn` context moved, and adjust `fpdf_ferroui.cpp` to renamed internals.
3. Run the workflow `pdfium.yml` by hand; it publishes the libraries under the new tag.
4. Update the expected archive digests in `src/FerroUI.Pdfium.Sys/pdfium-archives.txt`.

## License

PDFium is under the BSD 3-Clause license (and parts under other permissive licenses; see
`LICENSE` and `third_party/` in PDFium). The two files the patch adds are offered under PDFium's
license, as their headers say, so that they can be proposed upstream unchanged. The built archives
carry PDFium's `LICENSE` file.
