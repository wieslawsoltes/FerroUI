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
