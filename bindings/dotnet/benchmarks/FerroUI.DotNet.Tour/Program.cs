using System;
using System.Collections.Generic;
using System.Linq;
using FerroUI;
using FerroUI.Animation;
using FerroUI.Controls;
using FerroUI.Controls.ApplicationLifetimes;
using FerroUI.Controls.Documents;
using FerroUI.Controls.Primitives;
using FerroUI.Controls.Shapes;
using FerroUI.Input;
using FerroUI.Layout;
using FerroUI.Media;
using FerroUI.Media.Imaging;
using FerroUI.Platform;
using FerroUI.Styling;
using FerroUI.Themes.Fluent;
using FerroUI.Themes.Simple;
using FerroUI.Threading;

namespace FerroUI.DotNet.Tour;

/// <summary>`Tour [simple]`: a window that goes from page to page, with frames in between, and closes itself. What the pages use of the native library is what a
/// recording says an application runs. A page that fails is told and left.</summary>
internal static class Program
{
    public static bool IsSimple { get; private set; }

    [STAThread]
    public static int Main(string[] args)
    {
        IsSimple = args.Contains("simple");
        return AppBuilder.Configure<App>().UsePlatformDetect().WithInterFont().StartWithClassicDesktopLifetime(args);
    }
}

internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(Program.IsSimple ? new SimpleTheme() : new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new TourWindow();
        base.OnFrameworkInitializationCompleted();
    }
}

internal sealed class TourWindow : Window
{
    private readonly IEnumerator<TimeSpan> _steps;

    public TourWindow()
    {
        (Title, Width, Height) = ("Tour", 1000, 700);
        _steps = Steps().GetEnumerator();
        Opened += (_, _) => Next();
    }

    private void Next()
    {
        TimeSpan pause;
        try { if (!_steps.MoveNext()) { Close(); return; } pause = _steps.Current; }
        catch (Exception error) { Console.WriteLine(error); Close(); return; }
        DispatcherTimer.RunOnce(Next, pause);
    }

    /// <summary>A page, and how long it is shown. An iterator that failed is over, so what a page makes is made here.</summary>
    private void Show(string name, Func<Control> make)
    {
        try { Content = make(); }
        catch (Exception error) { Console.WriteLine($"{name}: {error.GetType().Name}: {error.Message}"); }
    }

    private IEnumerable<TimeSpan> Steps()
    {
        TimeSpan frame = TimeSpan.FromMilliseconds(16), look = TimeSpan.FromMilliseconds(500);
        foreach (var make in Pages.Controls)
        {
            Show("controls", () => new ScrollViewer { Content = make() });
            yield return look;
        }
        var list = new ListBox { ItemsSource = Enumerable.Range(0, 5000).Select(static i => $"Item {i}, with a text that is as long as one of a list").ToArray() };
        Show("list", () => list);
        yield return look;
        for (int at = 0; at < 5000; at += at < 400 ? 7 : 230) { list.ScrollIntoView(at); list.SelectedIndex = at; yield return frame; }
        var box = new TextBox { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, FontSize = 16 };
        Show("text", () => box);
        box.Focus();
        yield return look;
        foreach (string word in Pages.Text.Split(' '))
        {
            box.RaiseEvent(new TextInputEventArgs { RoutedEvent = TextInputEvent, Source = box, Text = word + " " });
            yield return frame;
        }
        foreach (var key in new[] { Key.Left, Key.Left, Key.Up, Key.Home, Key.End, Key.Back, Key.Back, Key.Enter })
        {
            box.RaiseEvent(new KeyEventArgs { RoutedEvent = KeyDownEvent, Source = box, Key = key });
            yield return frame;
        }
        box.SelectAll();
        yield return look;
        Show("drawing", Pages.Drawing);
        yield return look;
        for (int turn = 0; turn < 60; turn++)
        {
            foreach (var one in ((Panel)Content!).Children) one.RenderTransform = new RotateTransform(turn * 3);
            yield return frame;
        }
        Show("animation", Pages.Moving);
        yield return look;
        foreach (var one in (Content as Panel)?.Children ?? []) { one.Opacity = .3; one.Width = 120; if (one is Border border) border.Background = Brushes.Orange; }
        yield return TimeSpan.FromSeconds(1.6);
        var flyout = new Button { Content = "Open", Flyout = new Flyout { Content = "A flyout" }, ContextMenu = new ContextMenu { Items = { new MenuItem { Header = "One" }, new MenuItem { Header = "Two" } } } };
        var choice = new ComboBox { ItemsSource = Enumerable.Range(0, 200).ToArray() };
        Show("popups", () => new StackPanel { Children = { flyout, choice } });
        yield return look;
        flyout.Flyout.ShowAt(flyout);
        yield return look;
        flyout.Flyout.Hide();
        flyout.ContextMenu.Open(flyout);
        yield return look;
        flyout.ContextMenu.Close();
        choice.IsDropDownOpen = true;
        yield return look;
        choice.IsDropDownOpen = false;
        Show("controls", () => new ScrollViewer { Content = Pages.Controls[0]() });
        RequestedThemeVariant = ThemeVariant.Dark;
        yield return look;
        RequestedThemeVariant = ThemeVariant.Light;
        for (int step = 0; step < 40; step++) { (Width, Height) = (1000 - step * 8, 700 - step * 6); yield return frame; }
        yield return look;
    }
}

internal static class Pages
{
    public const string Text = "The quick brown fox jumps over the lazy dog, and the text wraps where the line ends. Größe, naïve, Ελληνικά, Русский, עברית, العربية, 日本語 and 👍🏽 have fonts of their own.";
    private static readonly string[] s_items = ["One", "Two", "Three"];

    public static readonly Func<Control>[] Controls =
    [
        static () => Wrap(
            new Button { Content = "Button" }, new CheckBox { Content = "Check", IsChecked = true }, new RadioButton { Content = "Radio", IsChecked = true }, new ToggleSwitch { Content = "Switch", IsChecked = true },
            new Slider { Value = 40, TickFrequency = 10 }, new ProgressBar { Value = 40 }, new ProgressBar { IsIndeterminate = true }, new TextBox { Text = "Text" }, new ComboBox { ItemsSource = s_items, SelectedIndex = 0 },
            new AutoCompleteBox { ItemsSource = s_items }, new NumericUpDown { Value = 3 }, new Label { Content = "_Label" }, new HyperlinkButton { Content = "Link" }, new RepeatButton { Content = "Repeat" },
            new ToggleButton { Content = "Toggle", IsChecked = true }, new SplitButton { Content = "Split" }, new DropDownButton { Content = "Drop down" }, new ButtonSpinner { Content = "Spinner" }, new MaskedTextBox { Mask = "000-000" },
            new SelectableTextBlock { Text = "Selectable" }),
        static () => Wrap(
            new Calendar(), new CalendarDatePicker(), new DatePicker(), new TimePicker(), new Expander { Header = "Expander", Content = "Content", IsExpanded = true },
            new TabControl { Items = { new TabItem { Header = "Tab", Content = "Content" }, new TabItem { Header = "Other", Content = "Content" } } }, new TabStrip { ItemsSource = s_items },
            new TreeView { Items = { new TreeViewItem { Header = "Tree", IsExpanded = true, Items = { new TreeViewItem { Header = "Leaf" } } } } }, new ListBox { ItemsSource = s_items, SelectedIndex = 1 },
            new Menu { Items = { new MenuItem { Header = "Menu", Items = { new MenuItem { Header = "Item" }, new Separator() } } } }, new GroupBox { Header = "Group", Content = "Content" }, new Carousel { ItemsSource = s_items },
            new SplitView { Pane = new TextBlock { Text = "Pane" }, Content = "Content", IsPaneOpen = true }, new HeaderedContentControl { Header = "Header", Content = "Content" }, new PipsPager { NumberOfPages = 5 },
            new CommandBar { PrimaryCommands = { new CommandBarButton { Label = "Button" }, new CommandBarSeparator() } }, new TransitioningContentControl { Content = "Content" }),
        static () => Wrap(
            new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto,*"), RowDefinitions = new RowDefinitions("20,*"), Children = { new GridSplitter { [Grid.ColumnProperty] = 1 }, new TextBlock { Text = "Cell", [Grid.RowProperty] = 1 } } },
            new DockPanel { Children = { new TextBlock { Text = "Docked", [DockPanel.DockProperty] = Dock.Right }, new TextBlock { Text = "Filled" } } }, new UniformGrid { Children = { new TextBlock { Text = "Uniform" }, new TextBlock { Text = "Grid" } } },
            new RelativePanel { Children = { new TextBlock { Text = "Relative" } } }, new Canvas { Children = { new Rectangle { Width = 20, Height = 20, Fill = Brushes.Blue, [Canvas.LeftProperty] = 12d } } }, new Viewbox { Child = new TextBlock { Text = "Viewbox" } },
            new LayoutTransformControl { LayoutTransform = new RotateTransform(10), Child = new TextBlock { Text = "Turned" } }, new TextBlock { Text = Text, TextWrapping = TextWrapping.Wrap, TextTrimming = TextTrimming.CharacterEllipsis },
            new TextBlock { TextDecorations = TextDecorations.Underline, Inlines = [new Run("Run "), new Bold { Inlines = { new Run("bold") } }, new LineBreak(), new Italic { Inlines = { new Run("italic") } }] }),
    ];

    private static WrapPanel Wrap(params Control[] controls)
    {
        var panel = new WrapPanel();
        foreach (var control in controls) panel.Children.Add(new Border { Width = 230, Height = 150, Margin = new Thickness(4), Child = control });
        return panel;
    }

    public static Control Drawing()
    {
        var picture = new WriteableBitmap(new PixelSize(64, 64), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul);
        GradientStops stops = [new GradientStop(Colors.Red, 0), new GradientStop(Colors.Gold, .5), new GradientStop(Colors.Blue, 1)];
        Control[] all =
        [
            new Rectangle { Fill = new LinearGradientBrush { GradientStops = stops } },
            new Ellipse { Fill = new RadialGradientBrush { GradientStops = stops }, Stroke = Brushes.Black, StrokeThickness = 3 },
            new Rectangle { Fill = new ConicGradientBrush { GradientStops = stops }, RadiusX = 12, RadiusY = 12 },
            new Path { Data = Geometry.Parse("M0,0 C40,0 80,40 80,80 A20,20 0 0 1 40,80 L20,60 Q0,40 0,0 Z"), Fill = Brushes.Teal, Stroke = Brushes.Black, StrokeDashArray = [2, 2] },
            new Border { Background = Brushes.White, CornerRadius = new CornerRadius(12), BorderBrush = Brushes.Gray, BorderThickness = new Thickness(2), BoxShadow = BoxShadows.Parse("0 4 16 2 #80000000, inset 0 0 6 0 #40000000") },
            new Border { Background = Brushes.Green, Effect = new BlurEffect { Radius = 8 } },
            new Border { Background = Brushes.Green, Effect = new DropShadowEffect { BlurRadius = 8, OffsetX = 4, OffsetY = 4 } },
            new Image { Source = picture, Stretch = Stretch.Fill },
            new Border { Background = new ImageBrush(picture) { TileMode = TileMode.Tile, DestinationRect = new RelativeRect(0, 0, 16, 16, RelativeUnit.Absolute) }, Opacity = .7 },
            new Border { Background = new VisualBrush(new TextBlock { Text = "Brush" }) },
            new Border { Background = Brushes.Purple, OpacityMask = new LinearGradientBrush { GradientStops = [new GradientStop(Colors.Black, 0), new GradientStop(Colors.Transparent, 1)] } },
            new Border { ClipToBounds = true, CornerRadius = new CornerRadius(30), Child = new Rectangle { Fill = Brushes.Red } },
            new Border { Background = Brushes.Navy, Clip = new EllipseGeometry(new Rect(0, 0, 90, 60)) },
            new Border { Child = new TextBlock { Text = "Large", FontSize = 40, FontWeight = FontWeight.Bold, Foreground = new LinearGradientBrush { GradientStops = stops } } },
        ];
        var panel = new WrapPanel();
        foreach (var one in all) { (one.Width, one.Height, one.Margin) = (140, 100, new Thickness(12)); panel.Children.Add(one); }
        return panel;
    }

    public static Control Moving()
    {
        var panel = new WrapPanel();
        for (int i = 0; i < 24; i++)
            panel.Children.Add(new Border
            {
                Width = 60, Height = 60, Margin = new Thickness(6), Background = Brushes.SteelBlue, HorizontalAlignment = HorizontalAlignment.Left,
                Transitions = [new DoubleTransition { Property = Visual.OpacityProperty, Duration = TimeSpan.FromSeconds(1) }, new DoubleTransition { Property = Layoutable.WidthProperty, Duration = TimeSpan.FromSeconds(1) },
                    new BrushTransition { Property = Border.BackgroundProperty, Duration = TimeSpan.FromSeconds(1) }],
            });
        var turned = new Border { Width = 60, Height = 60, Background = Brushes.Crimson, RenderTransform = new RotateTransform() };
        panel.Children.Add(turned);
        var turn = new FerroUI.Animation.Animation { Duration = TimeSpan.FromSeconds(1), IterationCount = new IterationCount(2), Children =
        {
            new KeyFrame { Cue = new Cue(0), Setters = { new Setter(RotateTransform.AngleProperty, 0d), new Setter(Visual.OpacityProperty, 1d) } },
            new KeyFrame { Cue = new Cue(1), Setters = { new Setter(RotateTransform.AngleProperty, 360d), new Setter(Visual.OpacityProperty, .2) } },
        } };
        _ = turn.RunAsync(turned);
        return panel;
    }
}
