#nullable enable
using System;
using System.Buffers.Text;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Media.TextFormatting;
using Avalonia.Platform;
using Avalonia.Rendering;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Media
{

    public sealed partial class FontManager
    {
        private static readonly FontManager s_current = new(null!);
        private readonly Dictionary<Uri, Fonts.IFontCollection> _collections = new();

        public static FontManager Current => s_current;
        public FontFamily DefaultFontFamily => FontFamily.Default;

        public void AddFontCollection(Fonts.IFontCollection fontCollection)
        {
            if (fontCollection is null) return;
            _collections[fontCollection.Key] = fontCollection;
            if (fontCollection is Fonts.FontCollectionBase fcb)
                fcb.FlushToNative();
        }

        public void RemoveFontCollection(Uri key)
        {
            if (key != null) _collections.Remove(key);
        }
    }
}

namespace Avalonia.Media.Fonts
{
    public abstract partial class FontCollectionBase
    {
        private readonly List<byte[]> _fontBuffers = new();
        private readonly List<FontFamily> _families = new();
        private bool _flushed;

        public int Count => _families.Count;
        public FontFamily this[int index] => _families[index];
        public IEnumerator<FontFamily> GetEnumerator() => _families.GetEnumerator();
        System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => _families.GetEnumerator();

        protected void AddFontFamily(FontFamily fontFamily)
        {
            if (fontFamily != null && !_families.Contains(fontFamily))
                _families.Add(fontFamily);
        }

        public bool TryAddGlyphTypeface(Stream stream, out GlyphTypeface glyphTypeface)
        {
            glyphTypeface = default!;
            if (stream is null) return false;
            byte[] bytes;
            if (stream is MemoryStream ms && ms.TryGetBuffer(out var seg))
            {
                bytes = seg.ToArray();
            }
            else
            {
                using var copy = new MemoryStream();
                stream.CopyTo(copy);
                bytes = copy.ToArray();
            }
            if (bytes.Length == 0) return false;
            _fontBuffers.Add(bytes);
            if (_flushed && FerroNative.IsAvailable)
            {
                FerroNative.AddFontBytes(Key.ToString(), bytes);
            }
            return true;
        }

        internal void FlushToNative()
        {
            _flushed = true;
            if (!FerroNative.IsAvailable) return;
            var uri = Key?.ToString();
            if (string.IsNullOrEmpty(uri)) return;
            for (int i = 0; i < _fontBuffers.Count; i++)
            {
                FerroNative.AddFontBytes(uri, _fontBuffers[i]);
            }
        }
    }
}

namespace Avalonia
{
    public partial class VisualTreeAttachmentEventArgs
    {
        private readonly Visual? _attachmentPoint;
        private readonly IPresentationSource? _presentationSource;
        private Visual? _rootVisual;

        public VisualTreeAttachmentEventArgs(Visual attachmentPoint, IPresentationSource? presentationSource)
        {
            _attachmentPoint = attachmentPoint;
            _presentationSource = presentationSource;
            _rootVisual = attachmentPoint;
        }

        internal VisualTreeAttachmentEventArgs(Visual attachmentPoint, Visual? rootVisual)
        {
            _attachmentPoint = attachmentPoint;
            _rootVisual = rootVisual ?? attachmentPoint;
        }

        public Visual AttachmentPoint => _attachmentPoint!;
        public IPresentationSource PresentationSource => _presentationSource ?? Visual.SourceOf(RootVisual);
        public Visual RootVisual { get => _rootVisual!; set => _rootVisual = value; }
    }
}
