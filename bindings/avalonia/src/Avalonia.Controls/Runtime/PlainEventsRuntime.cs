#nullable enable
// Events FerroUI raises whose members .NET calls, and the classes of their arguments.
using System.Runtime.CompilerServices;
using Avalonia.Interactivity;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    internal static class PlainEvents
    {
        [ModuleInitializer]
        internal static void Register()
        {
            ValueKind<GridLength>.Number = 18;
        }
    }

    public partial class TextBox
    {
        /// <summary>FerroUI raises the event before it reports the text.</summary>
        internal static Interactive? WithText(Visual? source)
        {
            if (source is TextBox box) TextProperty.ReadBack(box);
            return source as Interactive;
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
