#nullable enable

namespace Avalonia.Media.TextFormatting
{
    /// <summary>What .NET tells FerroUI of a text: its characters, their runs and their looks (<c>managed_text.rs</c>).</summary>
    internal sealed class TextDescription
    {
        private readonly List<char> _characters = new(), _texts = new();
        private readonly List<ulong> _decorations = new();
        private readonly List<FerroTextRun> _runs = new();
        private readonly List<FerroTextStyle> _styles = new();
        private readonly List<TextRunProperties> _looks = new();

        /// <summary>The runs an application draws itself.</summary>
        internal List<DrawableTextRun> Drawn { get; } = new();

        /// <summary>Puts a text at the end of those of the styles: where it begins, and its length.</summary>
        private (int, int) Put(string text)
        {
            CollectionExtensions.AddRange(_texts, text);
            return (_texts.Count - text.Length, text.Length);
        }

        /// <summary>The number of a look.</summary>
        internal int StyleOf(TextRunProperties look)
        {
            int known = _looks.FindIndex(other => ReferenceEquals(other, look));
            if (known >= 0) return known;
            var typeface = look.Typeface;
            var style = new FerroTextStyle
            {
                Family = typeface.FontFamily is { } family && family != FontFamily.Default ? family.FerroHandle : 0, Style = (int)typeface.Style, Weight = (int)typeface.Weight, Stretch = (int)typeface.Stretch,
                Size = look.FontRenderingEmSize, Alignment = (int)look.BaselineAlignment, Foreground = NativeMedia.Paint(look.ForegroundBrush), Background = NativeMedia.Paint(look.BackgroundBrush),
                Decorations = _decorations.Count, DecorationCount = look.TextDecorations?.Count ?? 0,
            };
            if (look.CultureInfo is { } culture) (style.Culture, style.CultureLength) = Put(culture.Name);
            if (look.FontFeatures is { Count: > 0 } features)
                (style.Features, style.FeaturesLength) = Put(string.Join(",", features.Select(static f => string.Create(CultureInfo.InvariantCulture, $"{f.Tag}[{f.Start}:{(f.End < 0 ? "" : f.End)}]={f.Value}"))));
            foreach (var decoration in look.TextDecorations ?? []) _decorations.Add(decoration.FerroHandle);
            _looks.Add(look);
            _styles.Add(style);
            return _styles.Count - 1;
        }

        /// <summary>Reads a source from a character to the end of its line, or of all its paragraphs.</summary>
        internal void Read(ITextSource source, int first, TextRunProperties look, bool onlyLine)
        {
            for (int index = first; source.GetTextRun(index) is { Length: > 0 } run; index += run.Length)
            {
                var described = new FerroTextRun { Length = run.Length };
                if (run is TextEndOfLine) described.Kind = run is TextEndOfParagraph ? 2 : 1;
                else described.Style = StyleOf(run.Properties ?? look);
                if (run is DrawableTextRun own and not ShapedTextRun)
                {
                    (described.Kind, described.Number, described.Width, described.Height, described.Baseline) = (3, Drawn.Count, own.Size.Width, own.Size.Height, own.Baseline);
                    Drawn.Add(own);
                }
                else if (described.Kind == 0) CollectionExtensions.AddRange(_characters, run.Text.Span);
                _runs.Add(described);
                if (run is TextEndOfParagraph || onlyLine && run is TextEndOfLine) break;
            }
        }

        /// <summary>Gives the whole of it to FerroUI: the handle of the line it makes of it, of the layout, or of a line it shortens.</summary>
        internal ulong Send(FerroText text, TextParagraphProperties? paragraph, bool isLayout = false, ulong shortened = 0)
        {
            if (paragraph != null)
            {
                text.Style = StyleOf(paragraph.DefaultTextRunProperties);
                (text.Flow, text.Alignment, text.Wrapping) = ((int)paragraph.FlowDirection, (int)paragraph.TextAlignment, (int)paragraph.TextWrapping);
                (text.IsFirstLine, text.IsCollapsible) = (paragraph.FirstLineInParagraph ? 1 : 0, paragraph.AlwaysCollapsible ? 1 : 0);
                (text.LineHeight, text.Indent, text.LetterSpacing) = (paragraph.LineHeight, paragraph.Indent, paragraph.LetterSpacing);
            }
            FerroSharedRing.FlushIfPending();
            var made = FerroImports.TextCreate(text, isLayout, shortened, CollectionsMarshal.AsSpan(_characters), CollectionsMarshal.AsSpan(_runs), CollectionsMarshal.AsSpan(_styles), CollectionsMarshal.AsSpan(_texts), CollectionsMarshal.AsSpan(_decorations));
            GC.KeepAlive(_looks);
            return made;
        }

        private readonly record struct Place(double Number, Point At);

        /// <summary>Draws a text, and then the runs of an application in it at the places FerroUI has for them.</summary>
        internal static void Draw(DrawingContext context, ulong text, Point origin, List<DrawableTextRun> drawn)
        {
            if (((FerroDrawingContext)context).DrawText(text, origin) == 0) return;
            foreach (var place in FerroImports.TextPlaces<Place>()) drawn[(int)place.Number].Draw(context, place.At);
        }
    }

    /// <summary>A text and the looks of its parts: FerroUI says where each of them counts.</summary>
    internal sealed class FormattedTextSource(string text, TextRunProperties look, IReadOnlyList<ValueSpan<TextRunProperties>>? looks) : ITextSource
    {
        private readonly FerroTextPart[] _parts = looks is not { Count: > 0 } ? []
            : FerroImports.TextParts<FerroTextPart>(text, looks.Select((part, i) => new FerroTextPart { Start = part.Start, Length = part.Length, Look = part.Value == look ? 0 : i + 1 }).ToArray());

        public TextRun? GetTextRun(int index)
        {
            if (index >= text.Length) return null;
            var part = Array.Find(_parts, part => index < part.Start + part.Length);
            return new TextCharacters(text.AsMemory(index, (part.Length == 0 ? text.Length : part.Start + part.Length) - index), part.Look == 0 ? look : looks![part.Look - 1].Value);
        }
    }

    internal sealed class TextFormatterImpl : TextFormatter
    {
        public override TextLine? FormatLine(ITextSource textSource, int firstTextSourceIndex, double paragraphWidth, TextParagraphProperties paragraphProperties, TextLineBreak? previousLineBreak = null)
        {
            var description = new TextDescription();
            description.Read(textSource, firstTextSourceIndex, paragraphProperties.DefaultTextRunProperties, onlyLine: true);
            var line = description.Send(new() { First = firstTextSourceIndex, MaxWidth = paragraphWidth, MaxHeight = double.PositiveInfinity }, paragraphProperties);
            return line == 0 ? null : new NativeTextLine(line, description.Drawn, textSource, paragraphProperties);
        }
    }

    /// <summary>A line of text, which FerroUI has, with the runs of .NET in it.</summary>
    internal sealed partial class NativeTextLine
    {
        private readonly ITextSource _source;
        private readonly TextParagraphProperties _paragraph;
        private readonly List<DrawableTextRun> _drawn;
        private IReadOnlyList<TextRun>? _runs;

        internal NativeTextLine(ulong line, List<DrawableTextRun> drawn, ITextSource source, TextParagraphProperties paragraph) : this(line) => (_drawn, _source, _paragraph) = (drawn, source, paragraph);

        public override IReadOnlyList<TextRun> TextRuns => _runs ??= ReadRuns();
        public override TextLineBreak? TextLineBreak => TextRuns.LastOrDefault() as TextEndOfLine is var end && end is null && _source.GetTextRun(FirstTextSourceIndex + Length) is null ? null : new TextLineBreak(end, _paragraph.FlowDirection);

        private TextRun[] ReadRuns()
        {
            int index = FirstTextSourceIndex;
            return Array.ConvertAll(FerroImports.TextRuns<FerroTextRun>(FerroHandle), run =>
            {
                var own = _source.GetTextRun(index);
                index += run.Length;
                return run.Kind switch
                {
                    3 => _drawn[run.Number],
                    1 => own as TextEndOfLine ?? new TextEndOfLine(run.Length),
                    _ when own is { Text.Length: > 0 } => new TextCharacters(own.Text[..Math.Min(own.Text.Length, run.Length)], own.Properties ?? _paragraph.DefaultTextRunProperties),
                    _ => own ?? new TextEndOfParagraph(run.Length),
                };
            });
        }

        public override void Draw(DrawingContext drawingContext, Point lineOrigin) => TextDescription.Draw(drawingContext, FerroHandle, lineOrigin, _drawn);

        public override IReadOnlyList<TextBounds> GetTextBounds(int firstTextSourceCharacterIndex, int textLength)
        {
            var all = new List<TextBounds>();
            foreach (var hit in FerroImports.TextBounds<FerroTextHit>(FerroHandle, firstTextSourceCharacterIndex, textLength))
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
            var description = new TextDescription();
            description.StyleOf(how.Symbol?.Properties ?? _paragraph.DefaultTextRunProperties);
            var made = description.Send(new() { Trimming = how is TextTrailingWordEllipsis ? 2 : 1, Flow = (int)how.FlowDirection, MaxWidth = how.Width, MaxHeight = double.PositiveInfinity }, null, shortened: FerroHandle);
            return made == 0 ? this : new NativeTextLine(made, _drawn, _source, _paragraph);
        }

        public override void Justify(JustificationProperties justificationProperties)
        {
            FerroNative.Check(FerroImports.TextJustify(FerroHandle, justificationProperties.Width));
            _isMeasured = false;
        }

        public override void Dispose() { }
    }

    public partial class TextLayout
    {
        /// <summary>The trimmings by their numbers.</summary>
        private static readonly TextTrimming[] s_trimmings = [TextTrimming.None, TextTrimming.CharacterEllipsis, TextTrimming.WordEllipsis, TextTrimming.PrefixCharacterEllipsis, TextTrimming.LeadingCharacterEllipsis, TextTrimming.PathSegmentEllipsis];
        private List<DrawableTextRun> _drawn = null!;

        /// <summary>Gives FerroUI the text.</summary>
        private void CreateLayout()
        {
            var description = new TextDescription();
            description.Read(_textSource, 0, _paragraphProperties.DefaultTextRunProperties, onlyLine: false);
            var made = description.Send(new() { Trimming = Math.Max(0, Array.IndexOf(s_trimmings, _textTrimming)), MaxWidth = MaxWidth, MaxHeight = MaxHeight, MaxLines = MaxLines }, _paragraphProperties, isLayout: true);
            (_ferro, _drawn) = (made != 0 ? new(made) : throw new InvalidOperationException("The text can not be formatted."), description.Drawn);
        }

        public void Draw(DrawingContext context, Point origin) => TextDescription.Draw(context, FerroHandle, origin, _drawn);
        public void Dispose() { }
    }
}
