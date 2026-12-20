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
    public readonly partial struct OpenTypeTag
    {
        internal static readonly OpenTypeTag None = new(0, 0, 0, 0);
        internal static readonly OpenTypeTag Max = new(byte.MaxValue, byte.MaxValue, byte.MaxValue, byte.MaxValue);
        internal static readonly OpenTypeTag MaxSigned = new((byte)sbyte.MaxValue, byte.MaxValue, byte.MaxValue, byte.MaxValue);

        private readonly uint _value;

        public OpenTypeTag(uint value) => _value = value;
        public OpenTypeTag(char c1, char c2, char c3, char c4)
            => _value = (uint)(((byte)c1 << 24) | ((byte)c2 << 16) | ((byte)c3 << 8) | (byte)c4);
        private OpenTypeTag(byte c1, byte c2, byte c3, byte c4)
            => _value = (uint)((c1 << 24) | (c2 << 16) | (c3 << 8) | c4);

        public static OpenTypeTag Parse(string tag)
        {
            if (string.IsNullOrEmpty(tag)) return None;
            Span<char> realTag = stackalloc char[4];
            int len = Math.Min(4, tag.Length);
            int i = 0;
            for (; i < len; i++) realTag[i] = tag[i];
            for (; i < 4; i++) realTag[i] = ' ';
            return new OpenTypeTag(realTag[0], realTag[1], realTag[2], realTag[3]);
        }

        public override string ToString()
        {
            if (_value == None) return nameof(None);
            if (_value == Max) return nameof(Max);
            if (_value == MaxSigned) return nameof(MaxSigned);
            return string.Concat(
                (char)(byte)(_value >> 24),
                (char)(byte)(_value >> 16),
                (char)(byte)(_value >> 8),
                (char)(byte)_value);
        }

        public bool Equals(OpenTypeTag other) => _value == other._value;
        public override bool Equals(object? obj) => obj is OpenTypeTag other && Equals(other);
        public override int GetHashCode() => _value.GetHashCode();
        public static bool operator ==(OpenTypeTag left, OpenTypeTag right) => left._value == right._value;
        public static bool operator !=(OpenTypeTag left, OpenTypeTag right) => left._value != right._value;
        public static implicit operator uint(OpenTypeTag tag) => tag._value;
        public static implicit operator OpenTypeTag(uint tag) => new(tag);
    }

    public partial class FontFamilyKey
    {
        public FontFamilyKey(Uri source, Uri? baseUri = null)
        {
            Source = source ?? throw new ArgumentNullException(nameof(source));
            BaseUri = baseUri;
        }

        protected internal FontFamilyKey()
        {
            Source = new Uri("about:blank");
        }

        public Uri Source { get; }
        public Uri? BaseUri { get; }

        public override int GetHashCode()
        {
            unchecked
            {
                var hash = (int)2166136261;
                hash = (hash * 16777619) ^ Source.GetHashCode();
                if (BaseUri != null) hash = (hash * 16777619) ^ BaseUri.GetHashCode();
                return hash;
            }
        }

        public override bool Equals(object? obj)
            => obj is FontFamilyKey other && Source == other.Source && BaseUri == other.BaseUri;

        public override string ToString()
            => !Source.IsAbsoluteUri && BaseUri != null
                ? BaseUri.AbsoluteUri + Source.OriginalString
                : Source.ToString();

        public static bool operator ==(FontFamilyKey? a, FontFamilyKey? b)
            => ReferenceEquals(a, b) || (a is not null && a.Equals(b));
        public static bool operator !=(FontFamilyKey? a, FontFamilyKey? b) => !(a == b);
    }

    public sealed partial class FamilyNameCollection
    {
        private readonly string[] _names;

        public FamilyNameCollection(string familyNames)
        {
            if (familyNames is null) throw new ArgumentNullException(nameof(familyNames));
            _names = familyNames.Split(',', StringSplitOptions.TrimEntries);
            PrimaryFamilyName = _names[0];
            HasFallbacks = _names.Length > 1;
        }

        private FamilyNameCollection(string[] names, bool _)
        {
            _names = names;
            PrimaryFamilyName = names.Length > 0 ? names[0] : string.Empty;
            HasFallbacks = names.Length > 1;
        }

        internal static FamilyNameCollection FromNames(string[] names) => new(names, true);

        internal FamilyNameCollection()
        {
            _names = Array.Empty<string>();
            PrimaryFamilyName = string.Empty;
        }

        public string PrimaryFamilyName { get; }
        public bool HasFallbacks { get; }
        public int Count => _names.Length;
        public string this[int index] => _names[index];

        public ImmutableReadOnlyListStructEnumerator<string> GetEnumerator() => new(this);
        IEnumerator<string> IEnumerable<string>.GetEnumerator() => GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

        public override string ToString() => string.Join(", ", _names);

        public override int GetHashCode()
        {
            if (_names.Length == 0) return 0;
            unchecked
            {
                int hash = 17;
                for (int i = 0; i < _names.Length; i++)
                    hash = hash * 23 + _names[i].GetHashCode();
                return hash;
            }
        }

        public override bool Equals(object? obj)
            => obj is FamilyNameCollection other && _names.AsSpan().SequenceEqual(other._names);

        public static bool operator ==(FamilyNameCollection? a, FamilyNameCollection? b)
            => ReferenceEquals(a, b) || (a is not null && a.Equals(b));
        public static bool operator !=(FamilyNameCollection? a, FamilyNameCollection? b) => !(a == b);
    }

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
    public readonly partial struct FontVariation
    {
        public FontVariation(OpenTypeTag Tag, double Value)
        {
            this.Tag = Tag;
            this.Value = Value;
        }

        public OpenTypeTag Tag { get; init; }
        public double Value { get; init; }

        public void Deconstruct(out OpenTypeTag Tag, out double Value)
        {
            Tag = this.Tag;
            Value = this.Value;
        }

        public bool Equals(FontVariation other) => Tag.Equals(other.Tag) && Value.Equals(other.Value);
        public override bool Equals(object? obj) => obj is FontVariation other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Tag, Value);
        public override string ToString() => string.Create(CultureInfo.InvariantCulture, $"{Tag}={Value}");
        public static bool operator ==(FontVariation left, FontVariation right) => left.Equals(right);
        public static bool operator !=(FontVariation left, FontVariation right) => !left.Equals(right);
    }

    public readonly partial struct FontVariationAxis
    {
        public FontVariationAxis(OpenTypeTag Tag, string Name, float MinimumValue, float DefaultValue, float MaximumValue, bool IsHidden)
        {
            this.Tag = Tag;
            this.Name = Name;
            this.MinimumValue = MinimumValue;
            this.DefaultValue = DefaultValue;
            this.MaximumValue = MaximumValue;
            this.IsHidden = IsHidden;
        }

        public OpenTypeTag Tag { get; init; }
        public string Name { get; init; }
        public float MinimumValue { get; init; }
        public float DefaultValue { get; init; }
        public float MaximumValue { get; init; }
        public bool IsHidden { get; init; }

        public void Deconstruct(out OpenTypeTag Tag, out string Name, out float MinimumValue, out float DefaultValue, out float MaximumValue, out bool IsHidden)
        {
            Tag = this.Tag;
            Name = this.Name;
            MinimumValue = this.MinimumValue;
            DefaultValue = this.DefaultValue;
            MaximumValue = this.MaximumValue;
            IsHidden = this.IsHidden;
        }

        public bool Equals(FontVariationAxis other) =>
            Tag.Equals(other.Tag) && Name == other.Name && MinimumValue.Equals(other.MinimumValue) &&
            DefaultValue.Equals(other.DefaultValue) && MaximumValue.Equals(other.MaximumValue) && IsHidden == other.IsHidden;
        public override bool Equals(object? obj) => obj is FontVariationAxis other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Tag, Name, MinimumValue, DefaultValue, MaximumValue, IsHidden);
        public override string ToString() => $"{Tag} ({Name}): [{MinimumValue}, {DefaultValue}, {MaximumValue}]";
        public static bool operator ==(FontVariationAxis left, FontVariationAxis right) => left.Equals(right);
        public static bool operator !=(FontVariationAxis left, FontVariationAxis right) => !left.Equals(right);
    }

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

    public sealed partial class FontVariationSettings
    {
        private readonly ImmutableArray<FontVariation> _variations;
        private readonly int _hashCode;

        private FontVariationSettings(ImmutableArray<FontVariation> sortedVariations)
        {
            _variations = sortedVariations;
            _hashCode = ComputeHashCode(sortedVariations);
        }

        internal FontVariationSettings()
        {
            _variations = ImmutableArray<FontVariation>.Empty;
            _hashCode = ComputeHashCode(_variations);
        }

        public static FontVariationSettings Empty { get; } = new(ImmutableArray<FontVariation>.Empty);
        public ImmutableArray<FontVariation> Variations => _variations;
        public bool IsEmpty => _variations.IsEmpty;

        public FontVariationSettings(IEnumerable<FontVariation> variations)
        {
            if (variations is null) throw new ArgumentNullException(nameof(variations));
            var builder = ImmutableArray.CreateBuilder<FontVariation>();
            foreach (var variation in variations)
            {
                if (double.IsNaN(variation.Value))
                    throw new ArgumentException($"Value for axis '{variation.Tag}' must not be NaN.", nameof(variations));
                bool replaced = false;
                for (int i = 0; i < builder.Count; i++)
                {
                    if (builder[i].Tag == variation.Tag)
                    {
                        builder[i] = variation;
                        replaced = true;
                        break;
                    }
                }
                if (!replaced) builder.Add(variation);
            }
            builder.Sort(static (a, b) => ((uint)a.Tag).CompareTo((uint)b.Tag));
            _variations = builder.ToImmutable();
            _hashCode = ComputeHashCode(_variations);
        }

        public bool TryGetValue(OpenTypeTag tag, out double value)
        {
            foreach (var v in _variations)
            {
                if (v.Tag == tag)
                {
                    value = v.Value;
                    return true;
                }
            }
            value = 0;
            return false;
        }

        public static FontVariationSettings Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            if (string.IsNullOrWhiteSpace(s)) return Empty;

            var variations = new List<FontVariation>();
            foreach (var part in s.Split(','))
            {
                var pair = part.AsSpan().Trim();
                if (pair.IsEmpty) continue;
                int separator = pair.IndexOf('=');
                if (separator <= 0 || separator == pair.Length - 1)
                    throw new FormatException($"Invalid font variation '{pair.ToString()}': expected tag=value.");
                var tagText = pair.Slice(0, separator).Trim();
                var valueText = pair.Slice(separator + 1).Trim();
                if (tagText.IsEmpty || tagText.Length > 4)
                    throw new FormatException($"Invalid font variation axis tag '{tagText.ToString()}'.");
                const NumberStyles valueStyles = NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint | NumberStyles.AllowExponent;
                if (!double.TryParse(valueText, valueStyles, CultureInfo.InvariantCulture, out var value) || double.IsNaN(value))
                    throw new FormatException($"Invalid font variation value '{valueText.ToString()}' for axis '{tagText.ToString()}'.");
                variations.Add(new FontVariation(OpenTypeTag.Parse(tagText.ToString()), value));
            }
            return variations.Count == 0 ? Empty : new FontVariationSettings(variations);
        }

        public static FontVariationSettings? Interpolate(FontVariationSettings? from, FontVariationSettings? to, double progress)
        {
            var fromVariations = from?._variations ?? ImmutableArray<FontVariation>.Empty;
            var toVariations = to?._variations ?? ImmutableArray<FontVariation>.Empty;

            if (fromVariations.Length != toVariations.Length || fromVariations.IsEmpty)
                return progress < 0.5 ? from : to;

            for (int i = 0; i < fromVariations.Length; i++)
            {
                if (fromVariations[i].Tag != toVariations[i].Tag)
                    return progress < 0.5 ? from : to;
            }

            var builder = ImmutableArray.CreateBuilder<FontVariation>(fromVariations.Length);
            for (int i = 0; i < fromVariations.Length; i++)
            {
                double a = fromVariations[i].Value;
                double b = toVariations[i].Value;
                double lerped = a + (b - a) * progress;
                if (double.IsNaN(lerped))
                    lerped = progress < 0.5 ? a : b;
                builder.Add(new FontVariation(fromVariations[i].Tag, lerped));
            }
            return new FontVariationSettings(builder.MoveToImmutable());
        }

        public override string ToString()
        {
            if (_variations.IsEmpty) return string.Empty;
            var sb = new StringBuilder();
            foreach (var v in _variations)
            {
                if (sb.Length > 0) sb.Append(',');
                sb.Append(v.ToString());
            }
            return sb.ToString();
        }

        public bool Equals(FontVariationSettings? other)
        {
            if (other is null) return false;
            if (ReferenceEquals(this, other)) return true;
            if (_hashCode != other._hashCode || _variations.Length != other._variations.Length) return false;
            for (int i = 0; i < _variations.Length; i++)
            {
                if (!_variations[i].Equals(other._variations[i])) return false;
            }
            return true;
        }

        public override bool Equals(object? obj) => Equals(obj as FontVariationSettings);
        public override int GetHashCode() => _hashCode;

        private static int ComputeHashCode(ImmutableArray<FontVariation> variations)
        {
            var hc = new HashCode();
            foreach (var v in variations) hc.Add(v);
            return hc.ToHashCode();
        }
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

    public readonly partial struct UnicodeRange
    {
        public static readonly UnicodeRange Default = Parse("0-10FFFD");
        private readonly UnicodeRangeSegment _single;
        private readonly IReadOnlyList<UnicodeRangeSegment>? _segments;

        public UnicodeRange(int start, int end)
        {
            _single = new UnicodeRangeSegment(start, end);
            _segments = null;
        }

        public UnicodeRange(UnicodeRangeSegment single)
        {
            _single = single;
            _segments = null;
        }

        public UnicodeRange(IReadOnlyList<UnicodeRangeSegment> segments)
        {
            if (segments is null || segments.Count == 0)
                throw new ArgumentException(nameof(segments));
            _single = segments[0];
            _segments = segments;
        }

        internal UnicodeRangeSegment Single => _single;
        internal IReadOnlyList<UnicodeRangeSegment>? Segments => _segments;

        public bool IsInRange(int value)
        {
            if (_segments is null) return _single.IsInRange(value);
            foreach (var seg in _segments)
                if (seg.IsInRange(value)) return true;
            return false;
        }

        public static UnicodeRange Parse(string s)
        {
            if (string.IsNullOrEmpty(s))
                throw new FormatException("Could not parse specified Unicode range.");
            var parts = s.Split(',');
            if (parts.Length == 0)
                throw new FormatException("Could not parse specified Unicode range.");
            if (parts.Length == 1)
                return new UnicodeRange(UnicodeRangeSegment.Parse(parts[0]));
            var segments = new UnicodeRangeSegment[parts.Length];
            for (int i = 0; i < parts.Length; i++)
                segments[i] = UnicodeRangeSegment.Parse(parts[i].Trim());
            return new UnicodeRange(segments);
        }

        public bool Equals(UnicodeRange other) => _single.Equals(other._single) && Equals(_segments, other._segments);
        public override bool Equals(object? obj) => obj is UnicodeRange other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(_single, _segments);
        public override string ToString() => _segments is null ? _single.ToString() : string.Join(", ", _segments);
        public static bool operator ==(UnicodeRange left, UnicodeRange right) => left.Equals(right);
        public static bool operator !=(UnicodeRange left, UnicodeRange right) => !left.Equals(right);
    }

    public readonly partial struct UnicodeRangeSegment
    {
        private static readonly Regex s_regex = new(@"^(?:[uU]\+)?(?:([0-9a-fA-F](?:[0-9a-fA-F?]{1,5})?))$", RegexOptions.Compiled);

        public UnicodeRangeSegment(int start, int end)
        {
            Start = start;
            End = end;
        }

        public int Start { get; }
        public int End { get; }

        public bool IsInRange(int value) => Start <= value && value <= End;

        public static UnicodeRangeSegment Parse(string s)
        {
            if (string.IsNullOrEmpty(s))
                throw new FormatException("Could not parse specified Unicode range segment.");
            var parts = s.Split('-');
            int start, end;
            switch (parts.Length)
            {
                case 1:
                {
                    var single = s_regex.Match(parts[0]);
                    if (!single.Success)
                        throw new FormatException("Could not parse specified Unicode range segment.");
                    if (!single.Value.Contains('?'))
                    {
                        start = int.Parse(single.Groups[1].Value, NumberStyles.HexNumber);
                        end = start;
                    }
                    else
                    {
                        start = int.Parse(single.Groups[1].Value.Replace('?', '0'), NumberStyles.HexNumber);
                        end = int.Parse(single.Groups[1].Value.Replace('?', 'F'), NumberStyles.HexNumber);
                    }
                    break;
                }
                case 2:
                {
                    var first = s_regex.Match(parts[0]);
                    var second = s_regex.Match(parts[1]);
                    if (!first.Success || !second.Success)
                        throw new FormatException("Could not parse specified Unicode range segment.");
                    start = int.Parse(first.Groups[1].Value, NumberStyles.HexNumber);
                    end = int.Parse(second.Groups[1].Value, NumberStyles.HexNumber);
                    break;
                }
                default:
                    throw new FormatException("Could not parse specified Unicode range segment.");
            }
            return new UnicodeRangeSegment(start, end);
        }

        public bool Equals(UnicodeRangeSegment other) => Start == other.Start && End == other.End;
        public override bool Equals(object? obj) => obj is UnicodeRangeSegment other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Start, End);
        public override string ToString() => $"U+{Start:X}-U+{End:X}";
        public static bool operator ==(UnicodeRangeSegment left, UnicodeRangeSegment right) => left.Equals(right);
        public static bool operator !=(UnicodeRangeSegment left, UnicodeRangeSegment right) => !left.Equals(right);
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
    public sealed partial class KeyGesture
    {
        private static readonly Dictionary<string, Key> s_keySynonyms = new()
        {
            { "+", Key.OemPlus }, { "-", Key.OemMinus }, { ".", Key.OemPeriod }, { ",", Key.OemComma }
        };

        public KeyGesture(Key key, KeyModifiers modifiers = KeyModifiers.None)
        {
            Key = key;
            KeyModifiers = modifiers;
        }

        internal KeyGesture() { }

        public Key Key { get; }
        public KeyModifiers KeyModifiers { get; }

        public bool Equals(KeyGesture? other)
        {
            if (other is null) return false;
            if (ReferenceEquals(this, other)) return true;
            return Key == other.Key && KeyModifiers == other.KeyModifiers;
        }

        public override bool Equals(object? obj) => obj is KeyGesture kg && Equals(kg);
        public override int GetHashCode() => unchecked(((int)Key * 397) ^ (int)KeyModifiers);
        public static bool operator ==(KeyGesture? left, KeyGesture? right) => Equals(left, right);
        public static bool operator !=(KeyGesture? left, KeyGesture? right) => !Equals(left, right);

        public static KeyGesture Parse(string gesture)
        {
            var key = Key.None;
            var keyModifiers = KeyModifiers.None;
            int cstart = 0;
            for (int c = 0; c <= gesture.Length; c++)
            {
                char ch = c == gesture.Length ? '\0' : gesture[c];
                bool isLast = c == gesture.Length;
                if (isLast || (ch == '+' && cstart != c))
                {
                    var partSpan = gesture.AsSpan(cstart, c - cstart).Trim();
                    if (!TryParseKey(partSpan.ToString(), out key))
                        keyModifiers |= ParseModifier(partSpan);
                    cstart = c + 1;
                }
            }
            return new KeyGesture(key, keyModifiers);
        }

        public override string ToString() => ToString(null, null);

        public string ToString(string? format, IFormatProvider? formatProvider)
        {
            var formatInfo = format switch
            {
                null or "" or "g" => KeyGestureFormatInfo.Invariant,
                "p" => KeyGestureFormatInfo.GetInstance(formatProvider),
                _ => throw new FormatException("Unknown format specifier")
            };

            var s = new StringBuilder();
            static void Plus(StringBuilder sb) { if (sb.Length > 0) sb.Append('+'); }

            if ((KeyModifiers & KeyModifiers.Control) == KeyModifiers.Control)
                s.Append(formatInfo.Ctrl);
            if ((KeyModifiers & KeyModifiers.Shift) == KeyModifiers.Shift)
            {
                Plus(s);
                s.Append(formatInfo.Shift);
            }
            if ((KeyModifiers & KeyModifiers.Alt) == KeyModifiers.Alt)
            {
                Plus(s);
                s.Append(formatInfo.Alt);
            }
            if ((KeyModifiers & KeyModifiers.Meta) == KeyModifiers.Meta)
            {
                Plus(s);
                s.Append(formatInfo.Meta);
            }
            if (Key != Key.None || KeyModifiers == KeyModifiers.None)
            {
                Plus(s);
                s.Append(formatInfo.FormatKey(Key));
            }
            return s.ToString();
        }

        public bool Matches(KeyEventArgs? keyEvent)
            => keyEvent != null &&
               keyEvent.KeyModifiers == KeyModifiers &&
               ResolveNumPadOperationKey(keyEvent.Key) == ResolveNumPadOperationKey(Key);

        private static bool TryParseKey(string keyStr, out Key key)
        {
            key = Key.None;
            if (s_keySynonyms.TryGetValue(keyStr.ToLower(CultureInfo.InvariantCulture), out key))
                return true;
            return Enum.TryParse(keyStr, true, out key);
        }

        private static KeyModifiers ParseModifier(ReadOnlySpan<char> modifier)
        {
            if (modifier.Equals("ctrl".AsSpan(), StringComparison.OrdinalIgnoreCase))
                return KeyModifiers.Control;
            if (modifier.Equals("cmd".AsSpan(), StringComparison.OrdinalIgnoreCase) ||
                modifier.Equals("win".AsSpan(), StringComparison.OrdinalIgnoreCase) ||
                modifier.Equals("⌘".AsSpan(), StringComparison.OrdinalIgnoreCase))
                return KeyModifiers.Meta;
            return Enum.Parse<KeyModifiers>(modifier.ToString(), true);
        }

        private static Key ResolveNumPadOperationKey(Key key) => key switch
        {
            Key.Add => Key.OemPlus,
            Key.Subtract => Key.OemMinus,
            Key.Decimal => Key.OemPeriod,
            _ => key
        };
    }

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

    public partial struct TransformOperation
    {
        public OperationType Type;
        public Matrix Matrix;
        public DataLayout Data;

        public bool IsIdentity => Matrix.IsIdentity;

        public static TransformOperation Identity =>
            new() { Matrix = Matrix.Identity, Type = OperationType.Identity };

        public void Bake()
        {
            Matrix = Matrix.Identity;
            switch (Type)
            {
                case OperationType.Translate:
                    Matrix = Matrix.CreateTranslation(Data.Translate.X, Data.Translate.Y);
                    break;
                case OperationType.Rotate:
                    Matrix = Matrix.CreateRotation(Data.Rotate.Angle);
                    break;
                case OperationType.Scale:
                    Matrix = Matrix.CreateScale(Data.Scale.X, Data.Scale.Y);
                    break;
                case OperationType.Skew:
                    Matrix = Matrix.CreateSkew(Data.Skew.X, Data.Skew.Y);
                    break;
            }
        }

        public static bool TryInterpolate(TransformOperation? from, TransformOperation? to, double progress, ref TransformOperation result)
        {
            bool fromIdentity = !from.HasValue || from.Value.IsIdentity;
            bool toIdentity = !to.HasValue || to.Value.IsIdentity;
            if (fromIdentity && toIdentity)
            {
                result.Matrix = Matrix.Identity;
                return true;
            }
            var fromValue = fromIdentity ? Identity : from!.Value;
            var toValue = toIdentity ? Identity : to!.Value;
            var interpolationType = toIdentity ? fromValue.Type : toValue.Type;
            result.Type = interpolationType;
            switch (interpolationType)
            {
                case OperationType.Translate:
                    result.Data.Translate.X = InterpolationUtilities.InterpolateScalars(fromIdentity ? 0 : fromValue.Data.Translate.X, toIdentity ? 0 : toValue.Data.Translate.X, progress);
                    result.Data.Translate.Y = InterpolationUtilities.InterpolateScalars(fromIdentity ? 0 : fromValue.Data.Translate.Y, toIdentity ? 0 : toValue.Data.Translate.Y, progress);
                    result.Bake();
                    break;
                case OperationType.Rotate:
                    result.Data.Rotate.Angle = InterpolationUtilities.InterpolateScalars(fromIdentity ? 0 : fromValue.Data.Rotate.Angle, toIdentity ? 0 : toValue.Data.Rotate.Angle, progress);
                    result.Bake();
                    break;
                case OperationType.Scale:
                    result.Data.Scale.X = InterpolationUtilities.InterpolateScalars(fromIdentity ? 1 : fromValue.Data.Scale.X, toIdentity ? 1 : toValue.Data.Scale.X, progress);
                    result.Data.Scale.Y = InterpolationUtilities.InterpolateScalars(fromIdentity ? 1 : fromValue.Data.Scale.Y, toIdentity ? 1 : toValue.Data.Scale.Y, progress);
                    result.Bake();
                    break;
                case OperationType.Skew:
                    result.Data.Skew.X = InterpolationUtilities.InterpolateScalars(fromIdentity ? 0 : fromValue.Data.Skew.X, toIdentity ? 0 : toValue.Data.Skew.X, progress);
                    result.Data.Skew.Y = InterpolationUtilities.InterpolateScalars(fromIdentity ? 0 : fromValue.Data.Skew.Y, toIdentity ? 0 : toValue.Data.Skew.Y, progress);
                    result.Bake();
                    break;
                case OperationType.Matrix:
                {
                    var fm = fromIdentity ? Matrix.Identity : fromValue.Matrix;
                    var tm = toIdentity ? Matrix.Identity : toValue.Matrix;
                    if (!Matrix.TryDecomposeTransform(fm, out var fd) || !Matrix.TryDecomposeTransform(tm, out var td))
                        return false;
                    var interp = InterpolationUtilities.InterpolateDecomposedTransforms(ref fd, ref td, progress);
                    result.Matrix = InterpolationUtilities.ComposeTransform(interp);
                    break;
                }
                case OperationType.Identity:
                    result.Matrix = Matrix.Identity;
                    break;
            }
            return true;
        }

        public bool Equals(TransformOperation other) => Type == other.Type && Matrix.Equals(other.Matrix) && Data.Equals(other.Data);
        public override bool Equals(object? obj) => obj is TransformOperation other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(Type, Matrix, Data);
        public override string ToString() => $"TransformOperation {{ Type = {Type}, Matrix = {Matrix} }}";
        public static bool operator ==(TransformOperation left, TransformOperation right) => left.Equals(right);
        public static bool operator !=(TransformOperation left, TransformOperation right) => !left.Equals(right);

        [StructLayout(LayoutKind.Explicit)]
        public partial struct DataLayout
        {
            [FieldOffset(0)] public SkewLayout Skew;
            [FieldOffset(0)] public ScaleLayout Scale;
            [FieldOffset(0)] public TranslateLayout Translate;
            [FieldOffset(0)] public RotateLayout Rotate;

            public bool Equals(DataLayout other) => Translate.Equals(other.Translate);
            public override bool Equals(object? obj) => obj is DataLayout other && Equals(other);
            public override int GetHashCode() => Translate.GetHashCode();
            public override string ToString() => Translate.ToString();
            public static bool operator ==(DataLayout left, DataLayout right) => left.Equals(right);
            public static bool operator !=(DataLayout left, DataLayout right) => !left.Equals(right);

            public partial struct SkewLayout
            {
                public double X;
                public double Y;
                public bool Equals(SkewLayout other) => X.Equals(other.X) && Y.Equals(other.Y);
                public override bool Equals(object? obj) => obj is SkewLayout o && Equals(o);
                public override int GetHashCode() => HashCode.Combine(X, Y);
                public override string ToString() => $"({X}, {Y})";
                public static bool operator ==(SkewLayout left, SkewLayout right) => left.Equals(right);
                public static bool operator !=(SkewLayout left, SkewLayout right) => !left.Equals(right);
            }

            public partial struct ScaleLayout
            {
                public double X;
                public double Y;
                public bool Equals(ScaleLayout other) => X.Equals(other.X) && Y.Equals(other.Y);
                public override bool Equals(object? obj) => obj is ScaleLayout o && Equals(o);
                public override int GetHashCode() => HashCode.Combine(X, Y);
                public override string ToString() => $"({X}, {Y})";
                public static bool operator ==(ScaleLayout left, ScaleLayout right) => left.Equals(right);
                public static bool operator !=(ScaleLayout left, ScaleLayout right) => !left.Equals(right);
            }

            public partial struct TranslateLayout
            {
                public double X;
                public double Y;
                public bool Equals(TranslateLayout other) => X.Equals(other.X) && Y.Equals(other.Y);
                public override bool Equals(object? obj) => obj is TranslateLayout o && Equals(o);
                public override int GetHashCode() => HashCode.Combine(X, Y);
                public override string ToString() => $"({X}, {Y})";
                public static bool operator ==(TranslateLayout left, TranslateLayout right) => left.Equals(right);
                public static bool operator !=(TranslateLayout left, TranslateLayout right) => !left.Equals(right);
            }

            public partial struct RotateLayout
            {
                public double Angle;
                public bool Equals(RotateLayout other) => Angle.Equals(other.Angle);
                public override bool Equals(object? obj) => obj is RotateLayout o && Equals(o);
                public override int GetHashCode() => Angle.GetHashCode();
                public override string ToString() => $"{Angle}";
                public static bool operator ==(RotateLayout left, RotateLayout right) => left.Equals(right);
                public static bool operator !=(RotateLayout left, RotateLayout right) => !left.Equals(right);
            }
        }
    }

    public sealed partial class TransformOperations
    {
        public static TransformOperations Identity { get; } = new(new List<TransformOperation>());
        private readonly List<TransformOperation> _operations;

        internal TransformOperations() : this(new List<TransformOperation>()) { }

        private TransformOperations(List<TransformOperation> operations)
        {
            _operations = operations ?? throw new ArgumentNullException(nameof(operations));
            IsIdentity = CheckIsIdentity();
            Value = ApplyTransforms();
        }

        public bool IsIdentity { get; }
        public IReadOnlyList<TransformOperation> Operations => _operations;
        public Matrix Value { get; }

        public static TransformOperations Parse(string s) => TransformParser.Parse(s);
        public static Builder CreateBuilder(int capacity) => new(capacity);

        public static TransformOperations Interpolate(TransformOperations from, TransformOperations to, double progress)
        {
            var result = Identity;
            if (!TryInterpolate(from, to, progress, ref result))
                result = progress < 0.5 ? from : to;
            return result;
        }

        private Matrix ApplyTransforms(int startOffset = 0)
        {
            var matrix = Matrix.Identity;
            for (int i = startOffset; i < _operations.Count; i++)
                matrix *= _operations[i].Matrix;
            return matrix;
        }

        private bool CheckIsIdentity()
        {
            foreach (var op in _operations)
                if (!op.IsIdentity) return false;
            return true;
        }

        private static bool TryInterpolate(TransformOperations from, TransformOperations to, double progress, ref TransformOperations result)
        {
            bool fromIdentity = from.IsIdentity;
            bool toIdentity = to.IsIdentity;
            if (fromIdentity && toIdentity) return true;

            int matchingPrefixLength = ComputeMatchingPrefixLength(from, to);
            int fromSize = fromIdentity ? 0 : from._operations.Count;
            int toSize = toIdentity ? 0 : to._operations.Count;
            int numOperations = Math.Max(fromSize, toSize);

            var builder = new Builder(matchingPrefixLength);
            for (int i = 0; i < matchingPrefixLength; i++)
            {
                var interpolated = new TransformOperation { Type = TransformOperation.OperationType.Identity };
                if (!TransformOperation.TryInterpolate(
                    i >= fromSize ? null : from._operations[i],
                    i >= toSize ? null : to._operations[i],
                    progress,
                    ref interpolated))
                    return false;
                builder.Append(interpolated);
            }

            if (matchingPrefixLength < numOperations)
            {
                if (!Matrix.TryDecomposeTransform(from.ApplyTransforms(matchingPrefixLength), out var fd) ||
                    !Matrix.TryDecomposeTransform(to.ApplyTransforms(matchingPrefixLength), out var td))
                    return false;
                var t = InterpolationUtilities.InterpolateDecomposedTransforms(ref fd, ref td, progress);
                builder.AppendMatrix(InterpolationUtilities.ComposeTransform(t));
            }
            result = builder.Build();
            return true;
        }

        private static int ComputeMatchingPrefixLength(TransformOperations from, TransformOperations to)
        {
            int numOperations = Math.Min(from._operations.Count, to._operations.Count);
            for (int i = 0; i < numOperations; i++)
            {
                if (from._operations[i].Type != to._operations[i].Type)
                    return i;
            }
            return Math.Max(from._operations.Count, to._operations.Count);
        }

        public readonly partial struct Builder
        {
            private readonly List<TransformOperation> _operations;
            public Builder(int capacity) => _operations = new List<TransformOperation>(capacity);

            public void AppendTranslate(double x, double y)
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Translate };
                op.Data.Translate.X = x;
                op.Data.Translate.Y = y;
                op.Bake();
                _operations.Add(op);
            }

            public void AppendRotate(double angle)
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Rotate };
                op.Data.Rotate.Angle = angle;
                op.Bake();
                _operations.Add(op);
            }

            public void AppendScale(double x, double y)
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Scale };
                op.Data.Scale.X = x;
                op.Data.Scale.Y = y;
                op.Bake();
                _operations.Add(op);
            }

            public void AppendSkew(double x, double y)
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Skew };
                op.Data.Skew.X = x;
                op.Data.Skew.Y = y;
                op.Bake();
                _operations.Add(op);
            }

            public void AppendMatrix(Matrix matrix)
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Matrix, Matrix = matrix };
                _operations.Add(op);
            }

            public void AppendIdentity()
            {
                var op = new TransformOperation { Type = TransformOperation.OperationType.Identity, Matrix = Matrix.Identity };
                _operations.Add(op);
            }

            public void Append(TransformOperation toAdd) => _operations.Add(toAdd);
            public TransformOperations Build() => new(_operations);

            public bool Equals(Builder other) => ReferenceEquals(_operations, other._operations);
            public override bool Equals(object? obj) => obj is Builder b && Equals(b);
            public override int GetHashCode() => _operations?.GetHashCode() ?? 0;
            public override string ToString() => $"Builder({_operations?.Count ?? 0})";
            public static bool operator ==(Builder left, Builder right) => left.Equals(right);
            public static bool operator !=(Builder left, Builder right) => !left.Equals(right);
        }
    }

    internal static class TransformParser
    {
        private enum TransformFunction { Invalid, Translate, TranslateX, TranslateY, Scale, ScaleX, ScaleY, Skew, SkewX, SkewY, Rotate, Matrix }
        private enum Unit { None, Pixel, Radian, Gradian, Degree, Turn }
        private readonly record struct UnitValue(Unit Unit, double Value)
        {
            public static UnitValue Zero => new(Unit.None, 0);
            public static UnitValue One => new(Unit.None, 1);
        }

        private static readonly (string, TransformFunction)[] s_functionMapping =
        {
            ("translate", TransformFunction.Translate), ("translateX", TransformFunction.TranslateX),
            ("translateY", TransformFunction.TranslateY), ("scale", TransformFunction.Scale),
            ("scaleX", TransformFunction.ScaleX), ("scaleY", TransformFunction.ScaleY),
            ("skew", TransformFunction.Skew), ("skewX", TransformFunction.SkewX),
            ("skewY", TransformFunction.SkewY), ("rotate", TransformFunction.Rotate),
            ("matrix", TransformFunction.Matrix)
        };

        private static readonly (string, Unit)[] s_unitMapping =
        {
            ("deg", Unit.Degree), ("grad", Unit.Gradian), ("rad", Unit.Radian), ("turn", Unit.Turn), ("px", Unit.Pixel)
        };

        public static TransformOperations Parse(string s)
        {
            if (string.IsNullOrEmpty(s)) throw new ArgumentException(nameof(s));
            var span = s.AsSpan().Trim();
            if (span.Equals("none".AsSpan(), StringComparison.OrdinalIgnoreCase))
                return TransformOperations.Identity;

            var builder = TransformOperations.CreateBuilder(0);
            while (true)
            {
                int beginIndex = span.IndexOf('(');
                int endIndex = span.IndexOf(')');
                if (beginIndex == -1 || endIndex == -1 || endIndex < beginIndex)
                    throw new FormatException($"Invalid transform string: '{s}'.");
                var namePart = span.Slice(0, beginIndex).Trim();
                var function = ParseTransformFunction(namePart);
                if (function == TransformFunction.Invalid)
                    throw new FormatException($"Invalid transform string: '{s}'.");
                var valuePart = span.Slice(beginIndex + 1, endIndex - beginIndex - 1).Trim();
                ParseFunction(valuePart, function, in builder);
                span = span.Slice(endIndex + 1);
                if (span.IsWhiteSpace()) break;
            }
            return builder.Build();
        }

        private static UnitValue ParseValue(ReadOnlySpan<char> part)
        {
            int unitIndex = -1;
            for (int i = 0; i < part.Length; i++)
            {
                char c = part[i];
                if (char.IsDigit(c) || c == '-' || c == '+' || c == '.') continue;
                unitIndex = i;
                break;
            }
            var unit = Unit.None;
            if (unitIndex != -1)
            {
                unit = ParseUnit(part.Slice(unitIndex));
                part = part.Slice(0, unitIndex);
            }
            var value = double.Parse(part.ToString(), NumberStyles.Float, CultureInfo.InvariantCulture);
            return new UnitValue(unit, value);
        }

        private static int ParseValuePair(ReadOnlySpan<char> part, ref UnitValue left, ref UnitValue right)
        {
            int comma = part.IndexOf(',');
            if (comma != -1)
            {
                left = ParseValue(part.Slice(0, comma).Trim());
                right = ParseValue(part.Slice(comma + 1).Trim());
                return 2;
            }
            left = ParseValue(part);
            return 1;
        }

        private static int ParseCommaDelimitedValues(ReadOnlySpan<char> part, Span<UnitValue> outValues)
        {
            int idx = 0;
            while (true)
            {
                if (idx >= outValues.Length) throw new FormatException("Too many provided values.");
                int comma = part.IndexOf(',');
                if (comma == -1)
                {
                    if (!part.IsWhiteSpace()) outValues[idx++] = ParseValue(part.Trim());
                    break;
                }
                outValues[idx++] = ParseValue(part.Slice(0, comma).Trim());
                part = part.Slice(comma + 1);
            }
            return idx;
        }

        private static void ParseFunction(ReadOnlySpan<char> part, TransformFunction fn, in TransformOperations.Builder builder)
        {
            switch (fn)
            {
                case TransformFunction.Scale:
                case TransformFunction.ScaleX:
                case TransformFunction.ScaleY:
                {
                    var sx = UnitValue.One; var sy = UnitValue.One;
                    int count = ParseValuePair(part, ref sx, ref sy);
                    if (count != 1 && (fn == TransformFunction.ScaleX || fn == TransformFunction.ScaleY))
                        throw new FormatException($"Invalid format. {fn} expects 1 value.");
                    VerifyZeroOrUnit(fn, sx, Unit.None);
                    VerifyZeroOrUnit(fn, sy, Unit.None);
                    if (fn == TransformFunction.ScaleY) { sy = sx; sx = UnitValue.One; }
                    else if (fn == TransformFunction.Scale && count == 1) { sy = sx; }
                    builder.AppendScale(sx.Value, sy.Value);
                    break;
                }
                case TransformFunction.Skew:
                case TransformFunction.SkewX:
                case TransformFunction.SkewY:
                {
                    var sx = UnitValue.Zero; var sy = UnitValue.Zero;
                    int count = ParseValuePair(part, ref sx, ref sy);
                    if (count != 1 && (fn == TransformFunction.SkewX || fn == TransformFunction.SkewY))
                        throw new FormatException($"Invalid format. {fn} expects 1 value.");
                    VerifyZeroOrAngle(fn, sx);
                    VerifyZeroOrAngle(fn, sy);
                    if (fn == TransformFunction.SkewY) { sy = sx; sx = UnitValue.Zero; }
                    builder.AppendSkew(ToRadians(sx), ToRadians(sy));
                    break;
                }
                case TransformFunction.Rotate:
                {
                    var angle = UnitValue.Zero; UnitValue dummy = default;
                    int count = ParseValuePair(part, ref angle, ref dummy);
                    if (count != 1) throw new FormatException("Rotate expects 1 value.");
                    VerifyZeroOrAngle(fn, angle);
                    builder.AppendRotate(ToRadians(angle));
                    break;
                }
                case TransformFunction.Translate:
                case TransformFunction.TranslateX:
                case TransformFunction.TranslateY:
                {
                    var tx = UnitValue.Zero; var ty = UnitValue.Zero;
                    int count = ParseValuePair(part, ref tx, ref ty);
                    if (count != 1 && (fn == TransformFunction.TranslateX || fn == TransformFunction.TranslateY))
                        throw new FormatException($"Invalid format. {fn} expects 1 value.");
                    VerifyZeroOrUnit(fn, tx, Unit.Pixel);
                    VerifyZeroOrUnit(fn, ty, Unit.Pixel);
                    if (fn == TransformFunction.TranslateY) { ty = tx; tx = UnitValue.Zero; }
                    builder.AppendTranslate(tx.Value, ty.Value);
                    break;
                }
                case TransformFunction.Matrix:
                {
                    Span<UnitValue> vals = stackalloc UnitValue[6];
                    int count = ParseCommaDelimitedValues(part, vals);
                    if (count != 6) throw new FormatException("Matrix expects 6 values.");
                    foreach (var v in vals) VerifyZeroOrUnit(fn, v, Unit.None);
                    builder.AppendMatrix(new Matrix(vals[0].Value, vals[1].Value, vals[2].Value, vals[3].Value, vals[4].Value, vals[5].Value));
                    break;
                }
            }
        }

        private static void VerifyZeroOrUnit(TransformFunction fn, UnitValue v, Unit unit)
        {
            if (!(v.Unit == Unit.None && v.Value == 0d) && v.Unit != unit)
                throw new FormatException($"Invalid value {v.Value} {v.Unit} for {fn}");
        }

        private static void VerifyZeroOrAngle(TransformFunction fn, UnitValue v)
        {
            if (v.Value != 0d && v.Unit is not (Unit.Radian or Unit.Gradian or Unit.Degree or Unit.Turn))
                throw new FormatException($"Invalid angle {v.Value} {v.Unit} for {fn}");
        }

        private static Unit ParseUnit(ReadOnlySpan<char> part)
        {
            foreach (var (name, unit) in s_unitMapping)
                if (part.Equals(name.AsSpan(), StringComparison.OrdinalIgnoreCase)) return unit;
            throw new FormatException($"Invalid unit: {part.ToString()}");
        }

        private static TransformFunction ParseTransformFunction(ReadOnlySpan<char> part)
        {
            foreach (var (name, fn) in s_functionMapping)
                if (part.Equals(name.AsSpan(), StringComparison.OrdinalIgnoreCase)) return fn;
            return TransformFunction.Invalid;
        }

        private static double ToRadians(UnitValue v) => v.Unit switch
        {
            Unit.Radian => v.Value,
            Unit.Gradian => v.Value * (Math.PI / 200.0),
            Unit.Degree => v.Value * (Math.PI / 180.0),
            Unit.Turn => v.Value * (Math.PI * 2.0),
            _ => v.Value
        };
    }
}
