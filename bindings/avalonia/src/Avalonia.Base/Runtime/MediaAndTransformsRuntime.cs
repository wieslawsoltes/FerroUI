#nullable enable
using System.Buffers.Text;
using Avalonia.Media.TextFormatting;
using Avalonia.Rendering;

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
