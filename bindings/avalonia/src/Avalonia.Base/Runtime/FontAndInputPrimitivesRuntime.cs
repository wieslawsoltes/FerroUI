#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Avalonia.Input.Platform;
using Avalonia.Media;
using Avalonia.Media.Fonts;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Utilities;

namespace Avalonia.Utilities
{
    public partial struct ImmutableReadOnlyListStructEnumerator<T>
    {
        private readonly IReadOnlyList<T>? _list;
        private int _index;

        public ImmutableReadOnlyListStructEnumerator(IReadOnlyList<T> readOnlyList)
        {
            _list = readOnlyList;
            _index = -1;
        }

        public T Current => _list != null && _index >= 0 && _index < _list.Count ? _list[_index] : default!;
        object? IEnumerator.Current => Current;

        public bool MoveNext()
        {
            if (_list == null) return false;
            return ++_index < _list.Count;
        }

        public void Reset() => _index = -1;
        public void Dispose() { }
    }
}

namespace Avalonia.Media.Fonts
{

    public readonly partial struct FontCollectionKey
    {
        public FontCollectionKey(FontStyle Style, FontWeight Weight, FontStretch Stretch)
        {
            this.Style = Style;
            this.Weight = Weight;
            this.Stretch = Stretch;
        }

        public FontStyle Style { get; init; }
        public FontWeight Weight { get; init; }
        public FontStretch Stretch { get; init; }

        public void Deconstruct(out FontStyle Style, out FontWeight Weight, out FontStretch Stretch)
        {
            Style = this.Style;
            Weight = this.Weight;
            Stretch = this.Stretch;
        }

        public int CompareTo(FontCollectionKey other)
        {
            int c = Weight.CompareTo(other.Weight);
            if (c != 0) return c;
            c = Style.CompareTo(other.Style);
            if (c != 0) return c;
            return Stretch.CompareTo(other.Stretch);
        }

        public int CompareTo(object? obj) => obj is FontCollectionKey other ? CompareTo(other) : 1;
        public bool Equals(FontCollectionKey other) => Style == other.Style && Weight == other.Weight && Stretch == other.Stretch;
        public override bool Equals(object? obj) => obj is FontCollectionKey other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Style, Weight, Stretch);
        public override string ToString() => $"FontCollectionKey {{ Style = {Style}, Weight = {Weight}, Stretch = {Stretch} }}";
        public static bool operator ==(FontCollectionKey left, FontCollectionKey right) => left.Equals(right);
        public static bool operator !=(FontCollectionKey left, FontCollectionKey right) => !left.Equals(right);
        public static bool operator <(FontCollectionKey left, FontCollectionKey right) => left.CompareTo(right) < 0;
        public static bool operator <=(FontCollectionKey left, FontCollectionKey right) => left.CompareTo(right) <= 0;
        public static bool operator >(FontCollectionKey left, FontCollectionKey right) => left.CompareTo(right) > 0;
        public static bool operator >=(FontCollectionKey left, FontCollectionKey right) => left.CompareTo(right) >= 0;
    }
}

namespace Avalonia.Media
{

    public readonly partial struct FontVariationInstance
    {
        public IReadOnlyDictionary<OpenTypeTag, float> Coordinates { get; }
        public int Index { get; }
        public string Name { get; }
        public int? PostScriptNameId { get; }

        internal FontVariationInstance(int index, string name, IReadOnlyDictionary<OpenTypeTag, float> coordinates, int? postScriptNameId)
        {
            Index = index;
            Name = name;
            Coordinates = coordinates;
            PostScriptNameId = postScriptNameId;
        }

        public bool Equals(FontVariationInstance other) => Index == other.Index && Name == other.Name && PostScriptNameId == other.PostScriptNameId;
        public override bool Equals(object? obj) => obj is FontVariationInstance other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Index, Name, PostScriptNameId);
        public static bool operator ==(FontVariationInstance left, FontVariationInstance right) => left.Equals(right);
        public static bool operator !=(FontVariationInstance left, FontVariationInstance right) => !left.Equals(right);
    }

    public readonly partial struct Typeface
    {
        public Typeface(FontFamily fontFamily, FontStyle style = FontStyle.Normal, FontWeight weight = FontWeight.Normal, FontStretch stretch = FontStretch.Normal)
            : this(fontFamily, style, weight, stretch, null) { }

        public Typeface(FontFamily fontFamily, FontStyle style, FontWeight weight, FontStretch stretch, FontVariationSettings? fontVariations)
        {
            if (weight <= 0) throw new ArgumentException("Font weight must be > 0.");
            if ((int)stretch < 1) throw new ArgumentException("Font stretch must be > 1.");
            FontFamily = fontFamily ?? FontFamily.Default;
            Style = style;
            Weight = weight;
            Stretch = stretch;
            FontVariations = fontVariations is { IsEmpty: true } ? null : fontVariations;
        }

        public Typeface(string fontFamilyName, FontStyle style = FontStyle.Normal, FontWeight weight = FontWeight.Normal, FontStretch stretch = FontStretch.Normal)
            : this(fontFamilyName, style, weight, stretch, null) { }

        public Typeface(string fontFamilyName, FontStyle style, FontWeight weight, FontStretch stretch, FontVariationSettings? fontVariations)
            : this(string.IsNullOrEmpty(fontFamilyName) ? FontFamily.Default : new FontFamily(fontFamilyName), style, weight, stretch, fontVariations) { }

        public static Typeface Default { get; } = new(FontFamily.Default);
        public FontFamily FontFamily { get; }
        public FontStyle Style { get; }
        public FontWeight Weight { get; }
        public FontStretch Stretch { get; }
        public FontVariationSettings? FontVariations { get; }
        public GlyphTypeface GlyphTypeface
        {
            get
            {
                if (FontManager.Current.TryGetGlyphTypeface(this, out var gt))
                    return gt;
                throw new InvalidOperationException($"Could not create glyphTypeface for {FontFamily?.Name}");
            }
        }

        public bool Equals(Typeface other)
            => FontFamily == other.FontFamily && Style == other.Style && Weight == other.Weight &&
               Stretch == other.Stretch && Equals(FontVariations, other.FontVariations);

        public override bool Equals(object? obj) => obj is Typeface tf && Equals(tf);

        public override int GetHashCode()
        {
            unchecked
            {
                var hashCode = FontFamily != null ? FontFamily.GetHashCode() : 0;
                hashCode = (hashCode * 397) ^ (int)Style;
                hashCode = (hashCode * 397) ^ (int)Weight;
                hashCode = (hashCode * 397) ^ (int)Stretch;
                hashCode = (hashCode * 397) ^ (FontVariations?.GetHashCode() ?? 0);
                return hashCode;
            }
        }

        public static bool operator ==(Typeface a, Typeface b) => a.Equals(b);
        public static bool operator !=(Typeface a, Typeface b) => !(a == b);

        public Typeface Normalize(out string normalizedFamilyName)
        {
            normalizedFamilyName = FontFamily.FamilyNames.PrimaryFamilyName;
            if (!normalizedFamilyName.Contains(' '))
                return this;

            var style = Style;
            var weight = Weight;
            var stretch = Stretch;
            StringBuilder? builder = null;
            int totalCharsRemoved = 0;
            int index = 0;
            bool isFirstToken = true;

            while (TryReadWord(normalizedFamilyName, ref index, out int tokenIndex, out var token))
            {
                if (isFirstToken)
                {
                    isFirstToken = false;
                    continue;
                }
                if (int.TryParse(token, NumberStyles.Integer, CultureInfo.InvariantCulture, out _))
                    continue;

                bool match = false;
                if (Enum.TryParse<FontStyle>(token, true, out var newStyle))
                {
                    style = newStyle;
                    match = true;
                }
                else if (Enum.TryParse<FontWeight>(token, true, out var newWeight))
                {
                    weight = newWeight;
                    match = true;
                }
                else if (Enum.TryParse<FontStretch>(token, true, out var newStretch))
                {
                    stretch = newStretch;
                    match = true;
                }

                if (match)
                {
                    builder ??= new StringBuilder(normalizedFamilyName);
                    builder.Remove(tokenIndex - totalCharsRemoved, token.Length);
                    totalCharsRemoved += token.Length;
                }
            }

            normalizedFamilyName = (builder?.ToString() ?? normalizedFamilyName).TrimEnd();
            return new Typeface(FontFamily, style, weight, stretch, FontVariations);
        }

        private static bool TryReadWord(string text, ref int index, out int wordIndex, out ReadOnlySpan<char> word)
        {
            while (index < text.Length && char.IsWhiteSpace(text[index])) index++;
            wordIndex = index;
            while (index < text.Length && !char.IsWhiteSpace(text[index])) index++;
            word = text.AsSpan(wordIndex, index - wordIndex);
            return word.Length > 0;
        }
    }

}

namespace Avalonia.Input.Platform
{
    public sealed partial class KeyGestureFormatInfo
    {
        private readonly IReadOnlyDictionary<Key, string>? _platformKeyOverrides;

        private static readonly Dictionary<Key, string> s_commonKeyOverrides = new()
        {
            { Key.Add, "+" }, { Key.D0, "0" }, { Key.D1, "1" }, { Key.D2, "2" }, { Key.D3, "3" },
            { Key.D4, "4" }, { Key.D5, "5" }, { Key.D6, "6" }, { Key.D7, "7" }, { Key.D8, "8" },
            { Key.D9, "9" }, { Key.Decimal, "." }, { Key.Divide, "/" }, { Key.Multiply, "*" },
            { Key.OemBackslash, "\\" }, { Key.OemCloseBrackets, "]" }, { Key.OemComma, "," },
            { Key.OemMinus, "-" }, { Key.OemOpenBrackets, "[" }, { Key.OemPeriod, "." },
            { Key.OemPipe, "|" }, { Key.OemPlus, "+" }, { Key.OemQuestion, "/" },
            { Key.OemQuotes, "\"" }, { Key.OemSemicolon, ";" }, { Key.OemTilde, "`" },
            { Key.Separator, "/" }, { Key.Subtract, "-" }, { Key.Back, "Backspace" },
            { Key.Down, "Down Arrow" }, { Key.Left, "Left Arrow" }, { Key.Right, "Right Arrow" }, { Key.Up, "Up Arrow" }
        };

        public KeyGestureFormatInfo(IReadOnlyDictionary<Key, string>? platformKeyOverrides = null, string meta = "Cmd", string ctrl = "Ctrl", string alt = "Alt", string shift = "Shift")
        {
            _platformKeyOverrides = platformKeyOverrides;
            Meta = meta;
            Ctrl = ctrl;
            Alt = alt;
            Shift = shift;
        }

        internal KeyGestureFormatInfo() : this(null, "Cmd", "Ctrl", "Alt", "Shift") { }

        public static KeyGestureFormatInfo Apple => new(
            new Dictionary<Key, string>
            {
                { Key.Back, "⌫" }, { Key.Down, "↓" }, { Key.End, "↘" }, { Key.Escape, "⎋" },
                { Key.Home, "↖" }, { Key.Left, "←" }, { Key.Return, "↩" }, { Key.PageDown, "⇟" },
                { Key.PageUp, "⇞" }, { Key.Right, "→" }, { Key.Space, "␣" }, { Key.Tab, "⇥" }, { Key.Up, "↑" }
            }, ctrl: "⌃", meta: "⌘", shift: "⇧", alt: "⌥");

        public static KeyGestureFormatInfo Invariant { get; } = new();

        public string Meta { get; }
        public string Ctrl { get; }
        public string Alt { get; }
        public string Shift { get; }

        public object? GetFormat(Type? formatType) => formatType == typeof(KeyGestureFormatInfo) ? this : null;

        public static KeyGestureFormatInfo GetInstance(IFormatProvider? formatProvider)
            => formatProvider?.GetFormat(typeof(KeyGestureFormatInfo)) as KeyGestureFormatInfo
               ?? AvaloniaLocator.Current.GetService<KeyGestureFormatInfo>()
               ?? Invariant;

        /// <summary>A gesture with the names the platform has for its keys.</summary>
        internal string Format(KeyGesture gesture)
        {
            (KeyModifiers, string)[] names = [(KeyModifiers.Control, Ctrl), (KeyModifiers.Shift, Shift), (KeyModifiers.Alt, Alt), (KeyModifiers.Meta, Meta)];
            var parts = new List<string>();
            foreach (var (modifier, name) in names) if ((gesture.KeyModifiers & modifier) != 0) parts.Add(name);
            if (gesture.Key != Key.None || parts.Count == 0) parts.Add(FormatKey(gesture.Key));
            return string.Join('+', parts);
        }

        public string FormatKey(Key key)
        {
            if (_platformKeyOverrides == null) return key.ToString();
            return _platformKeyOverrides.TryGetValue(key, out var result) ? result
                : s_commonKeyOverrides.TryGetValue(key, out var common) ? common
                : key.ToString();
        }
    }
}

namespace Avalonia.Input
{

    public abstract partial class DataFormat
    {
        protected internal DataFormat()
        {
            Identifier = string.Empty;
        }

        private protected DataFormat(DataFormatKind kind, string identifier)
        {
            Kind = kind;
            Identifier = identifier;
        }

        public DataFormatKind Kind { get; }
        public string Identifier { get; }

        public static DataFormat<string> Text { get; } = CreateUniversalFormat<string>("Text");
        public static DataFormat<Bitmap> Bitmap { get; } = CreateUniversalFormat<Bitmap>("Bitmap");
        public static DataFormat<IStorageItem> File { get; } = CreateUniversalFormat<IStorageItem>("File");

        public string ToSystemName(string applicationPrefix)
        {
            if (applicationPrefix is null) throw new ArgumentNullException(nameof(applicationPrefix));
            return Kind switch
            {
                DataFormatKind.Application => applicationPrefix + Identifier,
                DataFormatKind.Platform => Identifier,
                _ => throw new InvalidOperationException($"Cannot get system name for {Kind} format {Identifier}")
            };
        }

        public bool Equals(DataFormat? other)
        {
            if (other is null) return false;
            if (ReferenceEquals(this, other)) return true;
            return Kind == other.Kind && Identifier == other.Identifier;
        }

        public override bool Equals(object? obj) => Equals(obj as DataFormat);
        public override int GetHashCode() => unchecked(((int)Kind * 397) ^ Identifier.GetHashCode());
        public static bool operator ==(DataFormat? left, DataFormat? right) => Equals(left, right);
        public static bool operator !=(DataFormat? left, DataFormat? right) => !Equals(left, right);

        private static DataFormat<T> CreateUniversalFormat<T>(string identifier) where T : class
            => new(DataFormatKind.Universal, identifier);

        public static DataFormat<byte[]> CreateBytesApplicationFormat(string identifier) => CreateApplicationFormat<byte[]>(identifier);
        public static DataFormat<string> CreateStringApplicationFormat(string identifier) => CreateApplicationFormat<string>(identifier);

        public static DataFormat<T> CreateInProcessFormat<T>(string identifier) where T : class
        {
            if (identifier is null) throw new ArgumentNullException(nameof(identifier));
            if (identifier.Length == 0) throw new ArgumentException("Identifier cannot be empty.", nameof(identifier));
            return new(DataFormatKind.InProcess, identifier);
        }

        private static readonly HashSet<string> s_applicationFormats = new(StringComparer.Ordinal);

        /// <summary>Whether a format of an application with this name was made here.</summary>
        internal static bool IsKnownApplicationFormat(string identifier)
        {
            lock (s_applicationFormats) return s_applicationFormats.Contains(identifier);
        }

        private static DataFormat<T> CreateApplicationFormat<T>(string identifier) where T : class
        {
            if (!IsValidApplicationFormatIdentifier(identifier))
                throw new ArgumentException("Invalid application identifier", nameof(identifier));
            lock (s_applicationFormats) s_applicationFormats.Add(identifier);
            return new(DataFormatKind.Application, identifier);
        }

        public static DataFormat<byte[]> CreateBytesPlatformFormat(string identifier) => CreatePlatformFormat<byte[]>(identifier);
        public static DataFormat<string> CreateStringPlatformFormat(string identifier) => CreatePlatformFormat<string>(identifier);

        private static DataFormat<T> CreatePlatformFormat<T>(string identifier) where T : class
        {
            if (identifier is null) throw new ArgumentNullException(nameof(identifier));
            if (identifier.Length == 0) throw new ArgumentException("Identifier cannot be empty.", nameof(identifier));
            return new(DataFormatKind.Platform, identifier);
        }

        public static DataFormat<T> FromSystemName<T>(string systemName, string applicationPrefix) where T : class
        {
            if (systemName is null) throw new ArgumentNullException(nameof(systemName));
            if (applicationPrefix is null) throw new ArgumentNullException(nameof(applicationPrefix));
            if (systemName.StartsWith(applicationPrefix, StringComparison.OrdinalIgnoreCase))
            {
                var identifier = systemName.Substring(applicationPrefix.Length);
                if (IsValidApplicationFormatIdentifier(identifier))
                    return new(DataFormatKind.Application, identifier);
            }
            return new(DataFormatKind.Platform, systemName);
        }

        private static bool IsValidApplicationFormatIdentifier(string identifier)
        {
            if (string.IsNullOrEmpty(identifier)) return false;
            foreach (var c in identifier)
            {
                if (!(char.IsAsciiLetterOrDigit(c) || c == '.' || c == '-')) return false;
            }
            return true;
        }

        public override string ToString() => $"{Kind}: {Identifier}";
    }

    public sealed partial class DataFormat<T> where T : class
    {
        internal DataFormat(DataFormatKind kind, string identifier) : base(kind, identifier) { }
        internal DataFormat() : base() { }
    }
}

namespace Avalonia.Media.Transformation
{
    internal static class InterpolationUtilities
    {
        public static double InterpolateScalars(double from, double to, double progress)
            => from * (1d - progress) + to * progress;

        public static Vector InterpolateVectors(Vector from, Vector to, double progress)
            => new(InterpolateScalars(from.X, to.X, progress), InterpolateScalars(from.Y, to.Y, progress));

        public static Matrix ComposeTransform(Matrix.Decomposed decomposed)
            => Matrix.Identity
                .Prepend(Matrix.CreateTranslation(decomposed.Translate))
                .Prepend(Matrix.CreateRotation(decomposed.Angle))
                .Prepend(Matrix.CreateSkew(decomposed.Skew.X, decomposed.Skew.Y))
                .Prepend(Matrix.CreateScale(decomposed.Scale));

        public static Matrix.Decomposed InterpolateDecomposedTransforms(ref Matrix.Decomposed from, ref Matrix.Decomposed to, double progress)
            => new()
            {
                Translate = InterpolateVectors(from.Translate, to.Translate, progress),
                Scale = InterpolateVectors(from.Scale, to.Scale, progress),
                Skew = InterpolateVectors(from.Skew, to.Skew, progress),
                Angle = InterpolateScalars(from.Angle, to.Angle, progress),
            };
    }

}
