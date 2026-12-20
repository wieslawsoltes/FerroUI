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

namespace Avalonia.Media.Fonts
{
    public readonly partial struct FontCollectionKey
    {
        public int CompareTo(object? obj) => obj is FontCollectionKey other ? CompareTo(other) : 1;
        public int CompareTo(FontCollectionKey other) => (Weight, Style, Stretch).CompareTo((other.Weight, other.Style, other.Stretch));
    }

}

namespace Avalonia.Media
{

    public readonly partial struct FontVariationInstance
    {
        public IReadOnlyDictionary<OpenTypeTag, float> Coordinates { get; }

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
        public GlyphTypeface GlyphTypeface
        {
            get
            {
                if (FontManager.Current.TryGetGlyphTypeface(this, out var gt))
                    return gt;
                throw new InvalidOperationException($"Could not create glyphTypeface for {FontFamily?.Name}");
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
    }

}

namespace Avalonia.Media.Transformation
{
}
