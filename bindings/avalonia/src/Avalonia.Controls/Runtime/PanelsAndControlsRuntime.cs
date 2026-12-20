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

    public partial class LayoutTransformControl
    {
        static LayoutTransformControl()
        {
            LayoutTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, e) => x.OnLayoutTransformChanged(e));
        }

        public Control? TransformRoot => Child;

        /// <summary>FerroUI has the value of the transform, so one that can change is given to it again when it does.</summary>
        private void OnLayoutTransformChanged(AvaloniaPropertyChangedEventArgs e)
        {
            if (e.OldValue is Transform before) before.Changed -= OnTransformChanged;
            if (e.NewValue is Transform after) after.Changed += OnTransformChanged;
        }

        private void OnTransformChanged(object? sender, EventArgs e) => SyncPropertyToFerro(LayoutTransformProperty, null, LayoutTransform);
    }
}

