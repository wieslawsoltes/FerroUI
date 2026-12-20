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
