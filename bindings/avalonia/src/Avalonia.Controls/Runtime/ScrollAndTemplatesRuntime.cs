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
