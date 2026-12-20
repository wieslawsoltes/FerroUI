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

}

namespace Avalonia.Media
{

}

namespace Avalonia.Media.Transformation
{
}

namespace Avalonia.Media.Fonts
{
    public readonly partial struct FontCollectionKey
    {
        public int CompareTo(object? obj) => obj is FontCollectionKey other ? CompareTo(other) : 1;
        public int CompareTo(FontCollectionKey other) => (Weight, Style, Stretch).CompareTo((other.Weight, other.Style, other.Stretch));
    }
}
