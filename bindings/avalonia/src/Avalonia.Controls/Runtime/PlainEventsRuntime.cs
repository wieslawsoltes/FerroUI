#nullable enable
// Events FerroUI raises whose members .NET calls, and the classes of their arguments.
using System.Runtime.CompilerServices;
using Avalonia.Interactivity;

namespace Avalonia.Controls
{
    internal static class PlainEvents
    {
        [ModuleInitializer]
        internal static void Register()
        {
            RoutedEvent.AddPlainArgs(static (routedEvent, source) => new TextChangedEventArgs(routedEvent, source as Interactive));
            RoutedEvent.AddPlainArgs(static (routedEvent, source) =>
            {
                // FerroUI raises it before it reports the text.
                if (source is TextBox box) TextBox.TextProperty.ReadBack(box);
                return new TextChangingEventArgs(routedEvent, source as Interactive);
            });
            RoutedEvent.AddPlainArgs(static (routedEvent, source) => new DrawerClosingEventArgs(routedEvent) { Source = source });
            RoutedEvent.AddPlainArgs<RequestBringIntoViewEventArgs>(
                static (routedEvent, source, in input) => new RequestBringIntoViewEventArgs
                {
                    RoutedEvent = routedEvent, Source = source, TargetObject = source as Visual, TargetRect = new Rect(input.X, input.Y, input.DeltaX, input.DeltaY),
                },
                static (e, ref input) =>
                {
                    var target = ((RequestBringIntoViewEventArgs)e).TargetRect;
                    (input.X, input.Y, input.DeltaX, input.DeltaY) = (target.X, target.Y, target.Width, target.Height);
                });
        }
    }

    public partial class Expander
    {
        static Expander()
        {
            CollapsingEvent.AddClassHandler<Expander>(static (x, e) => x.OnCollapsing(e));
            CollapsedEvent.AddClassHandler<Expander>(static (x, e) => x.OnCollapsed(e));
            ExpandingEvent.AddClassHandler<Expander>(static (x, e) => x.OnExpanding(e));
            ExpandedEvent.AddClassHandler<Expander>(static (x, e) => x.OnExpanded(e));
        }
    }

    public partial class SplitView
    {
        static SplitView()
        {
            PaneClosedEvent.AddClassHandler<SplitView>(static (x, e) => x.OnPaneClosed(e));
            PaneClosingEvent.AddClassHandler<SplitView>(static (x, e) => x.OnPaneClosing(e));
            PaneOpenedEvent.AddClassHandler<SplitView>(static (x, e) => x.OnPaneOpened(e));
            PaneOpeningEvent.AddClassHandler<SplitView>(static (x, e) => x.OnPaneOpening(e));
        }
    }
}
