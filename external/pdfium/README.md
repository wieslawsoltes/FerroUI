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
