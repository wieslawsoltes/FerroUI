#nullable enable
namespace Avalonia.Controls
{
    public abstract partial class VirtualizingPanel
    {
        private ItemsControl Host => ItemsControl ?? throw new InvalidOperationException("The VirtualizingPanel does not belong to an ItemsControl.");
    }

    public partial class LayoutTransformControl
    {
        private protected override void OnElementWritten()
        {
            base.OnElementWritten();
            // FerroUI turns the child: the transform is one of its own.
            if (Child is { } child) child.Adopt(RenderTransformProperty, (ITransform?)NativeResources.Own(child, RenderTransformProperty.FerroPropertyId));
        }
    }

    public partial class Control
    {
        private Templates.DataTemplates? _dataTemplates { get => OfControl?.DataTemplates; set => MakeOfControl().DataTemplates = Templates.NativeContent.Tie(this, value!); }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class PipsPagerTemplateSettings
    {
        public AvaloniaList<int> Pips { get; } = new();

        /// <summary>The list has the numbers of the pages, which are one after the other.</summary>
        internal override unsafe void ElementMade(int what)
        {
            int count = FerroImports.Pips((void*)NativeAddress);
            if (Pips.Count > count) Pips.RemoveRange(count, Pips.Count - count);
            else Pips.AddRange(Enumerable.Range(Pips.Count + 1, count - Pips.Count));
        }
    }
}

