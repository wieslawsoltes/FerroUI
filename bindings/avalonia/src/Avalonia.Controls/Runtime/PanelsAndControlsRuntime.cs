#nullable enable
namespace Avalonia.Controls
{

    public partial class LayoutTransformControl
    {
        private protected override void OnElementWritten()
        {
            base.OnElementWritten();
            // FerroUI turns the child: the transform is one of its own.
            if (Child is { } child) child.Adopt(RenderTransformProperty, (ITransform?)NativeResources.Own(child, RenderTransformProperty.FerroPropertyId));
        }
    }
}

