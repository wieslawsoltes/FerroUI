using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Linq;
using Avalonia.Media;
using Avalonia.Media.Fonts;
using Avalonia.Media.TextFormatting;

namespace FerroUI.Avalonia.Tests;

/// <summary>Shaped text: the glyphs of characters, runs of them, and lines that are cut.</summary>
internal static partial class Program
{
    private sealed class OneText(string text, TextRunProperties look) : ITextSource
    {
        public TextRun? GetTextRun(int index) => index < text.Length ? new TextCharacters(text.AsMemory(index), look) : null;
    }

    /// <summary>Cuts a line to its first characters, with a text of its own after them.</summary>
    private sealed class FirstCharacters(int count, TextRunProperties look) : TextCollapsingProperties
    {
        public override double Width => 0;
        public override TextRun Symbol { get; } = new TextCharacters("[more]", look);
        public override FlowDirection FlowDirection => FlowDirection.LeftToRight;
        public override TextRun[]? Collapse(TextLine line) => line.Length <= count ? null : CreateCollapsedRuns(line, count, TextFormatter.CreateSymbol(Symbol, FlowDirection));
    }

    private static string TextOf(IEnumerable<TextRun>? runs) => string.Concat((runs ?? []).Select(static run => run.Text.ToString()));

    private static void TestShapedText()
    {
        var look = new GenericTextRunProperties(Typeface.Default, 20, foregroundBrush: Brushes.Black);
        var typeface = Typeface.Default.GlyphTypeface;
        var glyphs = TextShaper.Current.ShapeText("Hello World", new TextShaperOptions(typeface, 20, culture: CultureInfo.InvariantCulture, fontFeatures: [FontFeature.Parse("kern=0")]));
        Assert(ReferenceEquals(TextShaper.Current, TextShaper.Current), "There is one shaper");
        Assert(glyphs.Text.ToString() == "Hello World" && glyphs is { Length: 11, IsLeftToRight: true, FontRenderingEmSize: 20 }, $"The text is shaped: {glyphs.Length} glyphs");
        Assert(glyphs[0].GlyphIndex == typeface.CharacterToGlyphMap['H'] && glyphs[0].GlyphAdvance > 0 && glyphs[10].GlyphCluster == 10, $"A glyph has its place: {glyphs[0]}");
        Assert(glyphs.Select(static one => one.GlyphIndex).SequenceEqual(glyphs.GlyphIndices.ToArray()) && ((IReadOnlyCollection<GlyphInfo>)glyphs).Count == 11, "The list and the numbers of the glyphs are the same");
        var (first, second) = glyphs.Split(5);
        Assert((first?.Text.ToString(), second?.Text.ToString()) == ("Hello", " World") && second![1].GlyphIndex == typeface.CharacterToGlyphMap['W'], $"A part is a buffer of its own: {first?.Text}|{second?.Text}");
        glyphs[1] = new GlyphInfo(glyphs[1].GlyphIndex, 1, 50);
        Assert(glyphs[1].GlyphAdvance == 50 && glyphs.Sum(static one => one.GlyphAdvance) > 50, "A glyph can be changed");
        try { _ = glyphs[11]; Assert(false, "There are 11 glyphs"); } catch (IndexOutOfRangeException) { }

        var run = new ShapedTextRun(TextShaper.Current.ShapeText("Hello", new TextShaperOptions(typeface, 20)), look);
        Assert(run.Length == 5 && run.Text.ToString() == "Hello" && ReferenceEquals(run.Properties, look) && ReferenceEquals(run.ShapedBuffer, run.ShapedBuffer), $"A run has its glyphs: {run.Length}");
        Assert(run.Size.Width > 20 && run.Baseline > 10 && Math.Abs(run.GlyphRun.Bounds.Width - run.Size.Width) < 0.01 && run.TextMetrics.FontRenderingEmSize == 20, $"A run has a size: {run.Size}, {run.Baseline}");
        Assert(run.TryMeasureCharacters(run.Size.Width / 2, out int fitting) && fitting is > 0 and < 5 && !run.TryMeasureCharacters(0, out _), $"The characters that fit are counted: {fitting}");
    }

    private static void TestShortenedLines()
    {
        var look = new GenericTextRunProperties(Typeface.Default, 20, foregroundBrush: Brushes.Black);
        var paragraph = new GenericTextParagraphProperties(look);
        TextLine Line(string text) => TextFormatter.Current.FormatLine(new OneText(text, look), 0, double.PositiveInfinity, paragraph)!;
        var line = Line("first/second/third/last");
        Assert(line.TextRuns[0] is ShapedTextRun known && ReferenceEquals(known.Properties, look) && TextOf(line.TextRuns) == "first/second/third/last", $"A line has shaped runs: {line.TextRuns[0]}");
        Assert(ReferenceEquals(line.GetTextBounds(0, 5)[0].TextRunBounds[0].TextRun, line.TextRuns[0]), "The bounds of a run name the run of the line");

        double width = line.Width * 0.7;
        string Cut(TextCollapsingProperties how) => TextOf(line.Collapse(how).TextRuns);
        const FlowDirection Flow = FlowDirection.LeftToRight;
        Assert(ReferenceEquals(line.Collapse(new TextTrailingCharacterEllipsis("~", line.Width + 100, look, Flow)), line), "A line that fits beside the ellipsis stays itself");
        Assert(new TextTrailingCharacterEllipsis("~", line.Width + 100, look, Flow).Collapse(line) is null, "A line that fits has no other runs");
        var end = Cut(new TextTrailingCharacterEllipsis("~~", width, look, Flow));
        Assert(end.StartsWith("first/sec") && end.EndsWith("~~"), $"The text of the ellipsis is the one that is given: {end}");
        var middle = Cut(new TextLeadingPrefixCharacterEllipsis("~", 5, width, look, Flow));
        Assert(middle.StartsWith("first~") && middle.EndsWith("last"), $"The characters before the ellipsis are as many as were asked for: {middle}");
        var path = Cut(new TextPathSegmentEllipsis("~", width, look, Flow));
        Assert(path.Contains('~') && path.EndsWith("last"), $"A path keeps its last part: {path}");
        Assert(TextOf(new TextTrailingCharacterEllipsis("~~", width, look, Flow).Collapse(line)) == end, "The runs of the ellipsis are those of the line");
        Assert(Cut(new FirstCharacters(6, look)) == "first/[more]", $"A class of the application says itself what is left: {Cut(new FirstCharacters(6, look))}");
        try { _ = new TextLeadingPrefixCharacterEllipsis("~", -1, width, look, Flow); Assert(false, "A prefix has no negative length"); } catch (ArgumentOutOfRangeException) { }

        var layout = new TextLayout("first/second/third/last", Typeface.Default, 20, Brushes.Black, textTrimming: new TextTrailingTrimming("~~", false), maxWidth: width);
        Assert(TextOf(layout.TextLines[0].TextRuns) == end, $"A layout cuts its lines with the text of its trimming: {TextOf(layout.TextLines[0].TextRuns)}");
    }

    /// <summary>A paragraph of an application: its lines are indented, and its tabs have a width.</summary>
    private sealed class Indented(TextRunProperties look, double indent, double tab) : TextParagraphProperties
    {
        public override FlowDirection FlowDirection => FlowDirection.LeftToRight;
        public override TextAlignment TextAlignment => TextAlignment.Left;
        public override double LineHeight => double.NaN;
        public override bool FirstLineInParagraph => true;
        public override TextRunProperties DefaultTextRunProperties => look;
        public override TextWrapping TextWrapping => TextWrapping.Wrap;
        public override double Indent => 5;
        public override double ParagraphIndent => indent;
        public override double DefaultIncrementalTab => tab;
    }

    /// <summary>Spreads the glyphs of a line to a width.</summary>
    private sealed class Spread(double width) : JustificationProperties
    {
        public override double Width => width;

        public override void Justify(TextLine line)
        {
            var run = (ShapedTextRun)line.TextRuns[0];
            var (glyphs, more) = (run.ShapedBuffer, (width - line.Width) / run.ShapedBuffer.Length);
            for (int i = 0; i < glyphs.Length; i++) glyphs[i] = new GlyphInfo(glyphs[i].GlyphIndex, glyphs[i].GlyphCluster, glyphs[i].GlyphAdvance + more, glyphs[i].GlyphOffset);
            run.GlyphRun.GlyphInfos = glyphs;
        }
    }

    /// <summary>What a class of an application says of a paragraph, and how it spreads a line.</summary>
    private static void TestParagraphsOfClasses()
    {
        var look = new GenericTextRunProperties(Typeface.Default, 20, foregroundBrush: Brushes.Black);
        TextLine Line(string text, double indent = 0, double tab = 0, TextLine? before = null, double width = double.PositiveInfinity)
            => TextFormatter.Current.FormatLine(new OneText(text, look), before?.Length ?? 0, width, new Indented(look, indent, tab), before?.TextLineBreak)!;
        Assert((Line("Hello").Start, Line("Hello", 30).Start) == (5, 35), $"The indent of the paragraph comes before that of its first line: {Line("Hello", 30).Start}");
        var first = Line("Hello World", 30, width: 100);
        var second = Line("Hello World", 30, before: first, width: 100);
        Assert((first.Length, second.Start, second.Length, TextOf(second.TextRuns)) == (6, 30, 5, "World"), $"Every line of a paragraph is indented: {first.Length}, {second.Start}, {TextOf(second.TextRuns)}");
        Assert(ReferenceEquals(first.TextLineBreak, first.TextLineBreak) && Line("Hello World", 30, before: first, width: 100) is { Start: 30, Length: 5 }, "A line can be made again after the same one");
        Assert(TextFormatter.Current.FormatLine(new OneText("Hello", look), 0, 100, new Indented(look, 30, 0), new TextLineBreak(new TextEndOfParagraph()))!.Start == 35, "After the end of a paragraph another one begins");
        Assert(Math.Abs(Line("\t", tab: 50).WidthIncludingTrailingWhitespace - 50) < 0.01 && Math.Abs(Line("\t", tab: 90).WidthIncludingTrailingWhitespace - 90) < 0.01, $"A tab is as wide as the paragraph says: {Line("\t", tab: 50).WidthIncludingTrailingWhitespace}");

        var line = Line("Hello");
        var before = line.Width;
        line.Justify(new Spread(before + 50));
        Assert(Math.Abs(line.Width - before - 50) < 0.01 && Math.Abs(line.TextRuns[0] is ShapedTextRun run ? run.Size.Width - before - 50 : 1) < 0.01, $"A class spreads the glyphs, and the line is measured again: {before}, {line.Width}");
        Assert(line.GetDistanceFromCharacterHit(new CharacterHit(4, 1)) > before + 49, $"The places of the characters follow: {line.GetDistanceFromCharacterHit(new CharacterHit(4, 1))}");
    }

    /// <summary>Fonts an application finds itself, beside those of the collection.</summary>
    private sealed class FoundFonts : FontCollectionBase
    {
        public readonly List<string> Asked = [];
        public override Uri Key { get; } = new("fonts:Found");

        public override bool TryGetGlyphTypeface(string familyName, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            Asked.Add($"{familyName} {(int)weight}");
            return familyName == "Mine" ? (glyphTypeface = Typeface.Default.GlyphTypeface) != null : base.TryGetGlyphTypeface(familyName, style, weight, stretch, out glyphTypeface);
        }

        public override bool TryGetFamilyTypefaces(string familyName, [NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces)
        {
            if (familyName != "Mine") return base.TryGetFamilyTypefaces(familyName, out familyTypefaces);
            familyTypefaces = [new Typeface("fonts:Found#Mine"), new Typeface("fonts:Found#Mine", weight: FontWeight.Black)];
            return true;
        }

        public override bool TryMatchCharacter(int codepoint, FontStyle style, FontWeight weight, FontStretch stretch, string? familyName, CultureInfo? culture, out Typeface match)
        {
            Asked.Add($"character {codepoint}");
            match = new Typeface("fonts:Found#Mine", weight: FontWeight.Black);
            return codepoint == 'y' || base.TryMatchCharacter(codepoint, style, weight, stretch, familyName, culture, out match);
        }

        public override bool TryCreateSyntheticGlyphTypeface(GlyphTypeface glyphTypeface, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out GlyphTypeface? syntheticGlyphTypeface)
        {
            Asked.Add($"synthetic {style}");
            return base.TryCreateSyntheticGlyphTypeface(glyphTypeface, style, weight, stretch, out syntheticGlyphTypeface);
        }
    }

    /// <summary>Fonts that have nothing of FerroUI.</summary>
    private sealed class ForeignFonts : IFontCollection
    {
        public bool IsReleased;
        public Uri Key { get; } = new("fonts:Foreign");
        public int Count => 1;
        public FontFamily this[int index] => new("fonts:Foreign#Other");
        public bool TryGetGlyphTypeface(string familyName, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
            => (glyphTypeface = familyName == "Other" ? Typeface.Default.GlyphTypeface : null) != null;
        public bool TryMatchCharacter(int codepoint, FontStyle fontStyle, FontWeight fontWeight, FontStretch fontStretch, string? familyName, CultureInfo? culture, out Typeface typeface)
        {
            typeface = new Typeface($"fonts:Foreign#{familyName}", fontStyle, FontWeight.Light);
            return codepoint == 'x' && culture?.Name == "pl-PL";
        }
        public bool TryGetFamilyTypefaces(string familyName, [NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces) => (familyTypefaces = null) != null;
        public bool TryCreateSyntheticGlyphTypeface(GlyphTypeface glyphTypeface, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out GlyphTypeface? syntheticGlyphTypeface) => (syntheticGlyphTypeface = null) != null;
        public bool TryGetNearestMatch(string familyName, FontStyle style, FontWeight weight, FontStretch stretch, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface) => TryGetGlyphTypeface(familyName, style, weight, stretch, out glyphTypeface);
        public IEnumerator<FontFamily> GetEnumerator() { yield return this[0]; }
        System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => GetEnumerator();
        public void Dispose() => IsReleased = true;
    }

    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    private static WeakReference AddFound()
    {
        var fonts = new FoundFonts();
        FontManager.Current.AddFontCollection(fonts);
        return new WeakReference(fonts);
    }

    /// <summary>The font manager asks the collections of an application, one that derives from the base class and one that does not.</summary>
    private static void TestCollectionsOfClasses()
    {
        var (manager, known) = (FontManager.Current, Typeface.Default.GlyphTypeface);
        var kept = AddFound();
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        Assert(kept.Target is FoundFonts, "The font manager keeps a collection");
        var fonts = (FoundFonts)kept.Target!;
        Assert(manager.TryGetGlyphTypeface(new Typeface("fonts:Found#Mine", weight: FontWeight.Black), out var mine) && mine.FamilyName == known.FamilyName && fonts.Asked.SequenceEqual(["Mine 900"]), $"A class finds a typeface itself: {string.Join(", ", fonts.Asked)}");
        Assert(new FontFamily("fonts:Found#Mine").FamilyTypefaces.Select(static one => one.Weight).SequenceEqual([FontWeight.Normal, FontWeight.Black]), "A class says which typefaces a family has");
        fonts.Asked.Clear();
// As in the original, the manager matches a character among the fonts of a class that derives from the base class, and only who calls the class gets what it finds itself.
        manager.TryMatchCharacter('y', FontStyle.Normal, FontWeight.Normal, FontStretch.Normal, new FontFamily("fonts:Found#Mine"), null, out _);
        Assert(!fonts.Asked.Contains("character 121"), $"The manager goes past the match of a class: {string.Join(", ", fonts.Asked)}");
        Assert(fonts.TryMatchCharacter('y', FontStyle.Normal, FontWeight.Normal, FontStretch.Normal, "Mine", null, out var found) && found.Weight == FontWeight.Black && fonts.Asked.Contains("character 121"), $"A class finds a typeface for a character: {found.Weight}, {string.Join(", ", fonts.Asked)}");
        Assert(!fonts.TryGetFamilyTypefaces("None", out var none) && none is null && new FontFamily("fonts:Found#None").FamilyTypefaces.Count == 0, "A family nobody knows has none");

        // The names of a font are those its table has for a language: the default font of a system may have none, and is not taken then.
        var inter = new Typeface("fonts:Inter#Inter").GlyphTypeface;
        Assert(fonts.TryAddGlyphTypeface(inter) && fonts.TryGetFamilyTypefaces(inter.FamilyName, out var added) && added.Count == 1, $"What is added is found by the base class: {inter.FamilyName}, {string.Join(", ", inter.FamilyNames)}");
        fonts.Asked.Clear();
        Assert(fonts.TryGetGlyphTypeface(inter.FamilyName, FontStyle.Italic, FontWeight.Normal, FontStretch.Normal, out _) && fonts.Asked.SequenceEqual([$"{inter.FamilyName} 400", "synthetic Italic"]), $"A class makes a typeface from another one: {string.Join(", ", fonts.Asked)}");
        manager.RemoveFontCollection(fonts.Key);
        Assert(!manager.TryGetGlyphTypeface(new Typeface("fonts:Found#Mine", weight: FontWeight.Black), out _), "The typefaces go with their collection");

        var foreign = new ForeignFonts();
        manager.AddFontCollection(foreign);
        Assert(manager.TryGetGlyphTypeface(new Typeface("fonts:Foreign#Other"), out var other) && other.FamilyName == known.FamilyName && !manager.TryGetGlyphTypeface(new Typeface("fonts:Foreign#None"), out _), "A collection without the base class finds typefaces");
        Assert(manager.TryMatchCharacter('x', FontStyle.Normal, FontWeight.Bold, FontStretch.Normal, new FontFamily("fonts:Foreign#Other"), new CultureInfo("pl-PL"), out var match) && match.Weight == FontWeight.Light && match.FontFamily.Name == "Other", $"And one for a character: {match}");
        manager.RemoveFontCollection(foreign.Key);
        Assert(foreign.IsReleased, "A collection is released when it is taken away");
        Assert(Refuses<ArgumentException>(() => manager.AddFontCollection(new WrongFonts())), "The key of a collection begins with fonts:");
    }

    private sealed class WrongFonts : FontCollectionBase
    {
        public override Uri Key { get; } = new("avares://Wrong/Fonts");
    }
}
