#nullable enable

namespace Avalonia.Media.TextFormatting
{
    /// <summary>The objects of an application in a text: the looks of its runs, which FerroUI knows by their numbers, and the runs it draws itself.</summary>
    internal readonly record struct TextObjects(List<TextRunProperties> Looks, List<DrawableTextRun> Drawn);

    /// <summary>What .NET tells FerroUI of a text: its characters, their runs and their looks (<c>managed_text.rs</c>).</summary>
    internal sealed class TextDescription(TextObjects objects)
    {
        private readonly List<char> _characters = new(), _texts = new();
        private readonly List<ulong> _decorations = new();
        private readonly List<FerroTextRun> _runs = new();
        private readonly List<FerroTextStyle> _styles = new();
        /// <summary>What has to live until FerroUI has read it: the looks with their places in the list of them, and glyphs.</summary>
        private readonly Dictionary<object, int> _looks = new(ReferenceEqualityComparer.Instance);

        internal TextDescription() : this(new([], [])) { }
        internal TextObjects Objects => objects;

        /// <summary>Puts a text at the end of those of the styles: where it begins, and its length.</summary>
        private (int, int) Put(string text)
        {
            CollectionExtensions.AddRange(_texts, text);
            return (_texts.Count - text.Length, text.Length);
        }

        /// <summary>The place of a look in the list of them.</summary>
        private int StyleOf(TextRunProperties look)
        {
            if (_looks.TryGetValue(look, out int known)) return known;
            objects.Looks.Add(look);
            var style = look.Sent with { Number = objects.Looks.Count - 1, Decorations = _decorations.Count, DecorationCount = look.TextDecorations?.Count ?? 0 };
            if (look.CultureInfo is { } culture) (style.Culture, style.CultureLength) = Put(culture.Name);
            if (look.FontFeatures is { Count: > 0 } features) (style.Features, style.FeaturesLength) = Put(string.Join(",", features));
            if (look.TextDecorations is { } decorations) foreach (var decoration in decorations) _decorations.Add(decoration.FerroHandle);
            _styles.Add(style);
            return _looks[look] = _styles.Count - 1;
        }

        /// <summary>Reads a source from a character to the end of its line, or of all its paragraphs.</summary>
        internal void Read(ITextSource source, int first, TextRunProperties look, bool onlyLine)
        {
            for (int index = first; source.GetTextRun(index) is { Length: > 0 } run; index += run.Length)
            {
                Add(run, look);
                if (run is TextEndOfParagraph || onlyLine && run is TextEndOfLine) break;
            }
        }

        internal TextDescription Add(TextRun run, TextRunProperties look)
        {
            if (run is ShapedTextRun { ShapedBuffer: { } glyphs }) return Add(glyphs, run.Properties ?? look);
            var described = new FerroTextRun { Length = run.Length };
            if (run is TextEndOfLine) described.Kind = run is TextEndOfParagraph ? 2 : 1;
            else described.Style = StyleOf(run.Properties ?? look);
            if (run is DrawableTextRun own)
            {
                (described.Kind, described.Number, described.Width, described.Height, described.Baseline) = (3, objects.Drawn.Count, own.Size.Width, own.Size.Height, own.Baseline);
                objects.Drawn.Add(own);
            }
            else if (described.Kind == 0) CollectionExtensions.AddRange(_characters, run.Text.Span);
            _runs.Add(described);
            return this;
        }

        internal TextDescription Add(ShapedBuffer glyphs, TextRunProperties look)
        {
            _runs.Add(new() { Kind = 4, Length = glyphs.Text.Length, Style = StyleOf(look), Shaped = glyphs.FerroHandle });
            _looks.TryAdd(glyphs, 0);
            return this;
        }

        /// <summary>The number of a way to shorten a line that FerroUI has, 0 for one of an application.</summary>
        internal static int KindOf(TextCollapsingProperties how) => how switch { TextTrailingCharacterEllipsis => 1, TextTrailingWordEllipsis => 2, TextLeadingPrefixCharacterEllipsis => 3, TextPathSegmentEllipsis => 4, _ => 0 };

        /// <summary>Says how a line of the text is shortened: the last run stands where the characters are left out.</summary>
        internal FerroText Shorten(FerroText text, TextCollapsingProperties how, TextRunProperties look)
        {
            Add(how.Symbol, look);
            return text with { Trimming = Math.Max(1, KindOf(how)), PrefixLength = (how as TextLeadingPrefixCharacterEllipsis)?.PrefixLength ?? 0 };
        }

        /// <summary>Gives the whole of it to FerroUI: the handle of what it makes of it, which <paramref name="what"/> says, and of the line it may be about.</summary>
        internal ulong Send(FerroText text, TextParagraphProperties paragraph, int what = 0, ulong of = 0)
        {
            (text.Paragraph, text.Style) = (paragraph.Sent, StyleOf(paragraph.DefaultTextRunProperties));
            return Send(text, what, of);
        }

        internal ulong Send(FerroText text, int what, ulong of = 0)
        {
            FerroChanges.TakeIfPending();
            var made = FerroImports.TextCreate(text, what, of, CollectionsMarshal.AsSpan(_characters), CollectionsMarshal.AsSpan(_runs), CollectionsMarshal.AsSpan(_styles), CollectionsMarshal.AsSpan(_texts), CollectionsMarshal.AsSpan(_decorations));
            GC.KeepAlive(_looks);
            return made != 0 || what is not (1 or 6) ? made : throw new InvalidOperationException("The text can not be formatted.");
        }

        private readonly record struct Place(double Number, Point At);

        /// <summary>Draws a text, and then the runs of an application in it at the places FerroUI has for them.</summary>
        internal static void Draw(DrawingContext context, FerroOwned text, Point origin, List<DrawableTextRun>? drawn = null)
        {
            var to = (FerroDrawingContext)context;
            if (drawn is not { Count: > 0 }) to.DrawLines(text, origin);
            else foreach (var place in FerroImports.TextDraw<Place>(to.Drawing, text.Handle, origin.X, origin.Y)) drawn[(int)place.Number].Draw(context, place.At);
        }
    }

    /// <summary>A text and the looks of its parts: FerroUI says where each of them counts.</summary>
    internal sealed class FormattedTextSource(string text, TextRunProperties look, IReadOnlyList<ValueSpan<TextRunProperties>>? looks) : ITextSource
    {
        private readonly FerroTextPart[] _parts = looks is not { Count: > 0 } ? [new() { Length = text.Length }]
            : FerroImports.TextParts<FerroTextPart>(text, looks.Select((part, i) => new FerroTextPart { Start = part.Start, Length = part.Length, Look = part.Value == look ? 0 : i + 1 }).ToArray());

        public TextRun? GetTextRun(int index) => Array.Find(_parts, part => index < part.Start + part.Length) is not { Length: > 0 } part ? null
            : new TextCharacters(text.AsMemory(index, part.Start + part.Length - index), part.Look == 0 ? look : looks![part.Look - 1].Value);
    }

    internal sealed class TextFormatterImpl : TextFormatter
    {
        public override TextLine? FormatLine(ITextSource textSource, int firstTextSourceIndex, double paragraphWidth, TextParagraphProperties paragraphProperties, TextLineBreak? previousLineBreak = null)
            => FormatLine(textSource, firstTextSourceIndex, paragraphWidth, paragraphProperties, previousLineBreak, null);

        public override TextLine? FormatLine(ITextSource textSource, int firstTextSourceIndex, double paragraphWidth, TextParagraphProperties paragraphProperties, TextLineBreak? previousLineBreak, TextRunCache? textRunCache)
        {
            var before = previousLineBreak?.Line;
            var text = new FerroText { First = firstTextSourceIndex, MaxWidth = paragraphWidth, MaxHeight = double.PositiveInfinity, Before = before?.FerroHandle ?? 0, BeforeEnds = previousLineBreak switch { null => 0, { TextEndOfLine: TextEndOfParagraph } => 2, _ => 1 } };
            // A line that was wrapped has the rest of its characters, shaped: the source is read only where somebody took them already.
            var line = before != null && previousLineBreak!.IsSplit ? Line(new(before._objects), 0) : null;
            if (line == null)
            {
                var description = new TextDescription();
                description.Read(textSource, firstTextSourceIndex, paragraphProperties.DefaultTextRunProperties, onlyLine: true);
                line = Line(description, textRunCache?.FerroHandle ?? 0);
            }
            GC.KeepAlive(textRunCache);
            GC.KeepAlive(before);
            return line;

            TextLine? Line(TextDescription description, ulong cache)
                => description.Send(text, paragraphProperties, 0, cache) is not 0 and var made ? new NativeTextLine(made, description.Objects, textSource, paragraphProperties) : null;
        }
    }

    public partial class TextLineBreak
    {
        /// <summary>The line of FerroUI that ends here, which has what is left of the characters of a wrapped one.</summary>
        internal NativeTextLine? Line { get; init; }
    }

    /// <summary>A line of text, which FerroUI has, with the runs of .NET in it.</summary>
    internal sealed partial class NativeTextLine
    {
        private readonly ITextSource _source;
        private readonly TextParagraphProperties _paragraph;
        internal readonly TextObjects _objects;
        private IReadOnlyList<TextRun>? _runs;
        private TextLineBreak? _end;

        /// <summary>The look of the paragraph; a line FerroUI made of its own has that of its first characters.</summary>
        private TextRunProperties Look => _paragraph?.DefaultTextRunProperties ?? TextRuns.FirstOrDefault(static run => run.Properties != null)?.Properties ?? new GenericTextRunProperties(Typeface.Default);
        private TextObjects Copies => _objects.Looks is null ? new([], []) : new([.. _objects.Looks], [.. _objects.Drawn]);

        internal NativeTextLine(ulong line, TextObjects objects, ITextSource source, TextParagraphProperties paragraph) : this(line) => (_objects, _source, _paragraph) = (objects, source, paragraph);

        public override IReadOnlyList<TextRun> TextRuns => _runs ??= Read(FerroHandle, _objects);
        public override TextLineBreak? TextLineBreak => _end ??= FerroImports.TextLineEnd(FerroHandle) is >= 0 and var end ? new((end & 4) != 0 ? TextRuns.OfType<TextEndOfLine>().FirstOrDefault() : null, (FlowDirection)(end >> 1 & 1), (end & 1) != 0) { Line = this } : null;

        private TextRun[] Read(ulong text, TextObjects objects)
        {
            int index = FirstTextSourceIndex;
            return Array.ConvertAll<FerroTextRun, TextRun>(FerroImports.TextRuns<FerroTextRun>(text), run =>
            {
                index += run.Length;
                return run.Kind switch
                {
                    3 => objects.Drawn[run.Number],
                    4 when run.Style < 0 || objects.Looks is null => new ShapedTextRun(run.Shaped, LookOf(run.Shaped), false),
                    4 => new ShapedTextRun(run.Shaped, objects.Looks.ElementAtOrDefault(run.Style) ?? _paragraph.DefaultTextRunProperties, run.Number != 0),
                    _ => _source?.GetTextRun(index - run.Length) as TextEndOfLine ?? (run.Kind == 2 ? new TextEndOfParagraph(run.Length) : new TextEndOfLine(run.Length)),
                };
            });
        }

        /// <summary>The look of a run FerroUI made of its own.</summary>
        private static unsafe TextRunProperties LookOf(ulong run)
        {
            FerroTextLook look;
            FerroNative.Check(FerroImports.TextLook(run, &look));
            string words = Encoding.UTF8.GetString(look.Words, (int)look.WordsLength), culture = words[..look.CultureLength], features = words[look.CultureLength..];
            var decorations = look.DecorationCount == 0 ? null : new TextDecorationCollection(new ReadOnlySpan<ulong>(look.Decorations, (int)look.DecorationCount).ToArray().Select(static handle => FerroObjects.Take<TextDecoration>(handle)!));
            return new GenericTextRunProperties(FontManager.TypefaceOf(look.Typeface), look.FontRenderingEmSize, decorations, Controls.NativeResources.Read(&look.ForegroundBrush) as IBrush, Controls.NativeResources.Read(&look.BackgroundBrush) as IBrush,
                (BaselineAlignment)look.BaselineAlignment, culture.Length == 0 ? null : new System.Globalization.CultureInfo(culture), features.Length == 0 ? null : FontFeatureCollection.Parse(features));
        }

        public override void Draw(DrawingContext drawingContext, Point lineOrigin) => TextDescription.Draw(drawingContext, _ferro, lineOrigin, _objects.Drawn);

        public override IReadOnlyList<TextBounds> GetTextBounds(int firstTextSourceCharacterIndex, int textLength)
        {
            var all = new List<TextBounds>();
            foreach (var hit in FerroImports.TextBounds<FerroTextHit>(FerroHandle, firstTextSourceCharacterIndex, textLength))
            {
                var rect = new Rect(hit.X, hit.Y, hit.Width, hit.Height);
                if (hit.IsInside == 0) all.Add(new TextBounds(rect, (FlowDirection)hit.Flow, new List<TextRunBounds>()));
                else all[^1].TextRunBounds.Add(new TextRunBounds(rect, hit.Index, hit.Trailing, TextRuns[hit.Position]));
            }
            return all;
        }

        public override TextLine Collapse(params TextCollapsingProperties?[] collapsingPropertiesList)
        {
            if (collapsingPropertiesList.FirstOrDefault() is not { } how) return this;
            var description = new TextDescription(Copies);
            ulong made;
            if (TextDescription.KindOf(how) != 0) made = Shorten(description, how, 2);
            else if (how.Collapse(this) is { } runs)
            {
                foreach (var run in runs) description.Add(run, Look);
                made = description.Send(default, _paragraph ?? new GenericTextParagraphProperties(Look), 4, FerroHandle);
            }
            else return this;
            return made == 0 ? this : new NativeTextLine(made, description.Objects, _source, _paragraph);
        }

        private ulong Shorten(TextDescription description, TextCollapsingProperties how, int what)
            => description.Send(description.Shorten(new() { Paragraph = new() { FlowDirection = (int)how.FlowDirection }, MaxWidth = how.Width }, how, Look), what, FerroHandle);

        /// <summary>The runs a line is shortened to, null where it fits.</summary>
        internal TextRun[]? RunsBy(TextCollapsingProperties how) => Taken(description => Shorten(description, how, 3));

        /// <summary>The runs of the first characters of the line, and what stands for the others.</summary>
        internal TextRun[]? RunsTo(int length, TextRun symbol) => Taken(description => description.Add(symbol, Look).Send(new() { PrefixLength = length }, 5, FerroHandle));

        private TextRun[]? Taken(Func<TextDescription, ulong> make)
        {
            var description = new TextDescription(Copies);
            using var made = new FerroBound.Temporary(make(description), this);
            return made.Handle == 0 ? null : Read(made.Handle, description.Objects);
        }

        public override void Justify(JustificationProperties justificationProperties)
        {
            justificationProperties.Justify(this);
            FerroNative.Check(FerroImports.TextJustify(FerroHandle));
            _isMeasured = false;
        }

        public override void Dispose() => _ferro.Release();
    }

    public partial class ShapedTextRun
    {
        public ShapedTextRun(ShapedBuffer shapedBuffer, TextRunProperties properties) : this(new TextDescription().Add(shapedBuffer, properties).Send(default, 6), properties, false) { }
        /// <summary>The symbol the characters of a run are.</summary>
        internal ShapedTextRun(TextRun run, FlowDirection flow) : this(new TextDescription().Add(run, run.Properties!).Send(new() { Paragraph = new() { FlowDirection = (int)flow } }, 6), run.Properties!, false) { }
        /// <summary>A run FerroUI made for a look, with another typeface where that of the look has no glyphs for it.</summary>
        internal ShapedTextRun(ulong run, TextRunProperties look, bool isOther) : this(run)
        {
            Properties = look;
            if (!isOther || ShapedBuffer.GlyphTypeface is not { } other) return;
            Properties = new GenericTextRunProperties(new Typeface(new FontFamily(other.FamilyName), other.Style, other.Weight, other.Stretch), look.FontRenderingEmSize, look.TextDecorations, look.ForegroundBrush, look.BackgroundBrush, look.BaselineAlignment, look.CultureInfo, look.FontFeatures);
        }

        public override TextRunProperties Properties { get; }
        public override void Draw(DrawingContext drawingContext, Point origin) => TextDescription.Draw(drawingContext, _ferro, origin);
    }

    public partial class TextLeadingPrefixCharacterEllipsis
    {
        internal readonly int PrefixLength;

        public TextLeadingPrefixCharacterEllipsis(string ellipsis, int prefixLength, double width, TextRunProperties textRunProperties, FlowDirection flowDirection)
        {
            ArgumentOutOfRangeException.ThrowIfNegative(prefixLength);
            (PrefixLength, Width, Symbol, FlowDirection) = (prefixLength, width, new TextCharacters(ellipsis, textRunProperties), flowDirection);
        }
    }

    public partial class TextLayout
    {
        private TextObjects _objects;

        /// <summary>Gives FerroUI the text.</summary>
        private void CreateLayout()
        {
            var (description, look) = (new TextDescription(), _paragraphProperties.DefaultTextRunProperties);
            description.Read(_textSource, 0, look, onlyLine: false);
            var text = new FerroText { MaxWidth = MaxWidth, MaxHeight = MaxHeight, MaxLines = MaxLines };
            if (_textTrimming != TextTrimming.None) text = description.Shorten(text, _textTrimming.CreateCollapsingProperties(new(MaxWidth, look, _paragraphProperties.FlowDirection)), look);
            (_ferro, _objects) = (new(description.Send(text, _paragraphProperties, 1)), description.Objects);
        }

        public void Draw(DrawingContext context, Point origin) => TextDescription.Draw(context, _ferro, origin, _objects.Drawn);
    }
}
