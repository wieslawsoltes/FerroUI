#nullable enable
using Avalonia.Layout;

namespace Avalonia.Controls
{

    public static partial class Flex
    {
        public static FlexAlignItems? GetAlignSelf(Layoutable layoutable) => layoutable.GetValue(AlignSelfProperty);
        public static void SetAlignSelf(Layoutable layoutable, FlexAlignItems? value) => layoutable.SetValue(AlignSelfProperty, value);
    }

    public partial class LayoutTransformControl
    {
        private protected override void OnElementWritten()
        {
            base.OnElementWritten();
            // FerroUI turns the child: the transform is one of its own.
            if (Child is { } child) RenderTransformProperty.ReadBack(child);
        }

        public Control? TransformRoot => Child;
    }
}

