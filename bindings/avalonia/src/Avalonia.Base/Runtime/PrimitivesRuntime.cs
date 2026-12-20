#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Media;
using Avalonia.Media.Immutable;

namespace Avalonia
{
    public sealed partial class UnsetValueType { internal static readonly UnsetValueType Instance = new(); }
}

namespace Avalonia.Media
{
    public sealed partial class Colors
    {
    }

    public partial class FontFamily
    {
        private string? _nativeName;
        private FontFamily? _native;

        /// <summary>The family by the name FerroUI finds it by.</summary>
        internal FontFamily Native => Key is null || _native is null && NativeName is var name && name == Name ? this : _native ??= new FontFamily(NativeName);

        /// <summary>The families as the native font manager finds them: a family of a registered collection keeps
        /// its collection (<c>fonts:App#Roboto</c>), and one of the assets of an application gets one, without which the
        /// name would be looked up in the system fonts.</summary>
        internal string NativeName
        {
            get
            {
                if (_nativeName != null) return _nativeName;
                bool isFinal = true;
                var (source, names) = (Key is { } key ? Uri.UnescapeDataString(key.Source.OriginalString) : null, FamilyNames.ToString());
                if (source != null)
                    names = !source.StartsWith(FontManager.CompositeFontScheme, StringComparison.Ordinal) ? Fonts.FontsOfFerro.KeyOf(source, Key!.BaseUri, ref isFinal) is { } collection ? collection + "#" + names : names
                        : string.Join(", ", source[(FontManager.CompositeFontScheme.Length + 1)..].Split(',', StringSplitOptions.TrimEntries).Select(name =>
                        {
                            int at = name.IndexOf('#');
                            return at > 0 && Fonts.FontsOfFerro.KeyOf(name[..at], Key!.BaseUri, ref isFinal) is { } part ? part + name[at..] : name[(at + 1)..];
                        }));
                if (isFinal) _nativeName = names;
                return names;
            }
        }
    }
}
