using System;
using System.Linq;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.UnitTests
{
    // What the tests of upstream start an application with. FerroUI has these services itself, so these have nothing to do.
    public sealed class HeadlessFontManagerStub : TestFontManager;
    public sealed class HeadlessPlatformRenderInterface;
    public sealed class KeyboardNavigationHandler
    {
        public void SetOwner(object owner) { }

        /// <summary>The next element of a direction, as FerroUI finds it for the keys of a window.</summary>
        public static unsafe IInputElement? GetNext(IInputElement element, NavigationDirection direction)
        {
            ulong next;
            FerroElementBridge.Enter();
            int status = FerroAbi.ferro_keyboard_navigation_handler_get_next(((AvaloniaObject)element).FerroHandle, (int)direction, &next);
            FerroElementBridge.Leave();
            FerroAbi.Check(status);
            return FerroObjects.Take<IInputElement>(next);
        }
    }

    /// <summary>A binding markup sets when its control is initialized.</summary>
    public static class DelayedBinding
    {
        public static void Add(StyledElement target, AvaloniaProperty property, BindingBase binding)
        {
            if (target.IsInitialized) target.Bind(property, binding);
            else target.Initialized += Apply;

            void Apply(object? sender, EventArgs e)
            {
                target.Initialized -= Apply;
                target.Bind(property, binding);
            }
        }
    }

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

        extension(TabControl tabs)
        {
            public ContentPresenter? ContentPart => tabs.GetVisualDescendants().OfType<ContentPresenter>().FirstOrDefault(one => one.TemplatedParent == tabs && one.Name == "PART_SelectedContentHost");
        }

        extension(Viewbox box)
        {
            public ITransform? InternalTransform => box.GetVisualChildren().FirstOrDefault()?.RenderTransform;
        }

        extension(Control)
        {
            /// <summary>FerroUI has no queue of elements to load that is left from the dispatcher of another test.</summary>
            public static void ResetLoadedQueueForUnitTests() { }
        }

        extension(Application application)
        {
            /// <summary>FerroUI has the theme variant of an application from the start.</summary>
            public void InitializeThemeVariant() { }
        }

        extension(ItemsPresenter presenter)
        {
            public Control? ContainerFromIndex(int index) => (presenter.TemplatedParent as ItemsControl)?.ContainerFromIndex(index);
        }

        extension(TableViewRow row)
        {
            public TableViewCellsPresenter? CellsPresenter => row.FindDescendantOfType<TableViewCellsPresenter>();
        }
    }
}
