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

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI scrolls. What the template does not bind shows the content of the scroll viewer, also in the tree here.</summary>
    public partial class ScrollContentPresenter
    {
        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            if (TemplatedParent is ScrollViewer owner && !IsSet(ContentProperty)) Bind(ContentProperty, owner.GetObservable(ContentProperty), BindingPriority.Template);
        }
    }
}
