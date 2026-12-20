#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Linq;
using Avalonia.Collections;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls.Templates
{
    public static partial class TemplateExtensions
    {
        public static IEnumerable<Control> GetTemplateChildren(this TemplatedControl control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            foreach (var v in GetTemplateDescendants(control))
            {
                if (v is Control c)
                    yield return c;
            }
        }

        public static IEnumerable<Visual> GetTemplateDescendants(this TemplatedControl control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            var stack = new Stack<Visual>();
            PushChildren(control, stack);
            while (stack.Count > 0)
            {
                var current = stack.Pop();
                if (ReferenceEquals(current.TemplatedParent, control))
                {
                    yield return current;
                }
                PushChildren(current, stack);
            }
        }

        private static void PushChildren(Visual visual, Stack<Visual> stack)
        {
            var vc = visual.VisualChildren;
            for (int i = vc.Count - 1; i >= 0; i--)
                stack.Push(vc[i]);
        }
    }
}

namespace Avalonia.Controls
{
    public static partial class ControlExtensions
    {
        public static void BringIntoView(this Control control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            BringIntoViewCore(control, null);
        }

        public static void BringIntoView(this Control control, Rect rect)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            BringIntoViewCore(control, rect);
        }

        private static void BringIntoViewCore(Control control, Rect? rect)
        {
            if (!control.IsEffectivelyVisible)
                return;
            if (control.VisualRoot != null && (!control.IsMeasureValid || !control.IsArrangeValid))
            {
                // Where the control is, is known at the end of the layout.
                EventHandler? handler = null;
                handler = (_, _) =>
                {
                    control.LayoutUpdated -= handler;
                    if (control.IsEffectivelyVisible) RaiseBringIntoView(control, rect ?? new Rect(control.Bounds.Size));
                };
                control.LayoutUpdated += handler;
                return;
            }
            RaiseBringIntoView(control, rect ?? new Rect(control.Bounds.Size));
        }

        private static void RaiseBringIntoView(Control control, Rect rect)
        {
            var args = new RequestBringIntoViewEventArgs
            {
                RoutedEvent = Control.RequestBringIntoViewEvent,
                TargetObject = control,
                TargetRect = rect,
                Source = control,
            };
            control.RaiseEvent(args);
        }
    }

    /// <summary>A column or a row, whose grid in FerroUI has the same one.</summary>
    public abstract partial class DefinitionBase
    {
        private bool _isRead;

        internal Grid? Owner { get; set; }
        internal virtual FerroGridDefinition Value => default;
        private protected virtual void SetLength(GridLength length) { }
        private protected double Actual => Owner?.ReadDefinition(this).Actual ?? 0;

        // It is in the grid, not an object of its own.
        protected override ulong CreateNativeFerroHandle() => 0;

        private protected static FerroGridDefinition Of(GridLength length, double minimum, double maximum)
            => new() { Size = length.Value, Unit = (int)length.GridUnitType, Minimum = minimum, Maximum = maximum };

        internal void Read(in FerroGridDefinition value)
        {
            if (value.Size == Value.Size && value.Unit == Value.Unit) return;
            _isRead = true;
            try { SetLength(new GridLength(value.Size, (GridUnitType)value.Unit)); }
            finally { _isRead = false; }
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (!_isRead) Owner?.SendDefinition(this, change.Property == SharedSizeGroupProperty);
        }
    }

    public partial class ColumnDefinition
    {
        internal override FerroGridDefinition Value => Of(Width, MinWidth, MaxWidth);
        private protected override void SetLength(GridLength length) => SetCurrentValue(WidthProperty, length);
        public double ActualWidth => Actual;
    }

    public partial class RowDefinition
    {
        internal override FerroGridDefinition Value => Of(Height, MinHeight, MaxHeight);
        private protected override void SetLength(GridLength length) => SetCurrentValue(HeightProperty, length);
        public double ActualHeight => Actual;
    }

    public partial class GridSplitter
    {
        static GridSplitter()
        {
            static void Moved(GridSplitter splitter, Avalonia.Interactivity.RoutedEventArgs _) => splitter.FindAncestorOfType<Grid>()?.ReadDefinitions();
            DragDeltaEvent.AddClassHandler<GridSplitter>(Moved, handledEventsToo: true);
            DragCompletedEvent.AddClassHandler<GridSplitter>(Moved, handledEventsToo: true);
            KeyDownEvent.AddClassHandler<GridSplitter>(Moved, handledEventsToo: true);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
}

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI scrolls the content and brings it into view; the offset is read back from it.</summary>
    public partial class ScrollContentPresenter
    {
        private bool ReadScroll(Span<double> values) => FerroElementBridge.ScrollInfo(FerroHandle, values);

        /// <summary>Content that scrolls itself has an offset of its own, which FerroUI follows.</summary>
        public Vector Offset
        {
            get
            {
                Span<double> values = stackalloc double[6];
                return ReadScroll(values) && values[2] > 0 ? new Vector(values[0], values[1]) : GetValue(OffsetProperty);
            }
            set => SetValue(OffsetProperty, value);
        }

        /// <summary>What the template does not bind follows the scroll viewer, as the presenter of FerroUI has it.</summary>
        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (this.FindAncestorOfType<ScrollViewer>() is { } owner) Follow(owner);
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            if (TemplatedParent is ScrollViewer owner) Follow(owner);
        }

        private void Follow(ScrollViewer owner)
        {
            if (!IsSet(ContentProperty)) Bind(ContentProperty, owner.GetObservable(ContentProperty), BindingPriority.Template);
            if (!IsSet(OffsetProperty)) Bind(OffsetProperty, owner.GetObservable(ScrollViewer.OffsetProperty), BindingPriority.Template);
        }

        public Size Extent
        {
            get
            {
                Span<double> values = stackalloc double[6];
                return ReadScroll(values) ? new Size(values[2], values[3]) : default;
            }
        }

        public Size Viewport
        {
            get
            {
                Span<double> values = stackalloc double[6];
                return ReadScroll(values) ? new Size(values[4], values[5]) : default;
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property != OffsetProperty) return;
            Span<double> values = stackalloc double[6];
            if (!ReadScroll(values)) return;
            // FerroUI keeps the offset within the extent once it knows it.
            var offset = new Vector(values[0], values[1]);
            if (offset != Offset && values[2] > 0) SetCurrentValue(OffsetProperty, offset);
        }

        public bool BringDescendantIntoView(Visual target, Rect targetRect)
        {
            if (target is not Control control) return false;
            var before = Offset;
            control.BringIntoView(targetRect);
            return before != Offset;
        }
    }
}
