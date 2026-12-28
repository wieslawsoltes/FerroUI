using System;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Shapes;
using Avalonia.Media;

/// <summary>A window with every control there is: what an application has at most.</summary>
internal sealed class MainWindow : Window
{
    private static readonly string[] s_items = ["One", "Two", "Three"];

    public MainWindow()
    {
        (Title, Width, Height) = ("Every control", 1000, 700);
        var controls = new WrapPanel();
        foreach (var control in Every()) controls.Children.Add(new Border { Width = 180, Height = 90, Margin = new Thickness(4), Child = control });
        Content = new ScrollViewer { Content = controls };
        App.CloseAfter(this, () => $"{controls.Children.Count(static child => child is Border { Child.IsMeasureValid: true })} of {controls.Children.Count} controls");
    }

    private static Control[] Every() =>
    [
        new AccessText { Text = "_Access" },
        new Arc { StartAngle = 0, SweepAngle = 90, Stroke = Brushes.Red },
        new AutoCompleteBox { ItemsSource = s_items },
        new Button { Content = "Button", Flyout = new Flyout { Content = "Flyout" } },
        new ButtonSpinner { Content = "Spinner" },
        new Calendar(),
        new CalendarDatePicker(),
        new Canvas { Children = { new Rectangle { Width = 20, Height = 20, Fill = Brushes.Blue } } },
        new Carousel { ItemsSource = s_items },
        new CheckBox { Content = "Check" },
        new ComboBox { ItemsSource = s_items, SelectedIndex = 0 },
        new CommandBar { PrimaryCommands = { new CommandBarButton { Label = "Button" }, new CommandBarSeparator(), new CommandBarToggleButton { Label = "Toggle" } } },
        new ContentControl { Content = "Content" },
        new DataValidationErrors { Content = "Errors" },
        new DatePicker(),
        new Decorator { Child = new TextBlock { Text = "Decorated" } },
        new DockPanel { Children = { new TextBlock { Text = "Docked" } } },
        new DropDownButton { Content = "Drop down", Flyout = new MenuFlyout { Items = { new MenuItem { Header = "Item" } } } },
        new Ellipse { Fill = Brushes.Green },
        new Expander { Header = "Expander", Content = "Content" },
        new ExperimentalAcrylicBorder { Child = new TextBlock { Text = "Acrylic" } },
        new FlexPanel { Children = { new TextBlock { Text = "Flex" } } },
        new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto,*"), Children = { new GridSplitter { [Grid.ColumnProperty] = 1 } } },
        new GroupBox { Header = "Group", Content = "Content" },
        new HeaderedContentControl { Header = "Header", Content = "Content" },
        new HyperlinkButton { Content = "Link" },
        new Image(),
        new ItemsControl { ItemsSource = s_items },
        new Label { Content = "_Label" },
        new LayoutTransformControl { LayoutTransform = new RotateTransform(10), Child = new TextBlock { Text = "Turned" } },
        new Line { EndPoint = new Point(40, 40), Stroke = Brushes.Black },
        new ListBox { ItemsSource = s_items },
        new MaskedTextBox { Mask = "000-000" },
        new Menu { Items = { new MenuItem { Header = "Menu", Items = { new MenuItem { Header = "Item" }, new Separator() } } } },
        new NativeMenuBar(),
        new NumericUpDown { Value = 3 },
        new Path { Data = Geometry.Parse("M0,0 L20,20 L0,20 Z"), Fill = Brushes.Red },
        new PathIcon { Data = Geometry.Parse("M0,0 L20,20 L0,20 Z") },
        new PipsPager { NumberOfPages = 5 },
        new Polygon { Points = [new Point(0, 0), new Point(20, 20), new Point(0, 20)], Fill = Brushes.Red },
        new Polyline { Points = [new Point(0, 0), new Point(20, 20)], Stroke = Brushes.Red },
        new ProgressBar { Value = 40 },
        new RadioButton { Content = "Radio" },
        new RefreshContainer { Content = new ScrollViewer { Content = new TextBlock { Text = "Pull" } } },
        new RelativePanel { Children = { new TextBlock { Text = "Relative" } } },
        new RepeatButton { Content = "Repeat" },
        new ScrollBar { Maximum = 10 },
        new Sector { StartAngle = 0, SweepAngle = 90, Fill = Brushes.Red },
        new SelectableTextBlock { Text = "Selectable" },
        new Slider { Value = 40, TickFrequency = 10 },
        new SplitButton { Content = "Split" },
        new SplitView { Pane = new TextBlock { Text = "Pane" }, Content = "Content" },
        new TabControl { Items = { new TabItem { Header = "Tab", Content = "Content" } } },
        new TabStrip { ItemsSource = s_items },
        new TextBlock { Inlines = [new Run("Run "), new Bold { Inlines = { new Run("bold") } }, new LineBreak(), new Underline { Inlines = { new Run("underlined") } }] },
        new TextBox { Text = "Text", ContextMenu = new ContextMenu { Items = { new MenuItem { Header = "Item" } } }, [ToolTip.TipProperty] = "Tip" },
        new ThemeVariantScope { Child = new TextBlock { Text = "Scope" } },
        new TimePicker(),
        new ToggleButton { Content = "Toggle" },
        new ToggleSplitButton { Content = "Toggle and split" },
        new ToggleSwitch { Content = "Switch" },
        new TransitioningContentControl { Content = "Content" },
        new TreeView { Items = { new TreeViewItem { Header = "Tree", Items = { new TreeViewItem { Header = "Leaf" } } } } },
        new UniformGrid { Children = { new TextBlock { Text = "Uniform" } } },
        new UserControl { Content = "Content" },
        new Viewbox { Child = new TextBlock { Text = "Viewbox" } },
        new CarouselPage(),
        new ContentPage { Header = "Page", Content = "Content" },
        new DrawerPage(),
        new NavigationPage(),
        new TabbedPage(),
    ];
}
