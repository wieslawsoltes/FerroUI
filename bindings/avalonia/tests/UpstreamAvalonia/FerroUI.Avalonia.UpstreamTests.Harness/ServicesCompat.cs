using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Data;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;

namespace Avalonia.UnitTests
{
    // What the tests of upstream start an application with. FerroUI has these services itself, so these have nothing to do.
    public sealed class HeadlessFontManagerStub : TestFontManager;
    public sealed class HeadlessPlatformRenderInterface;
    public sealed class InputManager;
    public sealed class KeyboardNavigationHandler
    {
        public void SetOwner(object owner) { }
    }

    /// <summary>A binding markup sets when its control is in a tree.</summary>
    public static class DelayedBinding
    {
        public static void Add(StyledElement target, AvaloniaProperty property, BindingBase binding) => target.Bind(property, binding);
    }

    public interface IContentPresenterHost;

    /// <summary>Internal members of upstream the tests use, by the public ones that say the same.</summary>
    public static class InternalsCompat
    {
        extension(ListBox list)
        {
            public int GetAnchorIndex() => list.Selection.AnchorIndex;
        }

        extension(ComboBox)
        {
            public static string pcDropdownOpen => ":dropdownopen";
            public static string pcPressed => ":pressed";
        }

        extension(ItemsPresenter presenter)
        {
            public Control? ContainerFromIndex(int index) => (presenter.TemplatedParent as ItemsControl)?.ContainerFromIndex(index);
        }

        extension(Visual visual)
        {
            public Visual? GetVisualRoot() => visual.IsAttachedToVisualTree() ? System.Linq.Enumerable.Last(visual.GetSelfAndVisualAncestors()) : null;
        }
    }
}
