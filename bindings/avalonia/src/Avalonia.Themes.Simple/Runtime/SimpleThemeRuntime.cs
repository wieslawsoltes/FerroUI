#nullable enable
using System;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Layout;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Themes.Simple
{
    public partial class SimpleTheme
    {
        public SimpleTheme(IServiceProvider? sp = null)
        {
            FerroBackendHost.SetTheme(FerroThemeKind.Simple);
            RegisterDefaultControlThemes();
        }

        private void RegisterDefaultControlThemes()
        {
            var cbTheme = new ControlTheme(typeof(CommandBar));
            cbTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<CommandBar>((parent, scope) =>
            {
                var root = new Grid { ColumnDefinitions = new ColumnDefinitions("Auto,*,Auto") };
                var contentPresenter = new ContentPresenter { Name = "PART_ContentPresenter" };
                contentPresenter[!ContentPresenter.ContentProperty] = parent[!CommandBar.ContentProperty];
                Grid.SetColumn(contentPresenter, 0);
                scope.Register("PART_ContentPresenter", contentPresenter);

                var primary = new ItemsControl
                {
                    Name = "PART_PrimaryItemsControl",
                    ItemsSource = parent.VisiblePrimaryCommands,
                    ItemsPanel = new FuncTemplate<Panel?>(() => new StackPanel { Orientation = Orientation.Horizontal }),
                };
                Grid.SetColumn(primary, 1);
                scope.Register("PART_PrimaryItemsControl", primary);

                var overflowButton = new Button { Name = "PART_OverflowButton" };
                overflowButton[!Visual.IsVisibleProperty] = parent[!CommandBar.IsOverflowButtonVisibleProperty];
                Grid.SetColumn(overflowButton, 2);
                scope.Register("PART_OverflowButton", overflowButton);

                var overflowPresenter = new ItemsControl
                {
                    Name = "PART_OverflowPresenter",
                    ItemsSource = parent.OverflowItems,
                };
                scope.Register("PART_OverflowPresenter", overflowPresenter);

                var popup = new Popup
                {
                    Name = "PART_OverflowPopup",
                    PlacementTarget = parent,
                    Child = new Border { Child = new ScrollViewer { Content = overflowPresenter } },
                };
                scope.Register("PART_OverflowPopup", popup);

                root.Children.Add(contentPresenter);
                root.Children.Add(primary);
                root.Children.Add(overflowButton);
                root.Children.Add(popup);
                return root;
            })));
            Resources[typeof(CommandBar)] = cbTheme;

            var btnTheme = new ControlTheme(typeof(CommandBarButton));
            btnTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<CommandBarButton>((parent, scope) =>
            {
                var iconPresenter = new ContentPresenter { Name = "PART_IconPresenter" };
                iconPresenter[!ContentPresenter.ContentProperty] = parent[!CommandBarButton.IconProperty];
                scope.Register("PART_IconPresenter", iconPresenter);
                var panel = new StackPanel { Children = { iconPresenter } };
                return panel;
            })));
            Resources[typeof(CommandBarButton)] = btnTheme;

            var toggleTheme = new ControlTheme(typeof(CommandBarToggleButton));
            toggleTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<CommandBarToggleButton>((parent, scope) =>
            {
                var iconPresenter = new ContentPresenter { Name = "PART_IconPresenter" };
                iconPresenter[!ContentPresenter.ContentProperty] = parent[!CommandBarToggleButton.IconProperty];
                scope.Register("PART_IconPresenter", iconPresenter);
                var panel = new StackPanel { Children = { iconPresenter } };
                return panel;
            })));
            Resources[typeof(CommandBarToggleButton)] = toggleTheme;
        }
    }
}
