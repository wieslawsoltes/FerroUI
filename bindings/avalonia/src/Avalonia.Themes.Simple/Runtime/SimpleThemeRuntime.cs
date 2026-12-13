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

            var tvTheme = new ControlTheme(typeof(TreeView));
            tvTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<TreeView>((parent, scope) =>
            {
                var presenter = new ItemsPresenter { Name = "PART_ItemsPresenter" };
                scope.Register("PART_ItemsPresenter", presenter);
                var sv = new ScrollViewer
                {
                    HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
                    VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                    Content = presenter,
                };
                return sv;
            })));
            Resources[typeof(TreeView)] = tvTheme;

            var tviTheme = new ControlTheme(typeof(TreeViewItem));
            tviTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<TreeViewItem>((parent, scope) =>
            {
                var header = new ContentPresenter
                {
                    Name = "PART_HeaderPresenter",
                    HorizontalAlignment = HorizontalAlignment.Left,
                };
                header[!ContentPresenter.ContentProperty] = parent[!HeaderedItemsControl.HeaderProperty];
                scope.Register("PART_HeaderPresenter", header);

                var headerBorder = new Border
                {
                    Name = "PART_Header",
                    HorizontalAlignment = HorizontalAlignment.Left,
                    Child = header,
                };
                scope.Register("PART_Header", headerBorder);

                var items = new ItemsPresenter { Name = "PART_ItemsPresenter" };
                items[!Visual.IsVisibleProperty] = parent[!TreeViewItem.IsExpandedProperty];
                scope.Register("PART_ItemsPresenter", items);

                return new StackPanel { Children = { headerBorder, items } };
            })));
            Resources[typeof(TreeViewItem)] = tviTheme;

            var pipsTheme = new ControlTheme(typeof(PipsPager));
            pipsTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<PipsPager>((parent, scope) =>
            {
                var prevBtn = new Button { Name = "PART_PreviousButton" };
                prevBtn[!StyledElement.ThemeProperty] = parent[!PipsPager.PreviousButtonThemeProperty];
                scope.Register("PART_PreviousButton", prevBtn);

                var list = new ListBox { Name = "PART_PipsPagerList" };
                scope.Register("PART_PipsPagerList", list);

                var nextBtn = new Button { Name = "PART_NextButton" };
                nextBtn[!StyledElement.ThemeProperty] = parent[!PipsPager.NextButtonThemeProperty];
                scope.Register("PART_NextButton", nextBtn);

                return new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Children = { prevBtn, list, nextBtn },
                };
            })));
            Resources[typeof(PipsPager)] = pipsTheme;

            var cpTheme = new ControlTheme(typeof(ContentPage));
            cpTheme.Setters.Add(new Setter(TemplatedControl.TemplateProperty, new FuncControlTemplate<ContentPage>((parent, scope) =>
            {
                var topBar = new ContentPresenter { Name = "PART_TopCommandBar" };
                topBar[!ContentPresenter.ContentProperty] = parent[!ContentPage.TopCommandBarProperty];
                scope.Register("PART_TopCommandBar", topBar);
                DockPanel.SetDock(topBar, Dock.Top);

                var bottomBar = new ContentPresenter { Name = "PART_BottomCommandBar" };
                bottomBar[!ContentPresenter.ContentProperty] = parent[!ContentPage.BottomCommandBarProperty];
                scope.Register("PART_BottomCommandBar", bottomBar);
                DockPanel.SetDock(bottomBar, Dock.Bottom);

                var content = new ContentPresenter { Name = "PART_ContentPresenter" };
                content[!ContentPresenter.ContentProperty] = parent[!ContentPage.ContentProperty];
                content[!ContentPresenter.ContentTemplateProperty] = parent[!ContentPage.ContentTemplateProperty];
                scope.Register("PART_ContentPresenter", content);

                var dock = new DockPanel
                {
                    Children = { topBar, bottomBar, content },
                };

                var bg = new Border { Child = dock };
                bg[!Border.BackgroundProperty] = parent[!TemplatedControl.BackgroundProperty];
                return bg;
            })));
            Resources[typeof(ContentPage)] = cpTheme;
        }
    }
}
