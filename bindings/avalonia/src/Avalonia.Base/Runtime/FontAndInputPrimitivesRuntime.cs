#nullable enable
using System.Collections.Immutable;
using System.Text.RegularExpressions;
using Avalonia.Input.Platform;
using Avalonia.Media.Fonts;
using Avalonia.Platform.Storage;

namespace Avalonia.Media.Fonts
{
    public readonly partial struct FontCollectionKey
    {
        public int CompareTo(FontCollectionKey other) => (Weight, Style, Stretch).CompareTo((other.Weight, other.Style, other.Stretch));
    }
}
