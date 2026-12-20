#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{

    public static partial class Flex
    {
        public static FlexAlignItems? GetAlignSelf(Layoutable layoutable) => layoutable.GetValue(AlignSelfProperty);
        public static void SetAlignSelf(Layoutable layoutable, FlexAlignItems? value) => layoutable.SetValue(AlignSelfProperty, value);
    }

    [global::FerroUI.Avalonia.Interop.FerroHears("Child")]
    public partial class LayoutTransformControl
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            // FerroUI turns the child: the transform is one of its own.
            if (change.Property == ChildProperty && change.NewValue is Control child) RenderTransformProperty.ReadBack(child);
        }

        public Control? TransformRoot => Child;
    }
}

