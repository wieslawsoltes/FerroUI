# Text layout performance

Where the time of text layout goes in FerroUI, how four other text stacks avoid it, and the plan
to change the algorithms (not to tune the current ones). Part of #644. The measurements are local
(`tests/FerroUI.Benchmarks`, `TextPipelineBenchmark`); nothing here runs in CI.

## 1. The case

The gauntlet (`samples/GauntletBenchmark`) lays out about 5,100 texts a frame and changes the
content width in every frame, so every wrapped text wraps again. The comparison and egui draw it
at 55 and 53 frames a second on the same machine; FerroUI at about 20. Text layout is about 20 % of
the UI thread there, and making and drawing glyph runs a large part of the render thread.

## 2. The stages, measured

`TextPipelineBenchmark` lays out the texts of the gauntlet with the real shaper (HarfBuzz), font
manager and render interface (Skia), stage by stage. Apple M3 Pro, `release`, 7 iterations; the
time of one operation over the whole corpus (Card: 500 card bodies of 22 to 38 words; Label:
2,000 short labels; Article: 12 paragraphs of 400 to 700 words).

| Stage | Card | per text | Label | Article |
|---|---|---|---|---|
| UAX #14 break opportunities alone | 2.34 ms | 4.7 us | 0.33 ms | 0.88 ms |
| Layout from nothing (shaping, breaking, lines) | 23.5 ms | 47 us | 6.17 ms | 8.62 ms |
| Layout at the same width, shaped runs cached | 7.22 ms | 14.4 us | 1.47 ms | 2.63 ms |
| Layout at the next width of a sweep, runs cached | 7.09 ms | 14.2 us | 1.45 ms | 2.65 ms |
| The same and the glyph runs of the lines | 7.14 ms | 14.3 us | 1.51 ms | 2.67 ms |
| A text block measured at the next width | 7.85 ms | 15.7 us | 1.97 ms | 2.70 ms |

What it shows:

- Shaping is cached (`TextRunCache`), but everything after it is done again for every layout,
  at a new width and at the same one alike: a layout at the width it had costs as much as one at
  a new width.
- A third of a cached layout of a card (4.7 of 14.4 us) is finding the UAX #14 break
  opportunities again, from the start of every line and of every run (`find_wrap_length`).
- The rest is building the lines: every wrapped line splits its shaped runs (two new buffers and
  two new runs), and builds a line, its bidi order, its metrics and the glyph runs whose ink bounds
  the metrics read (`create_line_metrics`), about 14 allocations a line.
- The glyph runs cost nothing extra in the fourth row because the layout has already made them.
- For comparison, Pretext's `layout` takes about 0.19 us for a text of this size (JavaScript),
  70 times less: it only adds up widths it measured once.

### 2.1 The same texts in other libraries

`tests/FerroUI.Text.Comparison` lays out the same corpora with the same font (Roboto Regular,
14 px) in FerroUI, parley 0.12, cosmic-text 0.19 and epaint 0.37; one operation lays out every
text of the corpus (5 iterations, `release`). FerroUI, parley and cosmic-text break all 500 card
bodies into the same lines at 240 px; epaint, whose breaking is heuristic, differs on 22.

| Scenario | Corpus | FerroUI | parley | cosmic-text | epaint |
|---|---|---|---|---|---|
| From nothing | Card | 22.1 ms | 14.0 ms | 20.1 ms | 12.9 ms |
| Wrapped again at the next width | Card | 4.58 ms | 0.73 ms | 1.66 ms | 14.1 ms |
| Laid out again at the same width | Card | 4.57 ms | 0.69 ms | 0.02 ms | 0.06 ms |
| Wrapped again at the next width | Article | 3.21 ms | 0.46 ms | 0.94 ms | 8.44 ms |
| Wrapped again at the next width | Label | 3.76 ms | 0.86 ms | 1.31 ms | 17.9 ms |

parley wraps a shaped paragraph again six to seven times faster than FerroUI, with the same
lines: the target of step 3. cosmic-text and epaint answer an unchanged width from what they
kept (a buffer that is not dirty, a cached galley): the target of steps 1 and 2. epaint shapes
again at every new width.

## 3. How the others do it

### The comparison

Its own engine on HarfRust, `icu_segmenter` and `unicode-bidi`. It wins mostly by not doing the
work when the width changes.

1. **Width holds.** The greedy line breaker records, for the lines it made, the range of widths
   over which breaking again would give the same lines: from the widest line without its trailing
   white space, up to the narrowest width at which some line would take the next word
   (`line_hold.rs`, `Wrapping::greedy_limits` in `line_breaker.rs`). Inside the hold a new width
   only aligns the lines again (free for start-aligned text) and the layout keeps its identity.
   Tests compare a held layout with a new one at quarter-pixel steps (`tests/text_engine/width_hold.rs`).
2. **Measure holds.** A text node reports the range of constraints over which its size holds;
   box, flex and padding nodes intersect the ranges of their children
   (`ConstraintsHold`, `NodeCache::get_measurement`). A card whose texts do not wrap again is not
   measured at all.
3. **Relayout without shaping.** Outside the hold, the new layout reuses the glyphs the old one
   shaped and redoes only linear passes: prefix sums of cluster advances (a width of a range is one
   subtraction), break opportunities (a table for ASCII), greedy breaking (`TextLayouter::relayout`).
4. **Rarely shaping at all.** Plain left-to-right text is laid out from the font's tables
   (cmap, advances, single substitutions, pair kerning), proven equal to HarfRust per font; words
   are cached after their second use (`word_cache.rs`, admission on the second sighting).
5. **Caches with admission.** 1,024 texts with two widths each; a text that changes in place
   (a ticker) is admitted only when it comes back; entries age out after 120 passes.
6. **Rendering.** Glyph runs are cached by a key holding the layout's identity, which survives
   alignment, so they hit while the width animates; long runs keep their quads on the GPU.

### Pretext (`src/analysis.ts`, `src/layout.ts`, `src/line-break.ts`)

1. **Prepare once, lay out by arithmetic.** `prepare` segments the text (a word pass, then merge
   passes that apply the line breaking rules), measures every segment once and stores parallel
   arrays: widths, two end-of-line widths (one to fit, one to paint), break kinds, grapheme
   advances for long words. `layout(width)` is one greedy pass over the segments, about 5 ns a
   segment, with no measuring and no strings.
2. **Break rules at prepare time.** After the merge passes every boundary is a legal break; the
   loop needs no table.
3. **Hanging white space** has a fit width of zero.
4. **Accuracy.** Measuring words apart loses kerning across their boundaries; their browser sweep
   matches exactly, long corpora are off by a line at some widths. FerroUI shapes paragraphs whole
   and cuts lines out of them, so it does not have to take that loss.
5. **Line APIs without lines.** `walkLineRanges`, `layoutNextLineRange` (a width per line),
   `measureLineStats`, `measureNaturalWidth`.

### parley (`parley/src/layout`)

1. Shapes and analyses a paragraph once (ICU4X segmentation, its own bidi), whole runs through
   HarfRust, so kerning across spaces is kept.
2. `Layout::break_all_lines(width)` walks precomputed advances of unbreakable units, without
   shaping and, in steady state, without allocating; alignment is an offset a line.
3. Lines are ranges into flat arrays of characters, clusters and glyphs; glyph positions are made
   only to draw.

### egui (`crates/epaint/src/text`) and cosmic-text

1. egui lays out a text once a frame and caches the result by a hash of the whole job, width
   included (rounded to whole points), keeping what was used this frame or the last. A new width
   shapes again; it wins by doing one layout a label a frame, a fast path for text that fits on
   one line, and keeping the tessellated mesh with the layout.
2. cosmic-text shapes a line word by word after UAX #14 segmentation and wraps again without
   shaping (`Buffer::set_size`), writing every glyph out again.

## 4. The plan

In order of what it saves in the gauntlet; each step keeps the result identical to a layout made
from nothing (the existing wrap characterization, split and line tests, and new sweep tests), is
measured with `TextPipelineBenchmark` and the frame gate, and is a documented deviation where it
changes behavior upstream defines.

1. **Width holds for text layouts.** The wrapping loop records the range of widths over which its
   lines stay the same (the widest line without trailing white space; the narrowest width at
   which a line would take the next unit). `TextBlock` keeps its layout for any width inside the
   range (extends section 9.7 of desktop-performance.md, which keeps a layout only for narrower
   widths), and a sweep test checks it against a new layout at quarter-pixel steps.
2. **Measure holds in layout.** A layoutable may report the range of available widths over which
   its desired size holds; `TextBlock` reports its text's hold; `Border`, `Decorator`, a vertical
   `StackPanel` and pixel or auto `Grid` columns intersect their children's ranges. An element
   whose measure is valid and whose new available width is inside its hold returns its desired
   size without `MeasureOverride`. Opt-in per type, so a control that relies on being measured at
   every constraint is unchanged.
3. **Prepared paragraphs.** The break opportunities of a shaped run are found once and kept
   with its cluster advances (beside the prefix sums of `ShapedBuffer`); wrapping becomes a search
   over cumulative advances at break positions; lines are ranges of the shaped paragraph, made
   into line objects on demand; ink bounds (and with them the glyph runs) are computed when drawn
   or asked for, not to measure. A public API in `ferroui-base` (`PreparedParagraph`: prepare,
   layout at a width, line ranges, natural width, line count) serves `TextBlock`, `RichTextBlock`,
   `SelectableTextBlock`, `TextPresenter`, `FormattedText` and applications.

   Done:
   - **Ink when asked for.** A line measures its ink bounds, extent and overhangs at the first
     read (`TextLineImpl::measure_ink`), and a layout its own from them (`LayoutInk`). The ink
     needs the platform glyph run of every run, so a layout that is only measured makes none.
     The values are those of the lines as they were laid out: a layout measures its ink before
     it trims or justifies a line, whose ink then changes. A line that was disposed no longer
     measures (its runs are released) and reports no ink.
   - **Glyph runs across layouts.** The lines now make their platform glyph runs after the
     layout, so the run cache takes them later: from the lines of the last layout when the next
     layout starts, and when a layout is let go (`keep_drawn_glyph_runs`).
   - **`PreparedParagraph`** (public, `ferroui-base`): prepare a text, then `layout`, `lines`,
     `line_count`, `height` at a width and `natural_width`. It shapes once and keeps the layout
     for any width inside its hold when the lines do not move with the width. The text formatter
     makes its lines, so they are the lines of a new `TextLayout` at that width (a sweep test
     compares them in the three wrapping modes).

   Left, until a measurement asks for it: lines as ranges without line objects. Wrapping reads
   the glyphs of each line and the break table, so what a new width still costs is the split runs
   and the line objects. The controls keep their own run cache and width
   hold and do not use `PreparedParagraph`; moving them to it changes no result by itself.
4. **Cache fixes.** `SelectableTextBlock` passes no run cache (it shapes on every layout);
   `TextBlock` drops its shaped runs on a foreground or decoration change, which do not change
   shaping.

   Done for the first: a `SelectableTextBlock` gives its layouts the run cache of the text block
   (`TextBlock::text_run_cache`), which a change of the text, of the selection or of the brush of
   the selection invalidates, as every property the shaping is made of does; a layout with the
   foreground of a selection shapes without the cache, so no kept shaping holds those runs.

   Done for the second, for a plain text: `TextRunCache::restyle` replaces the cached runs with
   runs of the new foreground and decorations over the same glyphs. Each new run has a shaped
   buffer of its own (`ShapedBuffer::shared_view`), because a layout that still holds an old run
   disposes that buffer when it ends. A run a font fallback made keeps its typeface and scale,
   and the end of a line or a paragraph is kept as it is, since it draws nothing. The runs of
   inlines have styles of their own, so a text block with inlines still drops its shaping.
   The change only marks the cache (`TextRunCache::restyle_later`); the runs are restyled when
   the next layout takes the cache (`apply_style_change`). A text block that moves to another
   parent hears its foreground and its font change together: restyling at once made new runs
   that the font change then dropped (`InheritanceParent.text_moved` of the benchmarks).
5. **Stable glyph runs.** Lines cut at the same range of the same shaped run reuse their glyph
   runs, so the renderer's caches keyed by a run's identity keep hitting while the width moves.

   Covered for long texts by step 7: the lines of a layout give their platform glyph runs to the
   lines of the next layout that have the same glyphs, now also when those runs were made after
   the layout (step 3). A short text keeps no table of its lines: its layouts are shared
   (section 9.29 of desktop-performance.md), and a run that is laid out but not drawn no longer
   makes a platform glyph run at all.
6. **A shared text service.** The prepared paragraphs and their caches (key: text, properties
   and paragraph properties; admission of a changed text on its second use; ageing by layout
   pass) as a service any control or application uses, as the comparison's layout cache is.

   Done as `PreparedParagraph::shared`: one prepared paragraph for a text, its run properties and
   its paragraph properties, kept by the font manager from the second use of the text. Of the
   paragraphs nothing else holds, the ones used last stay (512 paragraphs, 1 MB of text), aged by
   use rather than by layout pass, because the text layer has no hook into the layout pass. A
   change of the fonts lets all of them go. The font manager stores the set behind `Any`, so an
   application that never asks for a shared paragraph links none of it.

7. **Edits.** A text that is set again with a small change (a word of a paragraph replaced, a
   message that grows as it streams) is laid out again whole: one frame of the `paragraph` scene
   of the frame benchmarks (6,000 words of which one changes) costs 5.4 ms of UI time, shaping
   the whole paragraph (35 %), finding its break opportunities (26 %) and its shapeable runs
   (14 %) again. The layout keeps what the edit leaves as it was, each part identical to a layout
   made from nothing, which randomized tests check for every part against a fresh layout:
   - **Shaped runs.** The shaper records, for every glyph, whether the text may be cut and the
     pieces shaped apart at its cluster (HarfBuzz's unsafe-to-break and unsafe-to-concat flags,
     one bit a glyph in the shaped buffer). The new shaping of a run keeps the glyphs of the old
     one before the first and after the last such boundary around the changed range, and shapes
     the text between them with its context; a piece whose new edge glyphs are unsafe is widened
     and shaped again.
   - **Break opportunities.** The UAX #14 opportunities of a shaped text are a table of the
     shaped buffer. The table of the new text keeps the old opportunities before the changed
     range, up to the last one at a space between two ASCII letters or digits (a place no rule
     of the algorithm looks across: the rules that look back past one unit look for an opening,
     a quotation mark, a number or a mark that leans on its base), classifies the text from
     there, and takes the old opportunities again, shifted, from the first such place past the
     change that is an opportunity in both texts. A text without such a place is classified
     whole. The count of regional indicators (LB30a) is now that of one sequence, as the rule
     says, where an indicator alone earlier in the text paired the indicators of every later
     sequence the other way.
   - **Required breaks.** The text of a run was classified whole a second time to find its
     first required break. A break is required after a hard line break only (U+000A to U+000D,
     U+0085, U+2028 and U+2029), so the text is scanned for those characters
     (`LineBreakEnumerator::first_required`), in every layout, edited or not.
   - **Shapeable runs.** The length of text a typeface can shape was found a grapheme cluster
     at a time, with a search of the character map for every cluster. A printable ASCII
     character that an ASCII character follows is a cluster of its own, so a run of them is
     taken from two tables: the script and category of the 128 characters, and one bit for each
     of them in a typeface, set when its character map has a glyph (filled at the first use).
     Other text is taken cluster by cluster as before. Every layout of Latin text has this,
     edited or not.
   - **Directions.** The bidirectional algorithm ran over every paragraph: a class looked up
     for every character, then the rules. A left-to-right paragraph whose code units are all
     below U+0590 (the start of the Hebrew block) has no character of a right-to-left class
     and no embedding, override or isolate control, so every level is 0; such a paragraph is
     found by a scan of its code units and the algorithm is not run. A test compares the
     levels with those of the algorithm for random texts and checks the class of every
     character below U+0590. No character of it is asked for a change of level either
     (desktop-performance.md, section 9.148).
   - **Platform glyph runs of the lines.** The lines are made again (a line reads its own
     glyphs up to the one that does not fit: desktop-performance.md, section 9.149), and what a line costs is the glyph run of the renderer made
     for each of its runs: positions, bounds, and on the render thread a text blob the GPU text
     cache has not seen. The glyph storage a shaping fills has a number, and a shaped buffer
     made by an edit knows which glyphs of the storage before it its kept glyphs are. The run
     cache keeps the platform glyph runs of the lines of the last layout of its owner under the
     storage number and glyph range of each run; a line of the next layout whose run has the
     same range of the same storage, or a range the edit kept of the storage before, takes that
     glyph run in place of making one (same glyph indices, advances and offsets, same size and
     origin; a storage written since is told by its generation). The runs of the layout before
     are held for the time of one layout only, so between layouts the cache holds nothing the
     lines do not hold. The lines that an edit leaves take their glyph runs; the line of the
     edit, and lines whose wrapping moved, make theirs. Only a text the cache keeps a shaping
     of has its glyph runs kept: the kept shapings and the two tables of glyph runs are one
     allocation the cache makes with the first kept shaping and frees when it holds nothing,
     so the layout of a short text allocates and looks up nothing for this (the local gate
     measured 5 % more instructions on `trees::Propagation.font_family`, 2,000 short texts
     laid out again, while every text had a table; 0.5 % now).
   - **Paragraphs.** A paragraph is shaped as a text of its own, so an edit in one leaves the
     shaped runs of the others as they are, wherever they are in the text after it. The next
     layout takes them over at their new places: those before and after the changed range that
     start and end at the same required breaks and have the same properties in all their parts.
     A key in a text box shapes its paragraph again, a change of a selection with a foreground
     of its own those it goes through, and a line break or its removal the two at that place.
     Each paragraph of such a text has its characters for itself, so that a kept one does not
     hold the text before.
   - **Lines.** The lines of a kept paragraph are kept with it when the next layout has the same
     width and the same properties of a paragraph and neither trims nor justifies, and none of
     them has tab stops: a line that only moves in the text has another first index and nothing
     else. A layout that is let go leaves its lines to the cache then. Of an edited paragraph the
     lines before and after the change stay too, over the new glyphs (desktop-performance.md,
     section 9.150).
   The run cache of a text block and of a text box keeps the shaped runs of its previous text for
   this, and the comparison of the two texts (a common prefix and suffix, compared as memory) is
   the edit. A text of less than 256 units is laid out again whole.

   Measured on the `paragraph` scene (UI thread, a frame): 5.37 ms before, 3.80 ms with the
   shaped runs kept, 2.71 ms with the break opportunities kept as well, 1.84 ms with the scan
   for the first required break, 1.26 ms with the ASCII tables of the shapeable runs, 0.95 ms
   with the scan for a left-to-right paragraph, 0.69 ms with the platform glyph runs of the
   lines kept: an eighth of the time before. What is left is the shaping of the changed piece
   and the copy of the kept glyphs (40 %), the wrapping of the paragraph (31 %, of which the
   advance sums of the new glyphs are 14 %) and the making of the lines.

The cross-library comparison (`tests/FerroUI.Text.Comparison`: FerroUI, parley, cosmic-text and
epaint on the same font, corpus and widths) measures each step against the others.
