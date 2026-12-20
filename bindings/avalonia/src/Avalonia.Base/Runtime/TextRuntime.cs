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

namespace Avalonia.Media.TextFormatting
{
    /// <summary>A text FerroUI holds: a line, a layout of lines, a formatted text, a run of glyphs or a typeface.</summary>
    internal sealed unsafe class NativeText
    {
        private static readonly ConcurrentQueue<long> s_released = new();
        internal long Id { get; }
        private readonly TextRun[] _drawn;

        internal NativeText(long id, TextRun[]? drawn = null) => (Id, _drawn) = (id, drawn ?? Array.Empty<TextRun>());

        ~NativeText()
        {
            if (Id != 0) s_released.Enqueue(Id);
        }

        internal static void ReleaseForgotten()
        {
            while (s_released.TryDequeue(out long id)) FerroImports.TextRelease(id);
        }

        internal FerroTextMetrics Metrics
        {
            get
            {
                FerroTextMetrics metrics = default;
                FerroNative.Check(FerroImports.TextMetrics(Id, &metrics));
                return metrics;
            }
        }

        internal FerroTextHit Hit(int what, int index = 0, int trailing = 0, double x = 0, double y = 0)
        {
            FerroTextHit hit = default;
            FerroNative.Check(FerroImports.TextHit(Id, what, index, trailing, x, y, &hit));
            return hit;
        }

        internal CharacterHit HitOf(int what, CharacterHit from = default, double x = 0)
        {
            var hit = Hit(what, from.FirstCharacterIndex, from.TrailingLength, x);
            return new CharacterHit(hit.Index, hit.Trailing);
        }

        internal T[] Read<T>(NativeBytes.Call call) where T : unmanaged => MemoryMarshal.Cast<byte, T>(NativeBytes.Of(call).ToArray()).ToArray();

        /// <summary>Draws the text, and then the runs of an application in it at the places FerroUI has for them.</summary>
        internal void Draw(DrawingContext context, Point origin, IBrush? foreground = null)
        {
            var paint = NativeMedia.Paint(foreground);
            int own = context.DrawNativeText(Id, origin, &paint);
            if (own <= 0) return;
            var places = new double[own * 3];
            fixed (double* first = places) FerroImports.TextPlaces(first, own);
            for (int i = 0; i < own; i++)
                if (_drawn.ElementAtOrDefault((int)places[i * 3]) is DrawableTextRun run) run.Draw(context, new Point(places[i * 3 + 1], places[i * 3 + 2]));
        }

        internal Geometry? Outline(Point origin, int start = 0, int count = 0)
            => FerroImports.TextGeometry(Id, origin.X, origin.Y, start, count) is not 0 and var handle ? StreamGeometry.Of(handle) : null;

        /// <summary>A line of the same runs.</summary>
        internal NativeText With(long id) => new(id, _drawn);
        internal TextRun? DrawnBy(int number) => _drawn.ElementAtOrDefault(number);
    }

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

        internal delegate long Use(FerroText* text);

        /// <summary>Gives the whole of it to FerroUI.</summary>
        internal NativeText? Send(FerroText text, Use use)
        {
            NativeText.ReleaseForgotten();
            FerroSharedRing.FlushIfPending();
            fixed (char* characters = CollectionsMarshal.AsSpan(_characters))
            fixed (FerroTextRun* runs = CollectionsMarshal.AsSpan(_runs))
            fixed (FerroTextStyle* styles = CollectionsMarshal.AsSpan(_styles))
            {
                text.Characters = characters;
                text.Runs = runs;
                text.Styles = styles;
                (text.Length, text.RunCount, text.StyleCount) = (_characters.Count, _runs.Count, _styles.Count);
                long id = use(&text);
                return id == 0 ? null : new NativeText(id, _drawn.ToArray());
            }
        }

        internal NativeText Create(int kind, FerroText text)
            => Send(text, t => FerroImports.TextCreate(kind, t)) ?? throw new InvalidOperationException("The text can not be formatted.");
    }

    public abstract partial class TextRun
    {
        public const int DefaultTextSourceLength = 1;
        public virtual int Length => DefaultTextSourceLength;
    }

    public partial class TextCharacters
    {
        public TextCharacters(string text, TextRunProperties textRunProperties) : this(text.AsMemory(), textRunProperties) { }

        public TextCharacters(ReadOnlyMemory<char> text, TextRunProperties textRunProperties)
        {
            if (textRunProperties.FontRenderingEmSize <= 0) throw new ArgumentOutOfRangeException(nameof(textRunProperties), textRunProperties.FontRenderingEmSize, "The size of the font must be positive.");
            (Text, Properties) = (text, textRunProperties);
        }

        public override int Length => Text.Length;
        public override ReadOnlyMemory<char> Text { get; }
        public override TextRunProperties Properties { get; }
    }

    public abstract partial class TextRunProperties
    {
        public virtual BaselineAlignment BaselineAlignment => BaselineAlignment.Baseline;

        public bool Equals(TextRunProperties? other)
            => other is not null && (ReferenceEquals(this, other) || Typeface.Equals(other.Typeface) && FontRenderingEmSize == other.FontRenderingEmSize
                && Equals(TextDecorations, other.TextDecorations) && Equals(ForegroundBrush, other.ForegroundBrush) && Equals(BackgroundBrush, other.BackgroundBrush)
                && Equals(CultureInfo, other.CultureInfo) && Equals(FontFeatures, other.FontFeatures));

        public override bool Equals(object? obj) => obj is TextRunProperties other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Typeface, FontRenderingEmSize, TextDecorations, ForegroundBrush, BackgroundBrush, CultureInfo, FontFeatures);
        public static bool operator ==(TextRunProperties? left, TextRunProperties? right) => Equals(left, right);
        public static bool operator !=(TextRunProperties? left, TextRunProperties? right) => !Equals(left, right);
    }

    public sealed partial class GenericTextParagraphProperties
    {
        public GenericTextParagraphProperties(TextParagraphProperties textParagraphProperties)
            : this(textParagraphProperties.FlowDirection, textParagraphProperties.TextAlignment, textParagraphProperties.FirstLineInParagraph, textParagraphProperties.AlwaysCollapsible,
                textParagraphProperties.DefaultTextRunProperties, textParagraphProperties.TextWrapping, textParagraphProperties.LineHeight, textParagraphProperties.Indent, textParagraphProperties.LetterSpacing) { }
    }

    public abstract partial class TextFormatter
    {
        private sealed class Formatter : TextFormatter;

        public static TextFormatter Current { get; } = new Formatter();

        public virtual TextLine? FormatLine(ITextSource textSource, int firstTextSourceIndex, double paragraphWidth, TextParagraphProperties paragraphProperties, TextLineBreak? previousLineBreak = null)
        {
            using var description = new TextDescription();
            var text = new FerroText { First = firstTextSourceIndex, Style = description.StyleOf(paragraphProperties.DefaultTextRunProperties), MaxWidth = paragraphWidth, MaxHeight = double.PositiveInfinity };
            TextDescription.SetParagraph(ref text, paragraphProperties);
            description.Read(textSource, firstTextSourceIndex, paragraphProperties.DefaultTextRunProperties, onlyLine: true);
            unsafe { return description.Send(text, t => FerroImports.TextCreate(0, t)) is { } line ? new NativeTextLine(line, textSource, paragraphProperties) : null; }
        }
    }

    /// <summary>A line of text, which FerroUI has.</summary>
    internal sealed unsafe class NativeTextLine : TextLine
    {
        private NativeText? _text;
        private readonly FerroTextMetrics _metrics;
        private readonly ITextSource _source;
        private readonly TextParagraphProperties _paragraph;
        private IReadOnlyList<TextRun>? _runs;

        internal NativeTextLine(NativeText text, ITextSource source, TextParagraphProperties paragraph)
            => (_text, _metrics, _source, _paragraph) = (text, text.Metrics, source, paragraph);

        private NativeText Text => _text ?? throw new ObjectDisposedException(nameof(TextLine));

        public override double Baseline => _metrics.Baseline;
        public override double Extent => _metrics.Extent;
        public override int FirstTextSourceIndex => _metrics.First;
        public override bool HasCollapsed => _metrics.HasCollapsed != 0;
        public override bool HasOverflowed => _metrics.HasOverflowed != 0;
        public override double Height => _metrics.Height;
        public override int Length => _metrics.Length;
        public override int NewLineLength => _metrics.NewLineLength;
        public override double OverhangAfter => _metrics.OverhangAfter;
        public override double OverhangLeading => _metrics.OverhangLeading;
        public override double OverhangTrailing => _metrics.OverhangTrailing;
        public override double Start => _metrics.Start;
        public override int TrailingWhitespaceLength => _metrics.TrailingWhitespaceLength;
        public override double Width => _metrics.Width;
        public override double WidthIncludingTrailingWhitespace => _metrics.WidthWithWhitespace;

        public override TextLineBreak? TextLineBreak
        {
            get
            {
                var end = TextRuns.LastOrDefault() as TextEndOfLine;
                return end is null && _source.GetTextRun(FirstTextSourceIndex + Length) is null ? null : new TextLineBreak(end, (FlowDirection)_metrics.Flow);
            }
        }

        public override IReadOnlyList<TextRun> TextRuns => _runs ??= ReadRuns();

        private TextRun[] ReadRuns()
        {
            var known = Text.Read<FerroTextRun>((write, state) => FerroImports.TextRuns(Text.Id, write, state));
            var runs = new TextRun[known.Length];
            int index = FirstTextSourceIndex;
            for (int i = 0; i < runs.Length; i++)
            {
                var own = _source.GetTextRun(index);
                runs[i] = known[i].Kind switch
                {
                    3 => Text.DrawnBy(known[i].Number)!,
                    1 => own as TextEndOfLine ?? new TextEndOfLine(known[i].Length),
                    _ when own is { Text.Length: > 0 } => new TextCharacters(own.Text[..Math.Min(own.Text.Length, known[i].Length)], own.Properties ?? _paragraph.DefaultTextRunProperties),
                    _ => own ?? new TextEndOfParagraph(known[i].Length),
                };
                index += known[i].Length;
            }
            return runs;
        }

        public override void Draw(DrawingContext drawingContext, Point lineOrigin) => Text.Draw(drawingContext, lineOrigin);
        public override CharacterHit GetCharacterHitFromDistance(double distance) => Text.HitOf(0, x: distance);
        public override double GetDistanceFromCharacterHit(CharacterHit characterHit) => Text.Hit(1, characterHit.FirstCharacterIndex, characterHit.TrailingLength).X;
        public override CharacterHit GetNextCaretCharacterHit(CharacterHit characterHit) => Text.HitOf(2, characterHit);
        public override CharacterHit GetPreviousCaretCharacterHit(CharacterHit characterHit) => Text.HitOf(3, characterHit);
        public override CharacterHit GetBackspaceCaretCharacterHit(CharacterHit characterHit) => Text.HitOf(4, characterHit);

        public override IReadOnlyList<TextBounds> GetTextBounds(int firstTextSourceCharacterIndex, int textLength)
        {
            var all = new List<TextBounds>();
            foreach (var hit in Text.Read<FerroTextHit>((write, state) => FerroImports.TextBounds(Text.Id, firstTextSourceCharacterIndex, textLength, write, state)))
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
            long id = Text.Id;
            return description.Send(text, t => FerroImports.TextCollapse(id, t)) is { } made ? new NativeTextLine(made, _source, _paragraph) : this;
        }

        public override void Justify(JustificationProperties justificationProperties) => FerroNative.Check(FerroImports.TextJustify(Text.Id, justificationProperties.Width));

        public override void Dispose() => _text = null;
    }

    public sealed partial class TextBounds
    {
        internal TextBounds(Rect rectangle, FlowDirection flowDirection, IList<TextRunBounds> textRunBounds)
            => (Rectangle, FlowDirection, TextRunBounds) = (rectangle, flowDirection, textRunBounds);

        public Rect Rectangle { get; } = default;
        public FlowDirection FlowDirection { get; }
        public IList<TextRunBounds> TextRunBounds { get; } = null!;
    }

    public readonly partial struct TextRunBounds
    {
        internal TextRunBounds(Rect rectangle, int textSourceCharacterIndex, int length, TextRun textRun)
            => (Rectangle, TextSourceCharacterIndex, Length, TextRun) = (rectangle, textSourceCharacterIndex, length, textRun);

        public Rect Rectangle { get; }
        public int TextSourceCharacterIndex { get; }
        public int Length { get; }
        public TextRun TextRun { get; }
    }

    public sealed partial class TextTrailingCharacterEllipsis
    {
        public TextTrailingCharacterEllipsis(string ellipsis, double width, TextRunProperties textRunProperties, FlowDirection flowDirection)
            => (Width, FlowDirection, Symbol) = (width, flowDirection, new TextCharacters(ellipsis, textRunProperties));

        public override TextRun Symbol { get; } = null!;
    }

    public sealed partial class TextTrailingWordEllipsis
    {
        public TextTrailingWordEllipsis(string ellipsis, double width, TextRunProperties textRunProperties, FlowDirection flowDirection)
            => (Width, FlowDirection, Symbol) = (width, flowDirection, new TextCharacters(ellipsis, textRunProperties));

        public override TextRun Symbol { get; } = null!;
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

        private readonly NativeText _text = null!;
        private readonly FerroTextMetrics _metrics;
        private readonly ITextSource _source = null!;
        private readonly TextParagraphProperties _paragraph = null!;
        private TextLine[]? _lines;

        public TextLayout(ITextSource textSource, TextParagraphProperties paragraphProperties, TextTrimming? textTrimming = null, double maxWidth = double.PositiveInfinity,
            double maxHeight = double.PositiveInfinity, int maxLines = 0, TextRunCache? textRunCache = null)
        {
            (_source, _paragraph, MaxWidth, MaxHeight, MaxLines) = (textSource, paragraphProperties, maxWidth, maxHeight, maxLines);
            using var description = new TextDescription();
            var text = new FerroText { Style = description.StyleOf(paragraphProperties.DefaultTextRunProperties), Trimming = textTrimming?.FerroMode ?? 0, MaxWidth = maxWidth, MaxHeight = maxHeight, MaxLines = maxLines };
            TextDescription.SetParagraph(ref text, paragraphProperties);
            description.Read(textSource, 0, paragraphProperties.DefaultTextRunProperties, onlyLine: false);
            _text = description.Create(1, text);
            _metrics = _text.Metrics;
        }

        public TextLayout(ITextSource textSource, TextParagraphProperties paragraphProperties, TextTrimming? textTrimming, double maxWidth, double maxHeight, int maxLines)
            : this(textSource, paragraphProperties, textTrimming, maxWidth, maxHeight, maxLines, null) { }

        public TextLayout(string? text, Typeface typeface, double fontSize = 12, IBrush? foreground = null, TextAlignment textAlignment = TextAlignment.Left, TextWrapping textWrapping = TextWrapping.NoWrap,
            TextTrimming? textTrimming = null, TextDecorationCollection? textDecorations = null, FlowDirection flowDirection = FlowDirection.LeftToRight, double maxWidth = double.PositiveInfinity,
            double maxHeight = double.PositiveInfinity, double lineHeight = double.NaN, double letterSpacing = 0, int maxLines = 0, FontFeatureCollection? fontFeatures = null,
            IReadOnlyList<ValueSpan<TextRunProperties>>? textStyleOverrides = null, TextRunCache? textRunCache = null)
            : this(new GenericTextRunProperties(typeface, fontSize, textDecorations, foreground, fontFeatures: fontFeatures), text ?? "", textAlignment, textWrapping, textTrimming, flowDirection, maxWidth, maxHeight, lineHeight, letterSpacing, maxLines, textStyleOverrides) { }

        public TextLayout(string? text, Typeface typeface, double fontSize, IBrush? foreground, TextAlignment textAlignment, TextWrapping textWrapping, TextTrimming? textTrimming,
            TextDecorationCollection? textDecorations, FlowDirection flowDirection, double maxWidth, double maxHeight, double lineHeight, double letterSpacing, int maxLines, FontFeatureCollection? fontFeatures,
            IReadOnlyList<ValueSpan<TextRunProperties>>? textStyleOverrides)
            : this(text, typeface, fontSize, foreground, textAlignment, textWrapping, textTrimming, textDecorations, flowDirection, maxWidth, maxHeight, lineHeight, letterSpacing, maxLines, fontFeatures, textStyleOverrides, null) { }

        private TextLayout(TextRunProperties look, string text, TextAlignment alignment, TextWrapping wrapping, TextTrimming? trimming, FlowDirection flow, double maxWidth, double maxHeight,
            double lineHeight, double letterSpacing, int maxLines, IReadOnlyList<ValueSpan<TextRunProperties>>? parts)
            : this(new StyledSource(text, look, parts), new GenericTextParagraphProperties(flow, alignment, true, false, look, wrapping, lineHeight, 0, letterSpacing), trimming, maxWidth, maxHeight, maxLines, null) { }

        public double LineHeight => _paragraph.LineHeight;
        public double LetterSpacing => _paragraph.LetterSpacing;
        public double Baseline => _metrics.Baseline;
        public double Extent => _metrics.Extent;
        public double Height => _metrics.Height;
        public double OverhangAfter => _metrics.OverhangAfter;
        public double OverhangLeading => _metrics.OverhangLeading;
        public double OverhangTrailing => _metrics.OverhangTrailing;
        public double Width => _metrics.Width;
        public double WidthIncludingTrailingWhitespace => _metrics.WidthWithWhitespace;

        public IReadOnlyList<TextLine> TextLines => _lines ??= Enumerable.Range(0, _metrics.LineCount)
            .Select(index => (TextLine)new NativeTextLine(_text.With(FerroImports.TextLine(_text.Id, index)), _source, _paragraph)).ToArray();

        public void Draw(DrawingContext context, Point origin) => _text.Draw(context, origin);
        public int GetLineIndexFromCharacterIndex(int charIndex, bool trailingEdge) => _text.Hit(7, charIndex, trailingEdge ? 1 : 0).Index;

        public TextHitTestResult HitTestPoint(in Point point)
        {
            var hit = _text.Hit(5, x: point.X, y: point.Y);
            return new TextHitTestResult(new CharacterHit(hit.Index, hit.Trailing), hit.Position, hit.IsInside != 0, hit.IsTrailing != 0);
        }

        public Rect HitTestTextPosition(int textPosition)
        {
            var hit = _text.Hit(6, textPosition);
            return new Rect(hit.X, hit.Y, hit.Width, hit.Height);
        }

        public IEnumerable<Rect> HitTestTextRange(int start, int length)
            => _text.Read<FerroTextHit>((write, state) => FerroImports.TextBounds(_text.Id, start, length, write, state)).Select(hit => new Rect(hit.X, hit.Y, hit.Width, hit.Height));

        public void Dispose() { }
    }
}

namespace Avalonia.Media
{
    public unsafe partial class FormattedText
    {
        private readonly string _characters = "";
        private readonly GenericTextRunProperties _look = null!;
        private readonly List<(int Start, int Length, TextRunProperties Look)> _parts = new();
        private NativeText? _text;
        private FerroTextMetrics _metrics;
        private double[]? _widths;

        public FormattedText(string textToFormat, CultureInfo culture, FlowDirection flowDirection, Typeface typeface, double emSize, IBrush? foreground)
        {
            ArgumentNullException.ThrowIfNull(textToFormat);
            if (!(emSize > 0) || double.IsInfinity(emSize)) throw new ArgumentOutOfRangeException(nameof(emSize));
            (_characters, _flow) = (textToFormat, flowDirection);
            _look = new GenericTextRunProperties(typeface, emSize, null, foreground, null, BaselineAlignment.Baseline, culture);
            if (textToFormat.Length > 0) _parts.Add((0, textToFormat.Length, _look));
        }

        private FlowDirection _flow;
        private TextAlignment _alignment;
        private TextTrimming _trimming = TextTrimming.WordEllipsis;
        private double _lineHeight, _maxWidth, _maxHeight = double.MaxValue;
        private int _maxLines = int.MaxValue;

        private void Set<T>(ref T field, T value) => (field, _text) = (value, null);
        public FlowDirection FlowDirection { get => _flow; set => Set(ref _flow, value); }
        public TextAlignment TextAlignment { get => _alignment; set => Set(ref _alignment, value); }
        public TextTrimming Trimming { get => _trimming; set => Set(ref _trimming, value ?? throw new ArgumentNullException(nameof(value))); }
        public double LineHeight { get => _lineHeight; set => Set(ref _lineHeight, value >= 0 ? value : throw new ArgumentOutOfRangeException(nameof(value))); }
        public double MaxTextWidth { get => _maxWidth; set => Set(ref _maxWidth, value >= 0 ? value : throw new ArgumentOutOfRangeException(nameof(value))); }
        public double MaxTextHeight { get => _maxHeight; set => Set(ref _maxHeight, value > 0 ? value : throw new ArgumentOutOfRangeException(nameof(value))); }
        public int MaxLineCount { get => _maxLines; set => Set(ref _maxLines, value > 0 ? value : throw new ArgumentOutOfRangeException(nameof(value))); }
        public void SetMaxTextWidths(double[] maxTextWidths) => Set(ref _widths, maxTextWidths is { Length: > 0 } ? (double[])maxTextWidths.Clone() : throw new ArgumentNullException(nameof(maxTextWidths)));
        public double[]? GetMaxTextWidths() => (double[]?)_widths?.Clone();

        private NativeText Text
        {
            get
            {
                if (_text != null) return _text;
                using var description = new TextDescription();
                var text = new FerroText
                {
                    Style = description.StyleOf(_look), Flow = (int)_flow, Alignment = (int)_alignment, Trimming = _trimming.FerroMode, LineHeight = _lineHeight,
                    MaxWidth = _maxWidth > 0 ? _maxWidth : double.PositiveInfinity, MaxHeight = _maxHeight == double.MaxValue ? double.PositiveInfinity : _maxHeight, MaxLines = _maxLines == int.MaxValue ? 0 : _maxLines,
                };
                foreach (var (start, length, look) in _parts) description.Add(_characters.AsSpan(start, length), look);
                _text = description.Create(2, text);
                _metrics = _text.Metrics;
                return _text;
            }
        }

        private ref readonly FerroTextMetrics Metrics
        {
            get
            {
                _ = Text;
                return ref _metrics;
            }
        }

        public double Baseline => Metrics.Baseline;
        public double Extent => Metrics.Extent;
        public double Height => Metrics.Height;
        public double OverhangAfter => Metrics.OverhangAfter;
        public double OverhangLeading => Metrics.OverhangLeading;
        public double OverhangTrailing => Metrics.OverhangTrailing;
        public double Width => Metrics.Width;
        public double WidthIncludingTrailingWhitespace => Metrics.WidthWithWhitespace;

        internal void Draw(DrawingContext context, Point origin) => Text.Draw(context, origin);
        public Geometry? BuildGeometry(Point origin) => Text.Outline(origin);
        public Geometry? BuildHighlightGeometry(Point origin) => BuildHighlightGeometry(origin, 0, _characters.Length);
        public Geometry? BuildHighlightGeometry(Point origin, int startIndex, int count) => count > 0 ? Text.Outline(origin, startIndex, count) : null;

        /// <summary>Gives the characters of a range another look each.</summary>
        private void Change(int start, int count, Func<TextRunProperties, TextRunProperties> change)
        {
            if (start < 0 || start > _characters.Length) throw new ArgumentOutOfRangeException(nameof(start));
            int end = count == -1 ? _characters.Length : count < 0 || start + count > _characters.Length ? throw new ArgumentOutOfRangeException(nameof(count)) : start + count;
            if (end <= start) return;
            var before = _parts.ToArray();
            _parts.Clear();
            void Keep(int from, int to, TextRunProperties look) { if (to > from) _parts.Add((from, to - from, look)); }
            foreach (var (at, length, look) in before)
            {
                int stop = at + length, from = Math.Clamp(start, at, stop), to = Math.Clamp(end, at, stop);
                Keep(at, from, look);
                if (to > from) Keep(from, to, change(look));
                Keep(to, stop, look);
            }
            _text = null;
        }

        private static TextRunProperties With(TextRunProperties look, Typeface? typeface = null, double? size = null, (TextDecorationCollection?, bool) decorations = default, (IBrush?, bool) foreground = default,
            CultureInfo? culture = null, (FontFeatureCollection?, bool) features = default)
            => new GenericTextRunProperties(typeface ?? look.Typeface, size ?? look.FontRenderingEmSize, decorations.Item2 ? decorations.Item1 : look.TextDecorations, foreground.Item2 ? foreground.Item1 : look.ForegroundBrush,
                look.BackgroundBrush, look.BaselineAlignment, culture ?? look.CultureInfo, features.Item2 ? features.Item1 : look.FontFeatures);

        private void ChangeTypeface(int start, int count, Func<Typeface, Typeface> change) => Change(start, count, look => With(look, change(look.Typeface)));

        public void SetForegroundBrush(IBrush foregroundBrush) => SetForegroundBrush(foregroundBrush, 0, _characters.Length);
        public void SetForegroundBrush(IBrush? foregroundBrush, int startIndex, int count) => Change(startIndex, count, look => With(look, foreground: (foregroundBrush, true)));
        public void SetFontFeatures(FontFeatureCollection? fontFeatures) => SetFontFeatures(fontFeatures, 0, _characters.Length);
        public void SetFontFeatures(FontFeatureCollection? fontFeatures, int startIndex, int count) => Change(startIndex, count, look => With(look, features: (fontFeatures, true)));
        public void SetFontFamily(string fontFamily) => SetFontFamily(new FontFamily(fontFamily));
        public void SetFontFamily(string fontFamily, int startIndex, int count) => SetFontFamily(new FontFamily(fontFamily), startIndex, count);
        public void SetFontFamily(FontFamily fontFamily) => SetFontFamily(fontFamily, 0, _characters.Length);
        public void SetFontFamily(FontFamily fontFamily, int startIndex, int count) => ChangeTypeface(startIndex, count, face => new Typeface(fontFamily ?? throw new ArgumentNullException(nameof(fontFamily)), face.Style, face.Weight, face.Stretch));
        public void SetFontSize(double emSize) => SetFontSize(emSize, 0, _characters.Length);
        public void SetFontSize(double emSize, int startIndex, int count) => Change(startIndex, count, look => With(look, size: emSize > 0 ? emSize : throw new ArgumentOutOfRangeException(nameof(emSize))));
        public void SetCulture(CultureInfo culture) => SetCulture(culture, 0, _characters.Length);
        public void SetCulture(CultureInfo culture, int startIndex, int count) => Change(startIndex, count, look => With(look, culture: culture ?? throw new ArgumentNullException(nameof(culture))));
        public void SetFontWeight(FontWeight weight) => SetFontWeight(weight, 0, _characters.Length);
        public void SetFontWeight(FontWeight weight, int startIndex, int count) => ChangeTypeface(startIndex, count, face => new Typeface(face.FontFamily, face.Style, weight, face.Stretch));
        public void SetFontStyle(FontStyle style) => SetFontStyle(style, 0, _characters.Length);
        public void SetFontStyle(FontStyle style, int startIndex, int count) => ChangeTypeface(startIndex, count, face => new Typeface(face.FontFamily, style, face.Weight, face.Stretch));
        public void SetFontTypeface(Typeface typeface) => SetFontTypeface(typeface, 0, _characters.Length);
        public void SetFontTypeface(Typeface typeface, int startIndex, int count) => ChangeTypeface(startIndex, count, _ => typeface);
        public void SetTextDecorations(TextDecorationCollection textDecorations) => SetTextDecorations(textDecorations, 0, _characters.Length);
        public void SetTextDecorations(TextDecorationCollection textDecorations, int startIndex, int count) => Change(startIndex, count, look => With(look, decorations: (textDecorations, true)));
    }

    public sealed unsafe partial class GlyphTypeface
    {
        internal NativeText Native { get; } = null!;
        private readonly FerroTypeface _info;

        internal GlyphTypeface(NativeText native)
        {
            Native = native;
            var info = new FerroTypeface[1];
            fixed (FerroTypeface* into = info)
            {
                nint at = (nint)into;
                FamilyName = System.Text.Encoding.UTF8.GetString(NativeBytes.Of((write, state) => FerroImports.TypefaceInfo(native.Id, (FerroTypeface*)at, write, state)).ToArray());
            }
            _info = info[0];
            FontSimulations = (FontSimulations)_info.Simulations;
        }

        public string FamilyName { get; } = "";
        public string TypographicFamilyName => FamilyName;
        public int GlyphCount => _info.GlyphCount;
        public FontWeight Weight => (FontWeight)_info.Weight;
        public FontStyle Style => (FontStyle)_info.Style;
        public FontStretch Stretch => (FontStretch)_info.Stretch;
        public Fonts.Tables.Cmap.CharacterToGlyphMap CharacterToGlyphMap => new(this);

        public FontMetrics Metrics => new()
        {
            DesignEmHeight = (ushort)_info.EmHeight, Ascent = _info.Ascent, Descent = _info.Descent, LineGap = _info.LineGap, IsFixedPitch = _info.IsFixedPitch != 0,
            UnderlinePosition = _info.UnderlinePosition, UnderlineThickness = _info.UnderlineThickness, StrikethroughPosition = _info.StrikethroughPosition, StrikethroughThickness = _info.StrikethroughThickness,
        };

        internal void GlyphsOf(ReadOnlySpan<int> characters, Span<ushort> glyphs)
        {
            fixed (int* first = characters)
            fixed (ushort* into = glyphs) FerroImports.TypefaceGlyphs(Native.Id, first, (char*)into, null, characters.Length);
        }

        public bool TryGetHorizontalGlyphAdvances(ReadOnlySpan<ushort> glyphIndices, Span<ushort> advances)
        {
            if (advances.Length < glyphIndices.Length) return false;
            fixed (ushort* glyphs = glyphIndices)
            fixed (ushort* into = advances) return FerroImports.TypefaceGlyphs(Native.Id, null, (char*)glyphs, (char*)into, glyphIndices.Length) >= 0;
        }

        public bool TryGetHorizontalGlyphAdvance(ushort glyphIndex, out ushort advance)
        {
            advance = 0;
            return TryGetHorizontalGlyphAdvances(new ReadOnlySpan<ushort>(in glyphIndex), new Span<ushort>(ref advance));
        }

        public void Dispose() { }
    }

    public sealed unsafe partial class FontManager
    {
        private readonly Dictionary<Typeface, GlyphTypeface?> _typefaces = new();

        public bool TryGetGlyphTypeface(Typeface typeface, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            if (!_typefaces.TryGetValue(typeface, out glyphTypeface))
            {
                using var description = new TextDescription();
                var style = description.Describe(typeface);
                long id = FerroNative.IsAvailable ? FerroImports.Typeface(&style) : 0;
                _typefaces[typeface] = glyphTypeface = id == 0 ? null : new GlyphTypeface(new NativeText(id));
            }
            return glyphTypeface != null;
        }

        public bool TryMatchCharacter(int codepoint, FontStyle fontStyle, FontWeight fontWeight, FontStretch fontStretch, FontFamily? fontFamily, CultureInfo? culture, out Typeface typeface)
        {
            typeface = default;
            using var description = new TextDescription();
            var style = description.Describe(new Typeface(fontFamily ?? FontFamily.Default, fontStyle, fontWeight, fontStretch), culture);
            long id = FerroNative.IsAvailable ? FerroImports.TypefaceFor(codepoint, &style) : 0;
            if (id == 0) return false;
            var found = new GlyphTypeface(new NativeText(id));
            typeface = new Typeface(new FontFamily(found.FamilyName), fontStyle, fontWeight, fontStretch);
            _typefaces.TryAdd(typeface, found);
            return true;
        }
    }

    public sealed unsafe partial class GlyphRun
    {
        private NativeText? _run;
        private Point? _origin;
        private double _size;
        private ReadOnlyMemory<char> _text;
        private IReadOnlyList<GlyphInfo> _glyphs = Array.Empty<GlyphInfo>();
        private readonly bool _advances;
        private int _level;

        public GlyphRun(GlyphTypeface glyphTypeface, double fontRenderingEmSize, ReadOnlyMemory<char> characters, IReadOnlyList<GlyphInfo> glyphInfos, Point? baselineOrigin = null, int biDiLevel = 0)
            => (GlyphTypeface, _size, _text, _glyphs, _origin, _level) = (glyphTypeface, fontRenderingEmSize, characters, glyphInfos, baselineOrigin, biDiLevel);

        public GlyphRun(GlyphTypeface glyphTypeface, double fontRenderingEmSize, ReadOnlyMemory<char> characters, IReadOnlyList<ushort> glyphIndices, Point? baselineOrigin = null, int biDiLevel = 0)
            : this(glyphTypeface, fontRenderingEmSize, characters, InfosOf(glyphTypeface, fontRenderingEmSize, glyphIndices), baselineOrigin, biDiLevel) { }

        /// <summary>Glyphs that go on as far as the typeface says, each of a character.</summary>
        private static GlyphInfo[] InfosOf(GlyphTypeface typeface, double size, IReadOnlyList<ushort> glyphs)
        {
            var indices = glyphs as ushort[] ?? glyphs.ToArray();
            var advances = new ushort[indices.Length];
            typeface.TryGetHorizontalGlyphAdvances(indices, advances);
            double scale = size / typeface.Metrics.DesignEmHeight;
            return indices.Select((glyph, i) => new GlyphInfo(glyph, i, advances[i] * scale)).ToArray();
        }

        private void Set<T>(ref T field, T value) => (field, _run) = (value, null);
        public double FontRenderingEmSize { get => _size; set => Set(ref _size, value); }
        public ReadOnlyMemory<char> Characters { get => _text; set => Set(ref _text, value); }
        public IReadOnlyList<GlyphInfo> GlyphInfos { get => _glyphs; set => Set(ref _glyphs, value); }
        public int BiDiLevel { get => _level; set => Set(ref _level, value); }
        public bool IsLeftToRight => (_level & 1) == 0;
        public Point BaselineOrigin { get => _origin ?? new Point(0, Metrics.Baseline); set => Set(ref _origin, value); }

        internal NativeText Native
        {
            get
            {
                if (_run != null) return _run;
                NativeText.ReleaseForgotten();
                var glyphs = new FerroGlyph[_glyphs.Count];
                for (int i = 0; i < glyphs.Length; i++)
                {
                    var info = _glyphs[i];
                    glyphs[i] = new FerroGlyph { Index = info.GlyphIndex, Cluster = info.GlyphCluster, Advance = info.GlyphAdvance, OffsetX = info.GlyphOffset.X, OffsetY = info.GlyphOffset.Y };
                }
                fixed (char* characters = _text.Span)
                fixed (FerroGlyph* first = glyphs)
                    return _run = new NativeText(FerroImports.GlyphRun(GlyphTypeface.Native.Id, _size, characters, _text.Length, first, glyphs.Length, _origin?.X ?? double.NaN, _origin?.Y ?? double.NaN, _level));
            }
        }

        public GlyphRunMetrics Metrics
        {
            get
            {
                var m = Native.Metrics;
                return new GlyphRunMetrics
                {
                    Baseline = m.Baseline, Width = m.Width, WidthIncludingTrailingWhitespace = m.WidthWithWhitespace, Height = m.Height, TrailingWhitespaceLength = m.TrailingWhitespaceLength,
                    NewLineLength = m.NewLineLength, FirstCluster = m.First, LastCluster = m.Length,
                };
            }
        }

        public Rect Bounds => new(0, 0, Metrics.WidthIncludingTrailingWhitespace, Metrics.Height);

        public Rect InkBounds
        {
            get
            {
                var m = Native.Metrics;
                return new Rect(m.OverhangLeading, m.OverhangAfter, m.OverhangTrailing, m.Extent);
            }
        }

        public Geometry BuildGeometry() => Native.Outline(default) ?? new StreamGeometry();
        public int FindGlyphIndex(int characterIndex) => Native.Hit(8, characterIndex).Index;

        public CharacterHit FindNearestCharacterHit(int index, out double width)
        {
            var hit = Native.Hit(9, index);
            width = hit.Width;
            return new CharacterHit(hit.Index, hit.Trailing);
        }

        public CharacterHit GetCharacterHitFromDistance(double distance, out bool isInside)
        {
            var hit = Native.Hit(0, x: distance);
            isInside = hit.IsInside != 0;
            return new CharacterHit(hit.Index, hit.Trailing);
        }

        public double GetDistanceFromCharacterHit(CharacterHit characterHit) => Native.Hit(1, characterHit.FirstCharacterIndex, characterHit.TrailingLength).X;
        public CharacterHit GetNextCaretCharacterHit(CharacterHit characterHit) => Native.HitOf(2, characterHit);
        public CharacterHit GetPreviousCaretCharacterHit(CharacterHit characterHit) => Native.HitOf(3, characterHit);
        public void Dispose() => _run = null;
    }
}

namespace Avalonia.Media.Fonts.Tables.Cmap
{
    public readonly partial struct CharacterToGlyphMap
    {
        private readonly GlyphTypeface _typeface;
        internal CharacterToGlyphMap(GlyphTypeface typeface) => _typeface = typeface;

        public ushort this[int codePoint] => GetGlyph(codePoint);
        public bool ContainsGlyph(int codePoint) => GetGlyph(codePoint) != 0;
        public void GetGlyphs(ReadOnlySpan<int> codePoints, Span<ushort> glyphIds) => _typeface.GlyphsOf(codePoints, glyphIds);

        public ushort GetGlyph(int codePoint)
        {
            ushort glyph = 0;
            _typeface.GlyphsOf(new ReadOnlySpan<int>(in codePoint), new Span<ushort>(ref glyph));
            return glyph;
        }

        public bool TryGetGlyph(int codePoint, out ushort glyphId) => (glyphId = GetGlyph(codePoint)) != 0;
    }
}
