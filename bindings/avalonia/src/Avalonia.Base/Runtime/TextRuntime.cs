#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using Avalonia.Media.Imaging;
using Avalonia.Media.TextFormatting;
using Avalonia.Utilities;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Media.TextFormatting
{
    /// <summary>What .NET tells FerroUI of a text: its characters, their runs and their looks.</summary>
    internal sealed unsafe class TextDescription : IDisposable
    {
        private readonly List<char> _characters = new();
        private readonly List<FerroTextRun> _runs = new();
        private readonly List<FerroTextStyle> _styles = new();
        private readonly List<TextRunProperties> _looks = new();
        private readonly List<GCHandle> _pinned = new();
        private readonly List<TextRun> _drawn = new();

        public void Dispose()
        {
            foreach (var pin in _pinned) pin.Free();
            _pinned.Clear();
        }

        private char* Pin(string text)
        {
            var pin = GCHandle.Alloc(text, GCHandleType.Pinned);
            _pinned.Add(pin);
            return (char*)pin.AddrOfPinnedObject();
        }

        internal void SetText(ref char* text, ref int length, string? value)
        {
            if (string.IsNullOrEmpty(value)) return;
            text = Pin(value);
            length = value.Length;
        }

        internal FerroTextStyle Describe(Typeface typeface, CultureInfo? culture = null)
        {
            var style = new FerroTextStyle { Style = (int)typeface.Style, Weight = (int)typeface.Weight, Stretch = (int)typeface.Stretch, Alignment = (int)BaselineAlignment.Baseline };
            if (typeface.FontFamily is { } family && family != FontFamily.Default) SetText(ref style.Family, ref style.FamilyLength, family.NativeName);
            if (culture is { Name.Length: > 0 }) SetText(ref style.Culture, ref style.CultureLength, culture.Name);
            return style;
        }

        /// <summary>The number of a look.</summary>
        internal int StyleOf(TextRunProperties look)
        {
            int known = _looks.FindIndex(other => ReferenceEquals(other, look));
            if (known >= 0) return known;
            var style = Describe(look.Typeface, look.CultureInfo);
            style.Size = look.FontRenderingEmSize;
            style.Alignment = (int)look.BaselineAlignment;
            style.Foreground = NativeMedia.Paint(look.ForegroundBrush);
            style.Background = NativeMedia.Paint(look.BackgroundBrush);
            if (look.FontFeatures is { Count: > 0 } features)
                SetText(ref style.Features, ref style.FeaturesLength, string.Join(",", features.Select(f => string.Create(CultureInfo.InvariantCulture, $"{f.Tag}[{f.Start}:{(f.End < 0 ? "" : f.End)}]={f.Value}"))));
            if (look.TextDecorations is { Count: > 0 } decorations)
            {
                var handles = decorations.Select(decoration => decoration.FerroHandle).ToArray();
                var pin = GCHandle.Alloc(handles, GCHandleType.Pinned);
                _pinned.Add(pin);
                style.Decorations = (ulong*)pin.AddrOfPinnedObject();
                style.DecorationCount = handles.Length;
            }
            _looks.Add(look);
            _styles.Add(style);
            return _styles.Count - 1;
        }

        internal void Add(ReadOnlySpan<char> text, TextRunProperties look)
        {
            CollectionExtensions.AddRange(_characters, text);
            _runs.Add(new FerroTextRun { Length = text.Length, Style = StyleOf(look) });
        }

        private void Add(TextRun run, TextRunProperties look)
        {
            switch (run)
            {
                case TextEndOfLine: _runs.Add(new FerroTextRun { Kind = run is TextEndOfParagraph ? 2 : 1, Length = run.Length }); break;
                case DrawableTextRun and not ShapedTextRun:
                    var drawable = (DrawableTextRun)run;
                    _runs.Add(new FerroTextRun { Kind = 3, Length = run.Length, Style = StyleOf(run.Properties ?? look), Number = _drawn.Count, Width = drawable.Size.Width, Height = drawable.Size.Height, Baseline = drawable.Baseline });
                    _drawn.Add(run);
                    break;
                default: Add(run.Text.Span, run.Properties ?? look); break;
            }
        }

        /// <summary>Reads a source from a character to the end of its line, or of all its paragraphs.</summary>
        internal void Read(ITextSource source, int first, TextRunProperties look, bool onlyLine)
        {
            for (int index = first; source.GetTextRun(index) is { } run && run.Length > 0; index += run.Length)
            {
                Add(run, look);
                if (run is TextEndOfParagraph || onlyLine && run is TextEndOfLine) break;
            }
        }

        internal static void SetParagraph(ref FerroText text, TextParagraphProperties paragraph)
        {
            (text.Flow, text.Alignment, text.Wrapping) = ((int)paragraph.FlowDirection, (int)paragraph.TextAlignment, (int)paragraph.TextWrapping);
            (text.IsFirstLine, text.IsCollapsible) = (paragraph.FirstLineInParagraph ? 1 : 0, paragraph.AlwaysCollapsible ? 1 : 0);
            (text.LineHeight, text.Indent, text.LetterSpacing) = (paragraph.LineHeight, paragraph.Indent, paragraph.LetterSpacing);
        }

        internal delegate ulong Use(FerroText* text);

        /// <summary>The runs an application draws itself.</summary>
        internal TextRun[] Drawn => _drawn.ToArray();

        /// <summary>Draws a text, and then the runs of an application in it at the places FerroUI has for them.</summary>
        internal static void Draw(DrawingContext context, ulong text, Point origin, TextRun[] drawn)
        {
            int own = context.DrawNativeText(text, origin, null);
            if (own <= 0) return;
            var places = new double[own * 3];
            fixed (double* first = places) FerroImports.TextPlaces(first, own);
            for (int i = 0; i < own; i++)
                if (drawn.ElementAtOrDefault((int)places[i * 3]) is DrawableTextRun run) run.Draw(context, new Point(places[i * 3 + 1], places[i * 3 + 2]));
        }

        /// <summary>Gives the whole of it to FerroUI: the handle of what it makes of it.</summary>
        internal ulong Send(FerroText text, Use use)
        {
            FerroSharedRing.FlushIfPending();
            fixed (char* characters = CollectionsMarshal.AsSpan(_characters))
            fixed (FerroTextRun* runs = CollectionsMarshal.AsSpan(_runs))
            fixed (FerroTextStyle* styles = CollectionsMarshal.AsSpan(_styles))
            {
                text.Characters = characters;
                text.Runs = runs;
                text.Styles = styles;
                (text.Length, text.RunCount, text.StyleCount) = (_characters.Count, _runs.Count, _styles.Count);
                return use(&text);
            }
        }
    }

    public abstract partial class TextFormatter
    {
        private sealed class Formatter : TextFormatter
        {
            public override TextLine? FormatLine(ITextSource textSource, int firstTextSourceIndex, double paragraphWidth, TextParagraphProperties paragraphProperties, TextLineBreak? previousLineBreak = null)
            {
                using var description = new TextDescription();
                var text = new FerroText { First = firstTextSourceIndex, Style = description.StyleOf(paragraphProperties.DefaultTextRunProperties), MaxWidth = paragraphWidth, MaxHeight = double.PositiveInfinity };
                TextDescription.SetParagraph(ref text, paragraphProperties);
                description.Read(textSource, firstTextSourceIndex, paragraphProperties.DefaultTextRunProperties, onlyLine: true);
                unsafe { return description.Send(text, t => FerroImports.TextCreate(0, t)) is not 0 and var line ? new NativeTextLine(line, description.Drawn, textSource, paragraphProperties) : null; }
            }
        }

        public static TextFormatter Current { get; } = new Formatter();
    }

    /// <summary>A line of text, which FerroUI has, with the runs of .NET in it.</summary>
    internal sealed unsafe partial class NativeTextLine
    {
        private readonly ITextSource _source;
        private readonly TextParagraphProperties _paragraph;
        private readonly TextRun[] _drawn;
        private IReadOnlyList<TextRun>? _runs;

        internal NativeTextLine(ulong line, TextRun[] drawn, ITextSource source, TextParagraphProperties paragraph) : this(line)
            => (_drawn, _source, _paragraph) = (drawn, source, paragraph);

        public override TextLineBreak? TextLineBreak
        {
            get
            {
                var end = TextRuns.LastOrDefault() as TextEndOfLine;
                return end is null && _source.GetTextRun(FirstTextSourceIndex + Length) is null ? null : new TextLineBreak(end, _paragraph.FlowDirection);
            }
        }

        public override IReadOnlyList<TextRun> TextRuns => _runs ??= ReadRuns();

        private TextRun[] ReadRuns()
        {
            var known = MemoryMarshal.Cast<byte, FerroTextRun>(NativeBytes.Of((write, state) => FerroImports.TextRuns(FerroHandle, write, state)).ToArray());
            var runs = new TextRun[known.Length];
            int index = FirstTextSourceIndex;
            for (int i = 0; i < runs.Length; i++)
            {
                var own = _source.GetTextRun(index);
                runs[i] = known[i].Kind switch
                {
                    3 => _drawn[known[i].Number],
                    1 => own as TextEndOfLine ?? new TextEndOfLine(known[i].Length),
                    _ when own is { Text.Length: > 0 } => new TextCharacters(own.Text[..Math.Min(own.Text.Length, known[i].Length)], own.Properties ?? _paragraph.DefaultTextRunProperties),
                    _ => own ?? new TextEndOfParagraph(known[i].Length),
                };
                index += known[i].Length;
            }
            return runs;
        }

        public override void Draw(DrawingContext drawingContext, Point lineOrigin) => TextDescription.Draw(drawingContext, FerroHandle, lineOrigin, _drawn);

        public override IReadOnlyList<TextBounds> GetTextBounds(int firstTextSourceCharacterIndex, int textLength)
        {
            var all = new List<TextBounds>();
            foreach (var hit in MemoryMarshal.Cast<byte, FerroTextHit>(NativeBytes.Of((write, state) => FerroImports.TextBounds(FerroHandle, firstTextSourceCharacterIndex, textLength, write, state)).ToArray()))
            {
                var rect = new Rect(hit.X, hit.Y, hit.Width, hit.Height);
                if (hit.IsInside == 0) all.Add(new TextBounds(rect, (FlowDirection)hit.Flow, new List<TextRunBounds>()));
                else all[^1].TextRunBounds.Add(new TextRunBounds(rect, hit.Index, hit.Trailing, _source.GetTextRun(hit.Index)!));
            }
            return all;
        }

        public override TextLine Collapse(params TextCollapsingProperties?[] collapsingPropertiesList)
        {
            if (collapsingPropertiesList.FirstOrDefault() is not { } how) return this;
            using var description = new TextDescription();
            description.StyleOf(how.Symbol?.Properties ?? _paragraph.DefaultTextRunProperties);
            var text = new FerroText { Trimming = how is TextTrailingWordEllipsis ? 2 : 1, Flow = (int)how.FlowDirection, MaxWidth = how.Width, MaxHeight = double.PositiveInfinity };
            return description.Send(text, t => FerroImports.TextCollapse(FerroHandle, t)) is not 0 and var made ? new NativeTextLine(made, _drawn, _source, _paragraph) : this;
        }

        public override void Justify(JustificationProperties justificationProperties)
        {
            FerroNative.Check(FerroImports.TextJustify(FerroHandle, justificationProperties.Width));
            _isMeasured = false;
        }
        public override void Dispose() { }
    }

    public unsafe partial class TextLayout
    {
        /// <summary>One text with a look, and others for parts of it.</summary>
        private sealed class StyledSource(string text, TextRunProperties look, IReadOnlyList<ValueSpan<TextRunProperties>>? parts) : ITextSource
        {
            public TextRun? GetTextRun(int index)
            {
                if (index >= text.Length) return null;
                int end = text.Length;
                var own = look;
                foreach (var part in parts ?? [])
                {
                    if (index < part.Start) { end = Math.Min(end, part.Start); break; }
                    if (index >= part.Start + part.Length) continue;
                    (own, end) = (part.Value, Math.Min(end, part.Start + part.Length));
                    break;
                }
                return new TextCharacters(text.AsMemory(index, end - index), own);
            }
        }

        /// <summary>The trimmings by their numbers.</summary>
        private static readonly TextTrimming?[] s_trimmings = [TextTrimming.None, TextTrimming.CharacterEllipsis, TextTrimming.WordEllipsis, TextTrimming.PrefixCharacterEllipsis, TextTrimming.LeadingCharacterEllipsis, TextTrimming.PathSegmentEllipsis];
        private readonly TextRun[] _drawn = null!;
        private readonly ITextSource _source = null!;
        private readonly TextParagraphProperties _paragraph = null!;
        private TextLine[]? _lines;

        public TextLayout(ITextSource textSource, TextParagraphProperties paragraphProperties, TextTrimming? textTrimming = null, double maxWidth = double.PositiveInfinity,
            double maxHeight = double.PositiveInfinity, int maxLines = 0, TextRunCache? textRunCache = null)
        {
            (_source, _paragraph) = (textSource, paragraphProperties);
            using var description = new TextDescription();
            var text = new FerroText { Style = description.StyleOf(paragraphProperties.DefaultTextRunProperties), Trimming = Math.Max(0, Array.IndexOf(s_trimmings, textTrimming)), MaxWidth = maxWidth, MaxHeight = maxHeight, MaxLines = maxLines };
            TextDescription.SetParagraph(ref text, paragraphProperties);
            description.Read(textSource, 0, paragraphProperties.DefaultTextRunProperties, onlyLine: false);
            ulong made = description.Send(text, t => FerroImports.TextCreate(1, t));
            (_ferro, _drawn) = (made != 0 ? new(made) : throw new InvalidOperationException("The text can not be formatted."), description.Drawn);
        }

        public TextLayout(string? text, Typeface typeface, double fontSize = 12, IBrush? foreground = null, TextAlignment textAlignment = TextAlignment.Left, TextWrapping textWrapping = TextWrapping.NoWrap,
            TextTrimming? textTrimming = null, TextDecorationCollection? textDecorations = null, FlowDirection flowDirection = FlowDirection.LeftToRight, double maxWidth = double.PositiveInfinity,
            double maxHeight = double.PositiveInfinity, double lineHeight = double.NaN, double letterSpacing = 0, int maxLines = 0, FontFeatureCollection? fontFeatures = null,
            IReadOnlyList<ValueSpan<TextRunProperties>>? textStyleOverrides = null, TextRunCache? textRunCache = null)
            : this(new GenericTextRunProperties(typeface, fontSize, textDecorations, foreground, fontFeatures: fontFeatures), text ?? "", textAlignment, textWrapping, textTrimming, flowDirection, maxWidth, maxHeight, lineHeight, letterSpacing, maxLines, textStyleOverrides) { }

        private TextLayout(TextRunProperties look, string text, TextAlignment alignment, TextWrapping wrapping, TextTrimming? trimming, FlowDirection flow, double maxWidth, double maxHeight,
            double lineHeight, double letterSpacing, int maxLines, IReadOnlyList<ValueSpan<TextRunProperties>>? parts)
            : this(new StyledSource(text, look, parts), new GenericTextParagraphProperties(flow, alignment, true, false, look, wrapping, lineHeight, 0, letterSpacing), trimming, maxWidth, maxHeight, maxLines, null) { }

        private Size Size { get { Size size; FerroNative.Check(FerroAbi.ferro_text_layout_size(FerroHandle, &size)); return size; } }
        public double Height => Size.Height;
        public double Width => Size.Width;

        public IReadOnlyList<TextLine> TextLines => _lines ??= Array.ConvertAll(ReadLines(), line => (TextLine)new NativeTextLine(line, _drawn, _source, _paragraph));

        private ulong[] ReadLines()
        {
            ulong* room = stackalloc ulong[16];
            var lines = new FerroBound.List<ulong>(room, 16);
            int status;
            do status = FerroAbi.ferro_text_layout_text_lines(FerroHandle, lines.Room, lines.Size, lines.Count); while (lines.Grow(status));
            FerroNative.Check(status);
            return lines.Take();
        }

        public void Draw(DrawingContext context, Point origin) => TextDescription.Draw(context, FerroHandle, origin, _drawn);
        public void Dispose() { }
    }
}

namespace Avalonia.Media
{
    public sealed unsafe partial class FontManager
    {
        private readonly Dictionary<Typeface, GlyphTypeface?> _typefaces = new();

        private static FerroBound.Temporary Native()
        {
            ulong manager;
            FerroAbi.Check(FerroAbi.ferro_font_manager_current(&manager));
            return new(manager, null);
        }

        public bool TryGetGlyphTypeface(Typeface typeface, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            if (!_typefaces.TryGetValue(typeface, out glyphTypeface))
            {
                ulong wanted, found;
                FerroAbi.Check(FerroAbi.ferro_typeface_with_style((typeface.FontFamily ?? FontFamily.Default).FerroHandle, (int)typeface.Style, (int)typeface.Weight, (int)typeface.Stretch, &wanted));
                using var manager = Native();
                using var known = new FerroBound.Temporary(wanted, typeface.FontFamily);
                FerroAbi.Check(FerroAbi.ferro_font_manager_try_get_glyph_typeface(manager.Handle, wanted, &found));
                _typefaces[typeface] = glyphTypeface = found == 0 ? null : new GlyphTypeface(found);
            }
            return glyphTypeface != null;
        }

        public bool TryMatchCharacter(int codepoint, FontStyle fontStyle, FontWeight fontWeight, FontStretch fontStretch, FontFamily? fontFamily, CultureInfo? culture, out Typeface typeface)
        {
            typeface = default;
            ulong found, family;
            using var manager = Native();
            fixed (byte* name = FerroBound.Utf8(culture?.Name, stackalloc byte[64], out long length))
                FerroAbi.Check(FerroAbi.ferro_font_manager_try_match_character(manager.Handle, codepoint, (int)fontStyle, (int)fontWeight, (int)fontStretch, fontFamily?.FerroHandle ?? 0, (byte)(culture is null ? 0 : 1), name, length, &found));
            GC.KeepAlive(fontFamily);
            if (found == 0) return false;
            using var match = new FerroBound.Temporary(found, null);
            FerroAbi.Check(FerroAbi.ferro_typeface_font_family(found, &family));
            typeface = new Typeface(new FontFamily(family), fontStyle, fontWeight, fontStretch);
            return true;
        }
    }
}

namespace Avalonia.Media.TextFormatting
{
    public partial class TextCharacters
    {
        public TextCharacters(ReadOnlyMemory<char> text, TextRunProperties textRunProperties)
        {
            if (textRunProperties.FontRenderingEmSize <= 0) throw new ArgumentOutOfRangeException(nameof(textRunProperties), textRunProperties.FontRenderingEmSize, "The size of the font must be positive.");
            (Text, Properties) = (text, textRunProperties);
        }

        public override int Length => Text.Length;
    }
}
