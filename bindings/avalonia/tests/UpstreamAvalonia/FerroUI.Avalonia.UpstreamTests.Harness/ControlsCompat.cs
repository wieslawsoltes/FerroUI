using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.VisualTree;

namespace Avalonia.UnitTests
{
    /// <summary>What the tests of upstream use of the internals of the controls, by the public members that say the same.</summary>
    public static class ControlsCompat
    {
        extension(TableViewRow row)
        {
            public TableViewCellsPresenter? CellsPresenter => row.GetVisualDescendants().OfType<TableViewCellsPresenter>().FirstOrDefault();
        }

        extension(Popup popup)
        {
            public Control? Host => popup.Child?.GetVisualAncestors().OfType<Control>().FirstOrDefault(static above => above is PopupRoot or OverlayPopupHost);
        }
    }
}
