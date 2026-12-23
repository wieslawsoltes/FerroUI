#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Threading;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform;

namespace Avalonia.Input
{
    public partial class InputElement
    {
        private GestureRecognizers.GestureRecognizerCollection? _gestureRecognizers;

        public GestureRecognizers.GestureRecognizerCollection GestureRecognizers
            => _gestureRecognizers ??= new GestureRecognizers.GestureRecognizerCollection(this);
    }

    public partial class SwipeGestureEventArgs
    {
        private static int s_nextId;

        internal static int GetNextFreeId() => Interlocked.Increment(ref s_nextId);

        public SwipeGestureEventArgs(int id, Vector delta, Vector velocity)
            : base(InputElement.SwipeGestureEvent)
        {
            Id = id;
            Delta = delta;
            Velocity = velocity;
            SwipeDirection = ComputeDirection(delta);
        }

        protected internal SwipeGestureEventArgs()
            : base(InputElement.SwipeGestureEvent) { }

        public Vector Delta { get; }
        public int Id { get; }
        public SwipeDirection SwipeDirection { get; }
        public Vector Velocity { get; }

        private static SwipeDirection ComputeDirection(Vector delta)
        {
            if (Math.Abs(delta.X) >= Math.Abs(delta.Y))
                return delta.X >= 0 ? SwipeDirection.Left : SwipeDirection.Right;
            return delta.Y >= 0 ? SwipeDirection.Up : SwipeDirection.Down;
        }
    }

    public partial class SwipeGestureEndedEventArgs
    {
        public SwipeGestureEndedEventArgs(int id, Vector velocity)
            : base(InputElement.SwipeGestureEndedEvent)
        {
            Id = id;
            Velocity = velocity;
        }

        protected internal SwipeGestureEndedEventArgs()
            : base(InputElement.SwipeGestureEndedEvent) { }

        public int Id { get; }
        public Vector Velocity { get; }
    }
}

namespace Avalonia.Input.GestureRecognizers
{
    public abstract partial class GestureRecognizer
    {
        private IInputElement? _target;

        protected GestureRecognizer() { }

        protected override ulong CreateNativeFerroHandle() => 0;

        protected internal IInputElement? Target
        {
            get => _target;
            internal set => _target = value;
        }

        protected void Capture(IPointer pointer)
        {
            if (pointer != null && _target != null)
                pointer.Capture(_target);
        }

        protected abstract void PointerCaptureLost(IPointer pointer);
        protected abstract void PointerMoved(PointerEventArgs e);
        protected abstract void PointerPressed(PointerPressedEventArgs e);
        protected abstract void PointerReleased(PointerReleasedEventArgs e);

        internal void OnPointerPressedInternal(PointerPressedEventArgs e) => PointerPressed(e);
        internal void OnPointerMovedInternal(PointerEventArgs e) => PointerMoved(e);
        internal void OnPointerReleasedInternal(PointerReleasedEventArgs e) => PointerReleased(e);
        internal void OnPointerCaptureLostInternal(IPointer pointer) => PointerCaptureLost(pointer);
    }

    public partial class GestureRecognizerCollection
    {
        private readonly IInputElement? _inputElement;
        private readonly List<GestureRecognizer> _recognizers = new();
        private bool _hooked;

        public GestureRecognizerCollection(IInputElement inputElement)
        {
            _inputElement = inputElement ?? throw new ArgumentNullException(nameof(inputElement));
        }

        protected internal GestureRecognizerCollection() { }

        public int Count => _recognizers.Count;

        private void EnsureHooked()
        {
            if (_hooked || _inputElement is not Interactive interactive) return;
            _hooked = true;
            interactive.AddHandler(InputElement.PointerPressedEvent, OnPointerPressed, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerMovedEvent, OnPointerMoved, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerReleasedEvent, OnPointerReleased, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
            interactive.AddHandler(InputElement.PointerCaptureLostEvent, OnPointerCaptureLost, RoutingStrategies.Direct | RoutingStrategies.Bubble, handledEventsToo: true);
        }

        private void OnPointerPressed(object? sender, PointerPressedEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerPressedInternal(e);
        }

        private void OnPointerMoved(object? sender, PointerEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerMovedInternal(e);
        }

        private void OnPointerReleased(object? sender, PointerReleasedEventArgs e)
        {
            if (e.Pointer is Pointer p && p.IsGestureRecognitionSkipped) return;
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerReleasedInternal(e);
        }

        private void OnPointerCaptureLost(object? sender, PointerCaptureLostEventArgs e)
        {
            for (int i = 0; i < _recognizers.Count; i++)
                _recognizers[i].OnPointerCaptureLostInternal(e.Pointer);
        }

        public void Add(GestureRecognizer recognizer)
        {
            if (recognizer is null) throw new ArgumentNullException(nameof(recognizer));
            EnsureHooked();
            recognizer.Target = _inputElement;
            _recognizers.Add(recognizer);
        }

        public bool Remove(GestureRecognizer recognizer)
        {
            if (recognizer is null) return false;
            if (_recognizers.Remove(recognizer))
            {
                recognizer.Target = null;
                return true;
            }
            return false;
        }

        public IEnumerator<GestureRecognizer> GetEnumerator() => _recognizers.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _recognizers.GetEnumerator();
    }

    public partial class SwipeGestureRecognizer
    {
        private bool _swiping;
        private Point _trackedRootPoint;
        private IPointer? _tracking;
        private int _id;
        private Vector _velocity;
        private long _lastTimestamp;
        private const double DefaultTapSize = 10;

        public SwipeGestureRecognizer() { }

        protected override void PointerPressed(PointerPressedEventArgs e)
        {
            if (!IsEnabled) return;

            var point = e.GetCurrentPoint(null);
            if ((e.Pointer.Type is PointerType.Touch or PointerType.Pen ||
                 (IsMouseEnabled && e.Pointer.Type == PointerType.Mouse))
                && point.Properties.IsLeftButtonPressed)
            {
                EndGesture();
                _tracking = e.Pointer;
                _id = SwipeGestureEventArgs.GetNextFreeId();
                _trackedRootPoint = point.Position;
                _velocity = default;
                _lastTimestamp = 0;
            }
        }

        protected override void PointerMoved(PointerEventArgs e)
        {
            if (e.Pointer != _tracking) return;

            var rootPoint = e.GetPosition(null);
            var threshold = GetEffectiveThreshold();

            if (!_swiping)
            {
                var horizontalTriggered = CanHorizontallySwipe && Math.Abs(_trackedRootPoint.X - rootPoint.X) > threshold;
                var verticalTriggered = CanVerticallySwipe && Math.Abs(_trackedRootPoint.Y - rootPoint.Y) > threshold;

                if (horizontalTriggered || verticalTriggered)
                {
                    _swiping = true;
                    _trackedRootPoint = new Point(
                        horizontalTriggered
                            ? _trackedRootPoint.X - (_trackedRootPoint.X >= rootPoint.X ? threshold : -threshold)
                            : rootPoint.X,
                        verticalTriggered
                            ? _trackedRootPoint.Y - (_trackedRootPoint.Y >= rootPoint.Y ? threshold : -threshold)
                            : rootPoint.Y);
                    Capture(e.Pointer);
                }
            }

            if (_swiping)
            {
                var delta = _trackedRootPoint - rootPoint;
                var now = Stopwatch.GetTimestamp();
                if (_lastTimestamp > 0)
                {
                    var elapsedSeconds = (double)(now - _lastTimestamp) / Stopwatch.Frequency;
                    if (elapsedSeconds > 0)
                    {
                        var instantVelocity = delta / elapsedSeconds;
                        _velocity = _velocity * 0.5 + instantVelocity * 0.5;
                    }
                }
                _lastTimestamp = now;

                Target?.RaiseEvent(new SwipeGestureEventArgs(_id, delta, _velocity));
                _trackedRootPoint = rootPoint;
                e.Handled = true;
            }
        }

        protected override void PointerCaptureLost(IPointer pointer)
        {
            if (pointer == _tracking)
                EndGesture();
        }

        protected override void PointerReleased(PointerReleasedEventArgs e)
        {
            if (e.Pointer == _tracking && _swiping)
            {
                e.Handled = true;
                EndGesture();
            }
        }

        private void EndGesture()
        {
            _tracking = null;
            if (_swiping)
            {
                _swiping = false;
                var endedArgs = new SwipeGestureEndedEventArgs(_id, _velocity);
                _velocity = default;
                _lastTimestamp = 0;
                _id = 0;
                Target?.RaiseEvent(endedArgs);
            }
        }

        private double GetEffectiveThreshold()
        {
            var configured = Threshold;
            if (configured > 0) return configured;
            var tapSize = AvaloniaLocator.Current?.GetService<IPlatformSettings>()
                ?.GetTapSize(PointerType.Touch).Height ?? DefaultTapSize;
            return tapSize / 2;
        }
    }
}

namespace Avalonia.Media.TextFormatting.Unicode
{
    public readonly partial struct Codepoint
    {
        private readonly uint _value;

        public static Codepoint ReplacementCodepoint => new('\uFFFD');

        public Codepoint(uint value) => _value = value;

        public uint Value => _value;

        public GeneralCategory GeneralCategory => ClassifyGeneralCategory(_value);

        public Script Script => ClassifyScript(_value);

        public BidiClass BiDiClass => ClassifyBiDiClass(_value);

        public BidiPairedBracketType PairedBracketType => TryGetPairedBracket(out _)
            ? (IsOpenBracket(_value) ? BidiPairedBracketType.Open : BidiPairedBracketType.Close)
            : BidiPairedBracketType.None;

        public LineBreakClass LineBreakClass => _value switch
        {
            0x000A => LineBreakClass.LineFeed,
            0x000D => LineBreakClass.CarriageReturn,
            0x0020 => LineBreakClass.Space,
            _ => LineBreakClass.Alphabetic,
        };

        public WordBreakClass WordBreakClass => WordBreakClass.Other;
        public SentenceBreakClass SentenceBreakClass => SentenceBreakClass.Other;
        public GraphemeBreakClass GraphemeBreakClass => GraphemeBreakClass.Other;

        public EastAsianWidthClass EastAsianWidthClass => ClassifyEastAsianWidth(_value);

        public bool IsEastAsian => EastAsianWidthClass is EastAsianWidthClass.Fullwidth or EastAsianWidthClass.Halfwidth or EastAsianWidthClass.Wide;

        public bool IsEmoji => (_value >= 0x1F300 && _value <= 0x1FAFF) || (_value >= 0x2600 && _value <= 0x27BF);
        public bool HasEmojiPresentation => (_value >= 0x1F300 && _value <= 0x1FAFF);
        public bool IsDefaultIgnorable => _value is 0x00AD or 0x034F or 0x061C or 0x200B or 0x200C or 0x200D or 0x2060 or 0xFEFF
            || (_value >= 0xFE00 && _value <= 0xFE0F) || (_value >= 0xE0100 && _value <= 0xE01EF);

        public bool IsBreakChar => _value is 0x000A or 0x000B or 0x000C or 0x000D or 0x0085 or 0x2028 or 0x2029;

        public bool IsWhiteSpace
        {
            get
            {
                const ulong mask =
                    (1UL << (int)GeneralCategory.Control) |
                    (1UL << (int)GeneralCategory.Format) |
                    (1UL << (int)GeneralCategory.SpaceSeparator);
                return ((1UL << (int)GeneralCategory) & mask) != 0UL;
            }
        }

        public bool HasScriptExtension(Script script)
        {
            if (script == Script.Unknown)
                return false;

            // Explicit UAX #24 Script_Extensions sets for shared codepoints
            switch (_value)
            {
                // Hiragana / Katakana shared marks (scx={Hira, Kana})
                case 0x3031:
                case 0x3032:
                case 0x3033:
                case 0x3034:
                case 0x3035:
                case 0x3099:
                case 0x309A:
                case 0x309B:
                case 0x309C:
                case 0x30A0:
                case 0x30FC:
                case 0xFF70:
                    return script is Script.Hiragana or Script.Katakana;

                // U+0640 ARABIC TATWEEL: scx={Adlm, Arab, Mand, Mani, Ougr, Phlp, Rohg, Sogd, Syrc}
                case 0x0640:
                    return script is Script.Adlam or Script.Arabic or Script.Mandaic or Script.Manichaean
                        or Script.OldUyghur or Script.PsalterPahlavi or Script.HanifiRohingya
                        or Script.Sogdian or Script.Syriac;

                // Arabic-Syriac-Thaana punctuation (U+060C, U+061B, U+061F)
                case 0x060C:
                case 0x061B:
                case 0x061F:
                    return script is Script.Arabic or Script.Syriac or Script.Thaana or Script.Nko or Script.HanifiRohingya or Script.Yezidi;
            }

            // Default fallback: singleton set of primary Script property
            return Script == script;
        }

        public static bool IsInRangeInclusive(Codepoint cp, uint lowerBound, uint upperBound)
            => cp._value >= lowerBound && cp._value <= upperBound;

        public static Codepoint ReadAt(ReadOnlySpan<char> text, int index, out int count)
        {
            count = 1;
            if ((uint)index >= (uint)text.Length)
                return ReplacementCodepoint;

            char c = text[index];
            if (char.IsHighSurrogate(c))
            {
                if (index + 1 < text.Length && char.IsLowSurrogate(text[index + 1]))
                {
                    count = 2;
                    return new Codepoint((uint)char.ConvertToUtf32(c, text[index + 1]));
                }
                return ReplacementCodepoint;
            }
            if (char.IsLowSurrogate(c))
            {
                if (index > 0 && char.IsHighSurrogate(text[index - 1]))
                {
                    count = 2;
                    return new Codepoint((uint)char.ConvertToUtf32(text[index - 1], c));
                }
                return ReplacementCodepoint;
            }
            return new Codepoint(c);
        }

        public bool TryGetPairedBracket(out Codepoint codepoint)
        {
            uint pair = _value switch
            {
                '(' => ')', ')' => '(',
                '[' => ']', ']' => '[',
                '{' => '}', '}' => '{',
                0x3008 => 0x3009, 0x3009 => 0x3008,
                0x300A => 0x300B, 0x300B => 0x300A,
                0x300C => 0x300D, 0x300D => 0x300C,
                0x300E => 0x300F, 0x300F => 0x300E,
                0x3010 => 0x3011, 0x3011 => 0x3010,
                _ => 0u,
            };
            codepoint = new Codepoint(pair);
            return pair != 0;
        }

        private static bool IsOpenBracket(uint v) => v is '(' or '[' or '{' or 0x3008 or 0x300A or 0x300C or 0x300E or 0x3010;

        public bool Equals(Codepoint other) => _value == other._value;
        public override bool Equals(object? obj) => obj is Codepoint other && _value == other._value;
        public override int GetHashCode() => _value.GetHashCode();
        public override string ToString() => $"U+{_value:X4}";
        public static bool operator ==(Codepoint left, Codepoint right) => left._value == right._value;
        public static bool operator !=(Codepoint left, Codepoint right) => left._value != right._value;
        public static implicit operator int(Codepoint codepoint) => (int)codepoint._value;
        public static implicit operator uint(Codepoint codepoint) => codepoint._value;

        private static GeneralCategory ClassifyGeneralCategory(uint cp)
        {
            if (cp <= 0x10FFFF && System.Text.Rune.TryCreate(cp, out var rune))
            {
                return System.Text.Rune.GetUnicodeCategory(rune) switch
                {
                    UnicodeCategory.Control => GeneralCategory.Control,
                    UnicodeCategory.Format => GeneralCategory.Format,
                    UnicodeCategory.OtherNotAssigned => GeneralCategory.Unassigned,
                    UnicodeCategory.PrivateUse => GeneralCategory.PrivateUse,
                    UnicodeCategory.Surrogate => GeneralCategory.Surrogate,
                    UnicodeCategory.LowercaseLetter => GeneralCategory.LowercaseLetter,
                    UnicodeCategory.ModifierLetter => GeneralCategory.ModifierLetter,
                    UnicodeCategory.OtherLetter => GeneralCategory.OtherLetter,
                    UnicodeCategory.TitlecaseLetter => GeneralCategory.TitlecaseLetter,
                    UnicodeCategory.UppercaseLetter => GeneralCategory.UppercaseLetter,
                    UnicodeCategory.SpacingCombiningMark => GeneralCategory.SpacingMark,
                    UnicodeCategory.EnclosingMark => GeneralCategory.EnclosingMark,
                    UnicodeCategory.NonSpacingMark => GeneralCategory.NonspacingMark,
                    UnicodeCategory.DecimalDigitNumber => GeneralCategory.DecimalNumber,
                    UnicodeCategory.LetterNumber => GeneralCategory.LetterNumber,
                    UnicodeCategory.OtherNumber => GeneralCategory.OtherNumber,
                    UnicodeCategory.ConnectorPunctuation => GeneralCategory.ConnectorPunctuation,
                    UnicodeCategory.DashPunctuation => GeneralCategory.DashPunctuation,
                    UnicodeCategory.ClosePunctuation => GeneralCategory.ClosePunctuation,
                    UnicodeCategory.FinalQuotePunctuation => GeneralCategory.FinalPunctuation,
                    UnicodeCategory.InitialQuotePunctuation => GeneralCategory.InitialPunctuation,
                    UnicodeCategory.OtherPunctuation => GeneralCategory.OtherPunctuation,
                    UnicodeCategory.OpenPunctuation => GeneralCategory.OpenPunctuation,
                    UnicodeCategory.CurrencySymbol => GeneralCategory.CurrencySymbol,
                    UnicodeCategory.ModifierSymbol => GeneralCategory.ModifierSymbol,
                    UnicodeCategory.MathSymbol => GeneralCategory.MathSymbol,
                    UnicodeCategory.OtherSymbol => GeneralCategory.OtherSymbol,
                    UnicodeCategory.LineSeparator => GeneralCategory.LineSeparator,
                    UnicodeCategory.ParagraphSeparator => GeneralCategory.ParagraphSeparator,
                    UnicodeCategory.SpaceSeparator => GeneralCategory.SpaceSeparator,
                    _ => GeneralCategory.Unassigned,
                };
            }
            return GeneralCategory.Unassigned;
        }

        private static Script ClassifyScript(uint cp)
        {
            if ((cp >= 'A' && cp <= 'Z') || (cp >= 'a' && cp <= 'z') || (cp >= 0x00C0 && cp <= 0x024F && cp != 0x00D7 && cp != 0x00F7)
                || (cp >= 0x1E00 && cp <= 0x1EFF))
                return Script.Latin;
            if (cp >= 0x0370 && cp <= 0x03FF) return Script.Greek;
            if (cp >= 0x0400 && cp <= 0x052F) return Script.Cyrillic;
            if (cp >= 0x0530 && cp <= 0x058F) return Script.Armenian;
            if (cp >= 0x0590 && cp <= 0x05FF) return Script.Hebrew;
            if (cp == 0x0640) return Script.Common;
            if (cp >= 0x0600 && cp <= 0x06FF) return Script.Arabic;
            if (cp >= 0x0700 && cp <= 0x074F) return Script.Syriac;
            if (cp >= 0x0780 && cp <= 0x07BF) return Script.Thaana;
            if (cp >= 0x0900 && cp <= 0x097F) return Script.Devanagari;
            if (cp >= 0x0E00 && cp <= 0x0E7F) return Script.Thai;
            if (cp >= 0x1100 && cp <= 0x11FF) return Script.Hangul;
            if (cp is 0x3031 or 0x3032 or 0x3033 or 0x3034 or 0x3035 or 0x30A0 or 0x30FC) return Script.Common;
            if (cp >= 0x3040 && cp <= 0x309F) return Script.Hiragana;
            if (cp >= 0x30A0 && cp <= 0x30FF) return Script.Katakana;
            if (cp >= 0x4E00 && cp <= 0x9FFF) return Script.Han;
            if (cp >= 0xAC00 && cp <= 0xD7AF) return Script.Hangul;
            if (cp <= 0x007F) return Script.Common;
            return Script.Unknown;
        }

        private static BidiClass ClassifyBiDiClass(uint cp)
        {
            if (cp >= 0x0590 && cp <= 0x05FF) return BidiClass.RightToLeft;
            if (cp >= 0x0600 && cp <= 0x06FF) return BidiClass.ArabicLetter;
            if (cp >= '0' && cp <= '9') return BidiClass.EuropeanNumber;
            if (cp == ' ') return BidiClass.WhiteSpace;
            return BidiClass.LeftToRight;
        }

        private static EastAsianWidthClass ClassifyEastAsianWidth(uint cp)
        {
            if ((cp >= 0x3000 && cp <= 0x30FF) || (cp >= 0x4E00 && cp <= 0x9FFF) || (cp >= 0xAC00 && cp <= 0xD7AF))
                return EastAsianWidthClass.Wide;
            if (cp >= 0xFF01 && cp <= 0xFF60)
                return EastAsianWidthClass.Fullwidth;
            if (cp >= 0xFF61 && cp <= 0xFFDC)
                return EastAsianWidthClass.Halfwidth;
            return EastAsianWidthClass.Narrow;
        }
    }

    public ref partial struct CodepointEnumerator
    {
        private ReadOnlySpan<char> _text;
        private int _index;

        public CodepointEnumerator(ReadOnlySpan<char> text)
        {
            _text = text;
            _index = 0;
        }

        public bool MoveNext(out Codepoint codepoint)
        {
            if (_index >= _text.Length)
            {
                codepoint = default;
                return false;
            }
            codepoint = Codepoint.ReadAt(_text, _index, out int count);
            _index += count;
            return true;
        }
    }
}
