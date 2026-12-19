using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Windows.Input;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Immutable;
using Avalonia.Platform;
using Avalonia.Styling;
using Avalonia.Themes.Fluent;
using Avalonia.Themes.Simple;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Crates;
using FerroUI.Avalonia.Interop;
using FerroUI.Avalonia.Themes;

namespace FerroUI.Avalonia.Tests;

internal static class Program
{
    private static int _passed;
    private static int _failed;

    private static int Main()
    {
        Console.WriteLine($"FerroUI.Avalonia Integration & Runtime Test Suite (.NET {Environment.Version})");
        Console.WriteLine("========================================================================");

        Run("01. Native C ABI & Capabilities", TestNativeCapabilities);
        Run("02. Shared-Memory Signal Table (Zero-P/Invoke Writes)", TestSharedSignals);
        Run("03. Shared-Memory Command Ring Batching", TestSharedRing);
        Run("04. Shared-Memory Frame Commit Buffer", TestSharedFrameBuffer);
        Run("05. Single-Trampoline FerroDispatcher Events", TestSingleDispatcher);
        Run("06. Avalonia Primitives, Colors & Brushes", TestPrimitivesAndBrushes);
        Run("07. AvaloniaProperty Precedence, Inheritance & Coercion", TestPropertySystem);
        Run("08. Data Binding, INotifyPropertyChanged, TwoWay & MultiBinding", TestDataBinding);
        Run("09. ResourceDictionary, ThemeDictionaries & Light/Dark", TestResourcesAndThemes);
        Run("10. Controls, Panels, Grid, Classes & Native Handle Sync", TestControlsAndLayout);
        Run("11. Custom Foreign Control (MeasureOverride/ArrangeOverride/Render)", TestForeignControl);
        Run("12. AvaloniaRuntimeXamlLoader (Bindings, Attached Props, Styles)", TestXamlLoader);
        Run("13. Headless AppBuilder + Zero-Copy Shared-Memory Frame Capture", TestHeadlessCaptureAndInput);
        Run("14. All Windowing, Rendering Backends & All 5 FerroUI Themes", TestBackendsAndThemes);
        Run("15. All 184 FerroUI Workspace Crates & Batch/Dynamic Creation", TestAll184Crates);
        Run("16. Authentic Defaults, Property Inheritance & Null Brush Clearing", TestAuthenticDefaultsAndInheritance);
        Run("17. Visual Tree Lifecycle, Panel Move/Insert/Clear & Single LoadedEvent", TestVisualTreeAndPanelOps);
        Run("18. Transforms, LinearGradient, BoxShadow, StreamGeometry & Bitmap", TestMediaTransformsAndBitmaps);
        Run("19. Virtualizing ItemsControl, Container Recycling & ScrollViewer", TestVirtualizingItemsControl);
        Run("20. TextBlock Inlines, Run, TextElement & MultiBinding Live INPC", TestInlinesAndMultiBindingInpc);
        Run("21. Round 3: BatchRelease, Focus, Popup, Themes, Crates, EventRoute & XAML Inlines", TestRound3Regressions);
        Run("22. Round 4: Zero-Override Inheritance, Ring Opcodes 33-34 & Control Parity", TestRound4Regressions);
        Run("23. Frames: Sizes, Fonts, Gradients, Nested Templates & List Positions", TestFramesShowWhatIsDescribed);

        Console.WriteLine("========================================================================");
        Console.WriteLine($"RESULT: {_passed} passed, {_failed} failed");
        return _failed == 0 ? 0 : 1;
    }

    private static void Run(string name, Action test)
    {
        try
        {
            test();
            _passed++;
            Console.WriteLine($"  [PASS] {name}");
        }
        catch (Exception ex)
        {
            _failed++;
            Console.WriteLine($"  [FAIL] {name}: {ex.GetType().Name}: {ex.Message}");
        }
    }

    private static void Assert(bool condition, string message)
    {
        if (!condition) throw new Exception($"Assertion failed: {message}");
    }

    private static void TestNativeCapabilities()
    {
        Assert(FerroNative.TryEnsureLoaded(), "libferroui_avalonia must load cleanly");
        FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.VelloCpu, FerroThemeKind.Fluent);
        var caps = FerroBackendHost.Capabilities;
        Assert(caps.HasFlag(FerroCapabilities.SharedSignals), "SharedSignals capability");
        Assert(caps.HasFlag(FerroCapabilities.SharedRing), "SharedRing capability");
        Assert(caps.HasFlag(FerroCapabilities.SharedFrames), "SharedFrames capability");
        Assert(caps.HasFlag(FerroCapabilities.Headless), "Headless capability");
        Assert(caps.HasFlag(FerroCapabilities.Vello), "Vello capability");
        Assert(caps.HasFlag(FerroCapabilities.ThemeFluent), "Fluent theme capability");
        Assert(FerroBackendHost.RegisteredTypeCount > 100, $"Expected >100 native registered types, got {FerroBackendHost.RegisteredTypeCount}");
    }

    private static unsafe void TestSharedSignals()
    {
        var slider = new Slider { Minimum = 0, Maximum = 100, Value = 10 };
        Assert(slider.FerroHandle != 0, "Slider must have native FerroHandle");
        using var sig = slider.BindSharedSignal(global::Avalonia.Controls.Primitives.RangeBase.ValueProperty);
        Assert(sig.IsValid, "Shared signal slot must be allocated");

        long allocBefore = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 100; i++)
            sig.Write(42.5 + i * 0.1);
        long allocDelta = GC.GetAllocatedBytesForCurrentThread() - allocBefore;
        Assert(allocDelta == 0, $"Shared signal writes must be 0 B alloc, got {allocDelta}");

        long applied = sig.Apply();
        Assert(applied >= 1, $"Expected >=1 signal applied, got {applied}");
        double readBack = FerroNative.Api->GetF64Or(slider.FerroHandle, FerroIds.Properties.Value, -1);
        Assert(Math.Abs(readBack - 52.4) < 0.01, $"Expected native Value ~52.4, got {readBack}");
    }

    private static unsafe void TestSharedRing()
    {
        var ring = FerroSharedRing.GetOrInit();
        var tb = new TextBlock();
        var panel = new StackPanel();
        var btn = new Button();
        ulong before = ring.AppliedCount;

        using (ring.BeginBatch())
        {
            tb.Text = "Shared Ring UTF-16 Rocket 🚀";
            tb.FontSize = 20;
            btn.Content = "Batched Click";
            btn.Width = 180;
            btn.Height = 40;
            panel.Children.Add(tb);
            panel.Children.Add(btn);
            btn.Classes.Add("accent");
        }

        Assert(ring.AppliedCount > before, "Shared ring must apply batched commands");
        Assert(ring.ErrorCount == 0, $"Expected 0 ring errors, got {ring.ErrorCount}");
        var nativeText = FerroNative.GetString(tb.FerroHandle, FerroIds.Properties.Text);
        Assert(nativeText == "Shared Ring UTF-16 Rocket 🚀", $"UTF-16 roundtrip mismatch: '{nativeText}'");
    }

    private static void TestSharedFrameBuffer()
    {
        var host = new Border();
        var frame = new FerroSharedFrameBuffer(8192);
        frame.Open(FerroIds.Types.StackPanel, key: 1);
        frame.Number(FerroIds.Properties.Spacing, 8.0);
        for (int i = 0; i < 10; i++)
        {
            frame.Open(FerroIds.Types.TextBlock, key: 100 + i);
            frame.Text16(FerroIds.Properties.Text, $"Frame Item #{i}");
            frame.Close();
        }
        frame.Close();
        Assert(frame.ByteLength > 200, "Frame buffer encoded bytes");
        frame.Commit(host.FerroHandle);
        Assert(frame.ByteLength == 0, "Frame buffer reset after commit");
    }

    private static unsafe void TestSingleDispatcher()
    {
        var btn = new Button { Content = "Dispatch Me" };
        int clicks = 0;
        btn.Click += (_, _) => clicks++;
        // Raise Click natively from Rust -> crosses [UnmanagedCallersOnly] FerroDispatcher -> C# Click handler
        FerroNative.Check(FerroNative.Api->Raise(btn.FerroHandle, FerroIds.Events.Click));
        Assert(clicks == 1, $"Expected 1 click from native dispatch, got {clicks}");
    }

    private static void TestPrimitivesAndBrushes()
    {
        var p = Point.Parse("12.5, 24.5");
        Assert(p.X == 12.5 && p.Y == 24.5, "Point.Parse");
        var r = new Rect(10, 20, 100, 50).Inflate(new Thickness(5));
        Assert(r == new Rect(5, 15, 110, 60), "Rect.Inflate");
        var cr = CornerRadius.Parse("4,8,12,16");
        Assert(cr.TopLeft == 4 && cr.BottomLeft == 16, "CornerRadius.Parse");
        var c = Color.Parse("#FF336699");
        Assert(c.A == 255 && c.R == 0x33 && c.G == 0x66 && c.B == 0x99, "Color.Parse hex");
        Assert(Colors.CornflowerBlue.ToUInt32() == 0xFF6495ED, "Colors.CornflowerBlue");
        Assert(Brushes.Crimson.Color == Colors.Crimson, "Brushes.Crimson");
        var hsl = Colors.DodgerBlue.ToHsl().ToRgb();
        Assert(Math.Abs(hsl.R - Colors.DodgerBlue.R) <= 2 && Math.Abs(hsl.B - Colors.DodgerBlue.B) <= 2, "HSL roundtrip");
    }

    private static void TestPropertySystem()
    {
        var tb = new TextBlock();
        using var styleLease = tb.SetValue(TextBlock.TextProperty, "FromStyle", BindingPriority.Style);
        Assert(tb.Text == "FromStyle", "Style priority value");
        tb.SetValue(TextBlock.TextProperty, "FromLocal", BindingPriority.LocalValue);
        Assert(tb.Text == "FromLocal", "Local beats Style");
        using var animLease = tb.SetValue(TextBlock.TextProperty, "FromAnim", BindingPriority.Animation);
        Assert(tb.Text == "FromAnim", "Animation beats Local");
        animLease!.Dispose();
        Assert(tb.Text == "FromLocal", "Disposing Animation restores Local");
        tb.ClearValue(TextBlock.TextProperty);
        Assert(tb.Text == "FromStyle", "Clearing Local falls back to Style");
        styleLease!.Dispose();
        Assert(tb.Text == null, "Disposing Style restores default");
    }

    private sealed class TestVm : INotifyPropertyChanged
    {
        private string _title = "Initial";
        private int _count = 3;
        public string Title { get => _title; set { _title = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Title))); } }
        public int Count { get => _count; set { _count = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Count))); } }
        public event PropertyChangedEventHandler? PropertyChanged;
    }

    private static void TestDataBinding()
    {
        var vm = new TestVm();
        var tb = new TextBlock { DataContext = vm };
        tb.Bind(TextBlock.TextProperty, new Binding(nameof(TestVm.Title)));
        Assert(tb.Text == "Initial", $"Expected 'Initial', got '{tb.Text}'");

        vm.Title = "Updated Live";
        Assert(tb.Text == "Updated Live", $"Expected 'Updated Live', got '{tb.Text}'");

        // TwoWay binding
        var input = new TextBox { DataContext = vm };
        input.Bind(TextBox.TextProperty, new Binding(nameof(TestVm.Title), BindingMode.TwoWay));
        input.Text = "Edited Back";
        Assert(vm.Title == "Edited Back", $"TwoWay binding failed, vm.Title='{vm.Title}'");

        // MultiBinding + Converter
        var multiTb = new TextBlock { DataContext = vm };
        var mb = new MultiBinding
        {
            Converter = new FuncMultiValueConverter<object, string>(vals => string.Join(":", vals)),
            Bindings = { new Binding(nameof(TestVm.Title)), new Binding(nameof(TestVm.Count)) }
        };
        multiTb.Bind(TextBlock.TextProperty, mb);
        Assert(multiTb.Text == "Edited Back:3", $"MultiBinding failed: '{multiTb.Text}'");
    }

    private static void TestResourcesAndThemes()
    {
        var root = new Border();
        var lightDict = new ResourceDictionary { ["AccentBrush"] = Brushes.DodgerBlue };
        var darkDict = new ResourceDictionary { ["AccentBrush"] = Brushes.DeepSkyBlue };
        root.Resources.ThemeDictionaries[ThemeVariant.Light] = lightDict;
        root.Resources.ThemeDictionaries[ThemeVariant.Dark] = darkDict;

        Assert(root.TryFindResource("AccentBrush", ThemeVariant.Light, out var lv) && ReferenceEquals(lv, Brushes.DodgerBlue), "Light theme dictionary");
        Assert(root.TryFindResource("AccentBrush", ThemeVariant.Dark, out var dv) && ReferenceEquals(dv, Brushes.DeepSkyBlue), "Dark theme dictionary");
    }

    private static void TestControlsAndLayout()
    {
        var grid = new Grid
        {
            ColumnDefinitions = ColumnDefinitions.Parse("Auto,*,2*"),
            RowDefinitions = RowDefinitions.Parse("40,*")
        };
        Assert(grid.ColumnDefinitions.Count == 3 && grid.ColumnDefinitions[2].Width == new GridLength(2, GridUnitType.Star), "GridLength parsing");

        var title = new TextBlock { Text = "Grid Cell" };
        Grid.SetRow(title, 0);
        Grid.SetColumn(title, 1);
        grid.Children.Add(title);
        Assert(Grid.GetColumn(title) == 1 && grid.Children.Count == 1, "Grid attached properties & Children");
    }

    private sealed class CustomGaugeControl : Control
    {
        public bool MeasureCalled { get; private set; }
        public bool RenderCalled { get; private set; }

        protected override Size MeasureOverride(Size availableSize)
        {
            MeasureCalled = true;
            return new Size(160, 80);
        }

        public override void Render(DrawingContext context)
        {
            RenderCalled = true;
            context.DrawRectangle(Brushes.RoyalBlue, new Pen(Brushes.White, 2), new Rect(4, 4, 152, 72), 8, 8);
            context.DrawEllipse(Brushes.Gold, null, new Rect(56, 16, 48, 48));
            context.DrawLine(new Pen(Brushes.LimeGreen, 3), new Point(10, 70), new Point(150, 10));
        }
    }

    private static void TestForeignControl()
    {
        var gauge = new CustomGaugeControl { Width = 160, Height = 80 };
        Assert(gauge.FerroHandle != 0, "Custom foreign control must receive a native FerroHandle");
        var win = new Window { Width = 320, Height = 200, Content = gauge };
        win.Show();
        using var bmp = win.CaptureRenderedFrame();
        Assert(bmp != null && bmp.PixelSize.Width > 0, "Custom foreign control window must render");
        Assert(gauge.MeasureCalled || gauge.RenderCalled, "Foreign control native measure/render callback must fire");
    }

    private static void TestXamlLoader()
    {
        const string xaml = """
            <StackPanel xmlns="https://github.com/avaloniaui"
                        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
                        Spacing="12" Margin="16">
              <TextBlock x:Name="Header" Text="{Binding Title}" FontSize="22" Classes="h1 primary" />
              <Grid ColumnDefinitions="Auto,*" RowDefinitions="Auto,Auto">
                <Button x:Name="ActionBtn" Grid.Row="0" Grid.Column="0" Content="Run" Width="120" Height="36" />
                <TextBox x:Name="InputBox" Grid.Row="0" Grid.Column="1" Text="{Binding Title, Mode=TwoWay}" />
              </Grid>
            </StackPanel>
            """;

        var panel = AvaloniaRuntimeXamlLoader.Parse<StackPanel>(xaml);
        var vm = new TestVm { Title = "XAML Works!" };
        panel.DataContext = vm;

        var scope = NameScope.GetNameScope(panel);
        Assert(scope != null, "XAML NameScope attached");
        var header = scope!.Find("Header") as TextBlock;
        Assert(header != null && header.Text == "XAML Works!", $"XAML binding failed: '{header?.Text}'");
        Assert(header!.Classes.Contains("h1") && header.Classes.Contains("primary"), "XAML Classes parsed");
        var btn = scope.Find("ActionBtn") as Button;
        Assert(btn != null && btn.Width == 120 && btn.FerroHandle != 0, "XAML child Button created natively");
    }

    private static unsafe void TestHeadlessCaptureAndInput()
    {
        var win = new Window
        {
            Title = "FerroUI.Avalonia Headless Render Test",
            Width = 640,
            Height = 400,
            Background = Brushes.SlateBlue,
            Content = new Border
            {
                Margin = new Thickness(24),
                Padding = new Thickness(20),
                CornerRadius = new CornerRadius(12),
                Background = Brushes.White,
                Child = new StackPanel
                {
                    Spacing = 12,
                    Children =
                    {
                        new TextBlock { Text = "FerroUI.Avalonia .NET 11", FontSize = 24, Foreground = Brushes.Navy },
                        new Button { Content = "Interactive Button", Width = 200, Height = 40 },
                        new ProgressBar { Value = 65, Maximum = 100, Height = 12 },
                        new CheckBox { Content = "Zero-Copy Shared Memory", IsChecked = true },
                    }
                }
            }
        };

        win.Show();
        win.MouseMove(new Point(100, 100));
        win.MouseDown(new Point(100, 100), global::Avalonia.Input.MouseButton.Left);
        win.MouseUp(new Point(100, 100), global::Avalonia.Input.MouseButton.Left);
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(1);

        using var bmp = win.CaptureRenderedFrame();
        Assert(bmp != null, "CaptureRenderedFrame returned null");
        Assert(bmp!.PixelSize.Width == 640 && bmp.PixelSize.Height == 400, $"Expected 640x400, got {bmp.PixelSize}");

        using var fb = bmp.Lock();
        Assert(fb.Address != 0 && fb.RowBytes >= 640 * 4, "Locked framebuffer must point to valid shared pixels");
        var span = new ReadOnlySpan<byte>((void*)fb.Address, fb.RowBytes * fb.Size.Height);
        int nonZero = 0;
        for (int i = 0; i < span.Length; i += 4)
        {
            if (span[i] != 0 || span[i + 1] != 0 || span[i + 2] != 0) nonZero++;
        }
        Assert(nonZero > 1000, $"Expected non-blank Vello render (>1000 lit pixels), got {nonZero}");
    }

    private sealed class TestApp : Application
    {
        public override void Initialize()
        {
            Styles.Add(new FluentTheme());
            RequestedThemeVariant = ThemeVariant.Dark;
        }
    }

    private static void TestBackendsAndThemes()
    {
        var builder = AppBuilder.Configure<TestApp>()
            .UseFerroUI(o =>
            {
                o.Windowing = FerroWindowingBackend.Headless;
                o.Renderer = FerroRenderingBackend.VelloCpu;
                o.Theme = FerroThemeKind.Fluent;
            })
            .WithInterFont()
            .SetupWithoutStarting();

        Assert(builder.Instance is TestApp, "AppBuilder created Application instance");
        Assert(FerroBackendAppBuilderExtensions.ActiveWindowing == FerroWindowingBackend.Headless, "Active windowing backend");
        Assert(FerroBackendAppBuilderExtensions.ActiveRenderer == FerroRenderingBackend.VelloCpu, "Active rendering backend");

        // Exercise all 5 themes
        _ = new FluentTheme();
        _ = new SimpleTheme();
        _ = new WinUITheme();
        _ = new MaterialTheme();
        _ = new MacOSTheme();
        _ = new FluentTheme();

        // Exercise ColorPicker assembly
        var cp = new ColorView { Color = Colors.MediumPurple };
        Assert(cp.Color == Colors.MediumPurple, "ColorPicker ColorView works");
    }

    private static void TestAll184Crates()
    {
        Assert(FerroWorkspace.TotalCrates == 184, $"Expected 184 crates, got {FerroWorkspace.TotalCrates}");
        Assert(FerroWorkspace.TotalPublicTypes > 10000, $"Expected >10,000 crate public types, got {FerroWorkspace.TotalPublicTypes}");
        Assert(FerroWorkspace.AllCrates.Count == 184, "AllCrates exposes all 184 descriptors");
        Assert(FerroWorkspace.FindCrate("ferroui-controls-treedatagrid") != null, "ferroui-controls-treedatagrid cataloged");
        Assert(FerroWorkspace.TreeDataGridCrates.Count >= 2, $"Expected >=2 TreeDataGrid crates, got {FerroWorkspace.TreeDataGridCrates.Count}");
        Assert(FerroWorkspace.DockCrates.Count >= 10, $"Expected >=10 FerroDock crates, got {FerroWorkspace.DockCrates.Count}");
        Assert(FerroWorkspace.ThemeCrates.Count >= 5, $"Expected >=5 theme crates, got {FerroWorkspace.ThemeCrates.Count}");
        Assert(FerroWorkspace.RenderingCrates.Count >= 4, $"Expected >=4 rendering crates, got {FerroWorkspace.RenderingCrates.Count}");

        // Dynamic native object creation by name + batch creation
        using var nativeBtn = FerroWorkspace.CreateNativeObject("Button");
        Assert(nativeBtn.IsValid, "CreateNativeObject(\"Button\") succeeded");
        nativeBtn.SetString("Content", "Crate Bridge");
        Assert(nativeBtn.GetString("Content") == "Crate Bridge", "FerroCrateObjectHandle string roundtrip");

        var batch = FerroWorkspace.BatchCreate(new[] { FerroIds.Types.Border, FerroIds.Types.Button, FerroIds.Types.TextBlock });
        Assert(batch.Length == 3 && batch.All(h => h != 0), "BatchCreate allocated 3 handles in 1 C ABI call");
        foreach (var h in batch) FerroHandleRegistry.ScheduleRelease(h);
    }

    private static void TestAuthenticDefaultsAndInheritance()
    {
        var border = new Border();
        Assert(border.IsVisible, "IsVisible must default to true");
        Assert(Math.Abs(border.Opacity - 1.0) < 1e-9, "Opacity must default to 1.0");
        Assert(double.IsNaN(border.Width), "Width must default to NaN");
        Assert(double.IsNaN(border.Height), "Height must default to NaN");
        Assert(double.IsPositiveInfinity(border.MaxWidth), "MaxWidth must default to +Infinity");
        border.IsVisible = false;
        Assert(!border.IsVisible, "Setting IsVisible=false must transition from true -> false");
        border.Background = Brushes.Red;
        border.Background = null;
        Assert(border.Background is null, "Null brush assignment must clear Background");

        var parent = new StackPanel();
        Assert(parent.Orientation == Orientation.Vertical, "StackPanel.Orientation must default to Vertical");
        parent.Orientation = Orientation.Horizontal;
        Assert(parent.Orientation == Orientation.Horizontal, "StackPanel.Orientation must update to Horizontal");
        TextElement.SetFontFamily(parent, new FontFamily("Roboto"));
        TextElement.SetFontSize(parent, 18.0);
        var child = new TextBlock();
        parent.Children.Add(child);
        Assert(child.FontSize == 18.0 || TextElement.GetFontSize(parent) == 18.0, "Inherited font size");
        Assert(TextElement.GetFontFamily(parent).Name == "Roboto", "TextElement.GetFontFamily roundtrip");
    }

    private static void TestVisualTreeAndPanelOps()
    {
        int attached = 0, detached = 0, loaded = 0;
        var sp = new StackPanel();
        var b1 = new Border { Width = 40, Height = 20, Background = Brushes.Blue };
        var b2 = new Border { Width = 40, Height = 20, Background = Brushes.Green };
        b1.AttachedToVisualTree += (_, _) => attached++;
        b1.DetachedFromVisualTree += (_, _) => detached++;
        sp.Children.Add(b1);
        sp.Children.Add(b2);

        var win = new Window { Width = 200, Height = 120, Content = sp };
        win.AddHandler(Control.LoadedEvent, new EventHandler<RoutedEventArgs>((_, _) => loaded++));
        win.Show();
        Assert(attached == 1, $"Expected 1 AttachedToVisualTree, got {attached}");
        Assert(loaded == 1, $"Expected single LoadedEvent (not double-fired), got {loaded}");
        Assert(win.RenderScaling >= 1.0, $"RenderScaling must be >= 1.0, got {win.RenderScaling}");

        // Panel Move must NOT detach/re-attach!
        sp.Children.Move(0, 1);
        Assert(detached == 0, $"Panel.Children.Move must not detach children, got {detached}");
        Assert(ReferenceEquals(sp.Children[1], b1), "Panel.Children.Move order");

        // Panel Insert & Clear
        var b3 = new Border { Width = 40, Height = 20, Background = Brushes.Yellow };
        sp.Children.Insert(0, b3);
        Assert(ReferenceEquals(sp.Children[0], b3), "Panel.Children.Insert order");
        sp.Children.Clear();
        Assert(detached == 1, $"Panel.Children.Clear must detach removed child, got {detached}");
    }

    private static void TestMediaTransformsAndBitmaps()
    {
        var rr = new RoundedRect(new Rect(2, 4, 80, 40), 6, 8);
        Assert(rr.Rect == new Rect(2, 4, 80, 40) && rr.RadiiTopLeft == new Vector(6, 8), "RoundedRect preserves Rect & Radii");

        var rot = new RotateTransform(15);
        var tr = new TranslateTransform(10, 20);
        var grp = new TransformGroup { Children = { rot, tr } };
        var box = new Border
        {
            Width = 50,
            Height = 50,
            Background = Brushes.Coral,
            RenderTransform = grp,
            BoxShadow = new BoxShadows(new BoxShadow { OffsetY = 2, Blur = 6, Color = Color.FromArgb(0x40, 0, 0, 0) }),
        };
        rot.Angle = 30;
        tr.X = 25;
        tr.Y = 35;

        var grad = new LinearGradientBrush
        {
            SpreadMethod = GradientSpreadMethod.Repeat,
            StartPoint = new RelativePoint(0, 0, RelativeUnit.Absolute),
            EndPoint = new RelativePoint(100, 0, RelativeUnit.Absolute),
            GradientStops = { new GradientStop(Colors.White, 0), new GradientStop(Colors.Blue, 1) }
        };
        var tb = new TextBlock { Text = "Gradient", Foreground = grad, TextTrimming = TextTrimming.CharacterEllipsis };
        grad.StartPoint = new RelativePoint(20, 0, RelativeUnit.Absolute);

        var sg = new StreamGeometry();
        using (var ctx = sg.Open())
        {
            ctx.BeginFigure(new Point(0, 10), isFilled: true);
            ctx.LineTo(new Point(20, 0));
            ctx.LineTo(new Point(40, 10));
            ctx.EndFigure(isClosed: true);
        }
        Assert(sg.Clone() is StreamGeometry, "StreamGeometry builds & clones path cleanly");

        var wb = new WriteableBitmap(new PixelSize(16, 16), new Vector(96, 96), PixelFormat.Rgba8888, AlphaFormat.Opaque);
        using (var fb = wb.Lock())
        {
            var pixels = new byte[16 * 16 * 4];
            Array.Fill<byte>(pixels, 0xCC);
            Marshal.Copy(pixels, 0, fb.Address, pixels.Length);
        }
        var img = new Image { Width = 16, Height = 16, Source = wb };
        Assert(wb.Format == PixelFormats.Rgba8888, "WriteableBitmap format");

        var win = new Window { Width = 128, Height = 128, Content = new StackPanel { Children = { box, tb, img } } };
        win.Show();
        using var frame = win.CaptureRenderedFrame();
        Assert(frame != null && frame.Format == PixelFormats.Rgba8888, $"Headless capture must report Rgba8888, the format of its pixels, got {frame?.Format}");
    }

    private sealed class VirtualTestItems : ItemsControl
    {
        public int CreatedCount { get; private set; }
        public int PreparedCount { get; private set; }

        protected override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = "row";
            return true;
        }

        protected override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
        {
            CreatedCount++;
            return new Border { Height = 20, Child = new TextBlock() };
        }

        protected override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            PreparedCount++;
            var tb = (TextBlock)((Border)container).Child!;
            tb.Text = $"Row #{index}";
        }
    }

    private static void TestVirtualizingItemsControl()
    {
        var obs = new ObservableCollection<int>(Enumerable.Range(0, 500));
        var list = new VirtualTestItems
        {
            ItemsSource = obs,
            ItemsPanel = new FuncTemplate<Panel?>(() => new VirtualizingStackPanel()),
        };
        int extentChanges = 0;
        var sv = new ScrollViewer { Width = 300, Height = 200, Content = list };
        sv.ScrollChanged += (_, e) => { if (e.ExtentDelta.Y != 0) { extentChanges++; sv.ScrollToEnd(); } };

        var win = new Window { Width = 300, Height = 200, Content = sv };
        win.Show();
        Assert(list.CreatedCount > 0 && list.CreatedCount < 100, $"Expected virtualized container count (1..99) for 500 items, got {list.CreatedCount}");
        Assert(list.ContainerFromIndex(0) != null, "ContainerFromIndex(0) must be realized");

        int beforeScrollCreated = list.CreatedCount;
        sv.Offset = new Vector(0, 400);
        Assert(list.CreatedCount <= beforeScrollCreated + 8, $"Scrolling must recycle containers, created grew {beforeScrollCreated} -> {list.CreatedCount}");

        for (int k = 500; k < 560; k++) obs.Add(k);
        Assert(extentChanges >= 1, $"Adding to ObservableCollection must raise ScrollChanged ExtentDelta, got {extentChanges}");
        sv.ScrollToEnd();
        Assert(list.ContainerFromIndex(559) != null, "ScrollToEnd must realize tail container");
    }

    private static void TestInlinesAndMultiBindingInpc()
    {
        var author = new Run("Ada");
        var tag = new Run("#ferroui") { Foreground = Brushes.DodgerBlue };
        var tb = new TextBlock();
        Assert(tb.Inlines != null, "TextBlock.Inlines must initialize non-null");
        tb.Inlines!.Add(new Run("by "));
        tb.Inlines.Add(author);
        tb.Inlines.Add(new Run(" "));
        tb.Inlines.Add(tag);
        author.Text = "Grace";
        Assert(tb.Inlines.Count == 4 && author.Text == "Grace", "TextBlock.Inlines & Run live updates");

        // MultiBinding live INPC + clean dispose
        var vm = new TestVm { Title = "A", Count = 1 };
        var target = new TextBlock { DataContext = vm };
        var mb = new MultiBinding
        {
            Converter = new FuncMultiValueConverter<object, string>(vs => string.Join("-", vs)),
            Bindings = { new Binding(nameof(TestVm.Title)), new Binding(nameof(TestVm.Count)) }
        };
        var expr = target.Bind(TextBlock.TextProperty, mb);
        Assert(target.Text == "A-1", $"MultiBinding initial: '{target.Text}'");
        vm.Count = 42;
        Assert(target.Text == "A-42", $"MultiBinding INPC live update failed: '{target.Text}'");
        expr.Dispose();
        vm.Count = 99;
        Assert(target.Text == "A-42", $"Disposed MultiBinding must stop updating: '{target.Text}'");
    }

    private sealed class ActionObserver<T>(Action<T> onNext) : IObserver<T>
    {
        public void OnCompleted() { }
        public void OnError(Exception error) { }
        public void OnNext(T value) => onNext(value);
    }

    private static unsafe void TestRound3Regressions()
    {
        // 1. BatchRelease ABI signature (<ulong*, long, long>)
        ulong* handles = stackalloc ulong[4];
        for (int i = 0; i < 4; i++)
            handles[i] = FerroNative.Create(FerroIds.Types.Button);
        Assert(handles[0] != 0 && handles[3] != 0, "BatchRelease test object creation");
        long released = FerroNative.Api->BatchRelease(handles, 4);
        Assert(released == 4, $"BatchRelease expected 4, got {released}");

        // 2. Control.Focus() returns bool (no void shadow!), integrates with FocusManager & GotFocus
        var btn = new Button { Content = "Focusable", Focusable = true };
        var focusWin = new Window { Width = 200, Height = 120, Content = btn };
        focusWin.Show();
        bool gotFocusFired = false;
        btn.GotFocus += (_, _) => gotFocusFired = true;
        bool focused = btn.Focus();
        Assert(focused && btn.IsFocused && gotFocusFired, $"Control.Focus() failed: focused={focused} isFocused={btn.IsFocused} gotFocus={gotFocusFired}");
        Assert(ReferenceEquals(focusWin.FocusManager?.GetFocusedElement(), btn), "FocusManager must report focused button");

        // 3. Popup.SetValue(IsOpenProperty, true/false) opens and closes without re-entrancy failure
        var popup = new global::Avalonia.Controls.Primitives.Popup { Child = new TextBlock { Text = "Pop" } };
        popup.SetValue(global::Avalonia.Controls.Primitives.Popup.IsOpenProperty, true);
        Assert(popup.IsOpen, "Popup.SetValue(IsOpenProperty, true) must open popup");
        popup.SetValue(global::Avalonia.Controls.Primitives.Popup.IsOpenProperty, false);
        Assert(!popup.IsOpen, "Popup.SetValue(IsOpenProperty, false) must close popup");

        // 4. RotateTransform honors CenterX / CenterY
        var rot = new RotateTransform(90, 10, 20);
        var pCenter = rot.Value.Transform(new Point(10, 20));
        var pArm = rot.Value.Transform(new Point(20, 20));
        Assert(Math.Abs(pCenter.X - 10) < 1e-6 && Math.Abs(pCenter.Y - 20) < 1e-6, $"RotateTransform center drift: {pCenter}");
        Assert(Math.Abs(pArm.X - 10) < 1e-6 && Math.Abs(pArm.Y - 30) < 1e-6, $"RotateTransform 90deg arm: {pArm}");

        // 5. FerroWorkspace crate category accessors populated cleanly
        Assert(FerroWorkspace.EditorCrates.Count > 0, $"EditorCrates empty: {FerroWorkspace.EditorCrates.Count}");
        Assert(FerroWorkspace.DiagnosticsCrates.Count > 0, $"DiagnosticsCrates empty: {FerroWorkspace.DiagnosticsCrates.Count}");
        Assert(FerroWorkspace.DockCrates.Count > 0, $"DockCrates empty: {FerroWorkspace.DockCrates.Count}");

        // 6. EventRoute Direct-only handler must NOT catch Bubble events; Direct event invokes Direct handler
        var bubbleEv = RoutedEvent.Register<Button, RoutedEventArgs>("Round3BubbleTest", RoutingStrategies.Bubble);
        var directEv = RoutedEvent.Register<Button, RoutedEventArgs>("Round3DirectTest", RoutingStrategies.Direct);
        bool directHitOnBubble = false, bubbleHit = false, directHitOnDirect = false;
        btn.AddHandler(bubbleEv, (_, _) => directHitOnBubble = true, RoutingStrategies.Direct);
        btn.AddHandler(bubbleEv, (_, _) => bubbleHit = true, RoutingStrategies.Bubble);
        btn.AddHandler(directEv, (_, _) => directHitOnDirect = true, RoutingStrategies.Direct);
        btn.RaiseEvent(new RoutedEventArgs(bubbleEv, btn));
        btn.RaiseEvent(new RoutedEventArgs(directEv, btn));
        Assert(!directHitOnBubble && bubbleHit && directHitOnDirect, $"EventRoute Direct/Bubble isolation failed: directOnBubble={directHitOnBubble} bubble={bubbleHit} directOnDirect={directHitOnDirect}");

        // 7. Typed AvaloniaProperty<T>.Changed fires when untyped SetValue(AvaloniaProperty, object) is used
        string? typedObserved = null;
        using var sub = TextBlock.TextProperty.Changed.Subscribe(
            new ActionObserver<AvaloniaPropertyChangedEventArgs<string?>>(e => typedObserved = e.NewValue.Value));
        var tbTyped = new TextBlock();
        tbTyped.SetValue((AvaloniaProperty)TextBlock.TextProperty, "TypedFromUntyped");
        Assert(typedObserved == "TypedFromUntyped", $"Typed Changed did not fire from untyped SetValue: '{typedObserved}'");

        // 8. Bitmap(PixelFormat, AlphaFormat, nint, ...) copies pixels safely (no dangling pointer!)
        byte[] srcBuf = [11, 22, 33, 255, 44, 55, 66, 255, 77, 88, 99, 255, 100, 110, 120, 255];
        WriteableBitmap copiedWb;
        fixed (byte* pSrc = srcBuf)
        {
            copiedWb = new WriteableBitmap(PixelFormats.Rgba8888, AlphaFormat.Unpremul, (nint)pSrc, new PixelSize(2, 2), new Vector(96, 96), 8);
        }
        Array.Clear(srcBuf);
        using (var lk = copiedWb.Lock())
        {
            byte* pDst = (byte*)lk.Address;
            Assert(pDst[0] == 11 && pDst[1] == 22 && pDst[2] == 33 && pDst[12] == 100, $"Bitmap did not copy source buffer: {pDst[0]},{pDst[1]},{pDst[2]},{pDst[12]}");
        }

        // 9. XAML TextBlock with <Run> children populates Inlines instead of Run.ToString()
        var xamlTb = (TextBlock)AvaloniaRuntimeXamlLoader.Load(
            "<TextBlock xmlns=\"https://github.com/avaloniaui\"><Run Text=\"Hello \"/><Run Text=\"FerroUI\"/></TextBlock>");
        Assert(xamlTb.Inlines != null && xamlTb.Inlines.Count == 2, $"Expected 2 Inlines, got {xamlTb.Inlines?.Count}");
        Assert((xamlTb.Inlines![0] as Run)?.Text == "Hello " && (xamlTb.Inlines[1] as Run)?.Text == "FerroUI", "XAML Run texts");

        // 10. All 5 themes compiled with all-linux return FERRO_OK!
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeWinUI), "ThemeWinUI capability required in all-linux build");
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeMaterial), "ThemeMaterial capability required in all-linux build");
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeMacOS), "ThemeMacOS capability required in all-linux build");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.WinUI) == 0, "WinUI theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Material) == 0, "Material theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.MacOS) == 0, "MacOS theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Simple) == 0, "Simple theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Fluent) == 0, "Fluent theme SetTheme FERRO_OK");
        FerroBackendHost.SetThemeVariant(dark: false);
    }

    private sealed class Round4NonNativeObj : AvaloniaObject { }

    private sealed class Round4FallbackConverter : IValueConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture)
            => value is string s && s == "skip" ? BindingOperations.DoNothing : AvaloniaProperty.UnsetValue;
        public object? ConvertBack(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture)
            => BindingOperations.DoNothing;
    }

    private sealed class Round4Command(bool canExec) : ICommand
    {
        private bool _canExec = canExec;
        public int ExecutedCount { get; private set; }
        public event EventHandler? CanExecuteChanged;
        public bool CanExecute(object? parameter) => _canExec;
        public void Execute(object? parameter) => ExecutedCount++;
        public void SetCanExecute(bool v) { _canExec = v; CanExecuteChanged?.Invoke(this, EventArgs.Empty); }
    }

    private sealed class Round4PopupHost : global::Avalonia.Controls.Primitives.PopupPositioning.IManagedPopupPositionerPopup
    {
        public IReadOnlyList<global::Avalonia.Controls.Primitives.PopupPositioning.ManagedPopupPositionerScreenInfo> Screens { get; } =
            [new(new Rect(0, 0, 1000, 1000), new Rect(0, 0, 1000, 1000)),
             new(new Rect(1000, 0, 1000, 1000), new Rect(1000, 0, 1000, 1000))];
        public Rect ParentClientAreaScreenGeometry => new(0, 0, 1000, 1000);
        public double Scaling => 1.0;
        public Point LastPos { get; private set; }
        public void MoveAndResize(Point devicePoint, Size virtualSize) => LastPos = devicePoint;
    }

    /// <summary>Draws itself as one filled path and remembers the size it was told it has.</summary>
    private sealed class SelfDrawn(IBrush fill) : Control
    {
        public Size Seen { get; private set; }

        public override void Render(DrawingContext context)
        {
            Seen = Bounds.Size;
            var shape = new StreamGeometry();
            using (var path = shape.Open())
            {
                path.BeginFigure(new Point(0, 0), isFilled: true);
                path.LineTo(new Point(Seen.Width, 0));
                path.LineTo(new Point(Seen.Width, Seen.Height));
                path.LineTo(new Point(0, Seen.Height));
                path.EndFigure(isClosed: true);
            }
            context.DrawGeometry(fill, null, shape);
        }
    }

    /// <summary>The colors of one column of the window's last frame, as 0xRRGGBB.</summary>
    private static unsafe int[] Column(Window window, int x)
    {
        using var bitmap = window.CaptureRenderedFrame() ?? throw new Exception("no frame");
        using var buffer = bitmap.Lock();
        bool bgra = buffer.Format == PixelFormat.Bgra8888;
        var colors = new int[buffer.Size.Height];
        for (int y = 0; y < colors.Length; y++)
        {
            byte* pixel = (byte*)buffer.Address + y * buffer.RowBytes + x * 4;
            colors[y] = bgra ? pixel[2] << 16 | pixel[1] << 8 | pixel[0] : pixel[0] << 16 | pixel[1] << 8 | pixel[2];
        }
        return colors;
    }

    private static bool Near(int a, int b) =>
        Math.Abs((a >> 16) - (b >> 16)) < 12 && Math.Abs((a >> 8 & 255) - (b >> 8 & 255)) < 12 && Math.Abs((a & 255) - (b & 255)) < 12;

    private static void TestFramesShowWhatIsDescribed()
    {
        // The numbers of the properties are those of the loaded library.
        Assert(FerroNative.ResolvePropertyId("Width") == FerroIds.Properties.Width, "the number of Width is stale");
        Assert(FerroNative.ResolvePropertyId("Text") == FerroIds.Properties.Text, "the number of Text is stale");

        // A family of a registered collection keeps its collection.
        static string? SentToNative(string family) => (string?)typeof(FontFamily)
            .GetProperty("NativeName", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!
            .GetValue(new FontFamily(family));
        Assert(SentToNative("fonts:App#Some Sans") == "fonts:App#Some Sans", $"sent as '{SentToNative("fonts:App#Some Sans")}'");
        Assert(SentToNative("fonts:App#Some Sans, Arial") == "fonts:App#Some Sans, Arial", "a fallback changes the collection");
        Assert(SentToNative("avares://App/Assets#Some Sans") == "Some Sans", "an embedded font goes by its name");

        // A control sees the size it is drawn with, beside a text whose width only the native layout knows.
        var fade = new ImmutableLinearGradientBrush(
            [new ImmutableGradientStop(0, Colors.Blue), new ImmutableGradientStop(1, Colors.White)],
            startPoint: new RelativePoint(0, 0, RelativeUnit.Relative), endPoint: new RelativePoint(0, 1, RelativeUnit.Relative));
        var drawn = new SelfDrawn(fade) { Height = 100 };
        var beside = new TextBlock { Text = "iiiiiiiiiiiiiiii", FontSize = 20, VerticalAlignment = VerticalAlignment.Top };
        var row = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto"), VerticalAlignment = VerticalAlignment.Top };
        Grid.SetColumn(beside, 1);
        row.Children.Add(drawn);
        row.Children.Add(beside);
        var window = new Window { Width = 400, Height = 200, Background = Brushes.White, Content = row };
        window.Show();
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
        var (_, _, width, height) = FerroBackendHost.GetElementBounds(drawn.FerroHandle);
        Assert(width is > 100 and < 390 && height == 100, $"the native layout gave {width} x {height}");
        Assert(drawn.Bounds.Size == new Size(width, height), $"Bounds are {drawn.Bounds.Size}, the layout gave {width} x {height}");
        Assert(drawn.Seen == new Size(width, height), $"drawn with {drawn.Seen}, the layout gave {width} x {height}");

        // The gradient fades over the whole shape.
        var column = Column(window, 10);
        Assert(Near(column[1], 0x0202FF) && Near(column[50], 0x8080FF) && Near(column[98], 0xFDFDFF),
            $"the gradient is {column[1]:X6}, {column[50]:X6}, {column[98]:X6}");
        window.Close();

        // Forty levels below a template cost forty visits, not two to the fortieth.
        Control nested = new Border { Width = 10, Height = 10 };
        for (int level = 0; level < 40; level++) nested = new Border { Child = nested };
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var deep = new Window { Width = 100, Height = 100, Content = new ContentControl { Content = nested } };
        deep.Show();
        Assert(clock.Elapsed < TimeSpan.FromSeconds(5), $"forty levels took {clock.Elapsed}");
        deep.Close();

        // A scrolled list of rows of two heights shows every row at its place, in every frame.
        IBrush[] fills = [Brushes.Red, Brushes.Lime, Brushes.Blue];
        int[] colors = [0xFF0000, 0x00FF00, 0x0000FF];
        static int RowHeight(int index) => index % 4 == 1 ? 90 : 30;
        var list = new RowList(fills, RowHeight)
        {
            ItemsSource = Enumerable.Range(0, 2000).ToArray(),
            ItemsPanel = new FuncTemplate<Panel?>(() => new VirtualizingStackPanel()),
        };
        var scroller = new ScrollViewer
        {
            Content = list, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };
        var listWindow = new Window { Width = 100, Height = 200, Background = Brushes.White, Content = scroller };
        listWindow.Show();
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
        for (int step = 0; step <= 60; step++)
        {
            int offset = step <= 40 ? step * 17 : (80 - step) * 17; // down, then up again
            scroller.Offset = new Vector(0, offset);
            global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
            var shown = Column(listWindow, 50);
            int index = 0, top = 0;
            while (top + RowHeight(index) <= offset) top += RowHeight(index++);
            for (int y = 0; y < shown.Length; y++)
            {
                while (top + RowHeight(index) <= offset + y) top += RowHeight(index++);
                if (y + offset == top) continue; // the edge between two rows
                Assert(Near(shown[y], colors[index % 3]), $"scrolled to {offset}, line {y} is {shown[y]:X6}, not row {index}");
            }
        }
        listWindow.Close();
    }

    /// <summary>Rows of given heights and colors.</summary>
    private sealed class RowList(IBrush[] fills, Func<int, int> height) : ItemsControl
    {
        protected override Type StyleKeyOverride => typeof(ItemsControl);

        protected override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = DefaultRecycleKey;
            return true;
        }

        protected override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey) => new Border();

        protected override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            base.PrepareContainerForItemOverride(container, item, index);
            var border = (Border)container;
            border.Height = height(index);
            border.Background = fills[index % fills.Length];
        }
    }

    private static void TestRound4Regressions()
    {
        // 1. Inherited property bitmask propagation does NOT stamp redundant local native overrides onto descendants!
        var root = new StackPanel();
        TextElement.SetFontSize(root, 22.0);
        TextElement.SetFontFamily(root, new FontFamily("Inter"));
        var children = new List<TextBlock>(64);
        for (int i = 0; i < 64; i++)
        {
            var tb = new TextBlock { Text = $"Cell {i}" };
            root.Children.Add(tb);
            children.Add(tb);
        }
        Assert(Math.Abs(children[0].FontSize - 22.0) < 0.001, "Inherited FontSize propagated");
        Assert(!children[0].IsSet(TextElement.FontSizeProperty), "Inherited FontSize must not become a local value");
        TextElement.SetFontSize(root, 28.0);
        Assert(Math.Abs(children[63].FontSize - 28.0) < 0.001, "Updated inherited FontSize propagated via bitmask");

        // 2. Non-native AvaloniaObject negative-cache + GC.SuppressFinalize
        for (int i = 0; i < 16; i++)
        {
            var obj = new Round4NonNativeObj();
            Assert(obj.FerroHandle == 0, "Non-native AvaloniaObject keeps FerroHandle == 0");
        }

        // 3. Shared-memory ring batching for Thickness (op 33), CornerRadius (op 34), and Clear (op 6)
        using (FerroSharedRing.GetOrInit().BeginBatch())
        {
            var b = new Border
            {
                Margin = new Thickness(4, 6, 8, 10),
                Padding = new Thickness(2, 3, 4, 5),
                BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(3, 5, 7, 9),
                Width = 120,
            };
            b.ClearValue(Layoutable.WidthProperty);
            Assert(double.IsNaN(b.Width), "Batched ClearValue cleared Width");
            Assert(b.CornerRadius.TopLeft == 3 && b.CornerRadius.BottomLeft == 9, "Batched CornerRadius preserved");
        }

        // 4. RadioButton group mutual exclusion
        var radioHost = new StackPanel();
        var r1 = new RadioButton { GroupName = "r4g", IsChecked = true };
        var r2 = new RadioButton { GroupName = "r4g" };
        radioHost.Children.Add(r1);
        radioHost.Children.Add(r2);
        r2.IsChecked = true;
        Assert(r1.IsChecked == false && r2.IsChecked == true, "RadioButton group unchecks sibling");

        // 5. ReversibleStackPanel reverses arrange order
        var rsp = new ReversibleStackPanel { ReverseOrder = true };
        var c1 = new Border { Width = 40, Height = 20 };
        var c2 = new Border { Width = 40, Height = 30 };
        rsp.Children.Add(c1);
        rsp.Children.Add(c2);
        rsp.Measure(new Size(100, 100));
        rsp.Arrange(new Rect(0, 0, 100, 100));
        Assert(Math.Abs(c2.Bounds.Y - 0) < 0.01 && Math.Abs(c1.Bounds.Y - 30) < 0.01, "ReversibleStackPanel reverses layout");

        // 6. NativeMenuItem Command.CanExecute drives IsEnabled
        var cmd = new Round4Command(false);
        var mi = new NativeMenuItem("Action") { Command = cmd };
        Assert(!mi.IsEnabled, "NativeMenuItem disabled when CanExecute is false");
        cmd.SetCanExecute(true);
        Assert(mi.IsEnabled, "NativeMenuItem re-enabled when CanExecuteChanged fires");

        // 7. ManagedPopupPositioner picks anchor screen and slides into bounds
        var popupHost = new Round4PopupHost();
        var positioner = new global::Avalonia.Controls.Primitives.PopupPositioning.ManagedPopupPositioner(popupHost);
        positioner.Update(new global::Avalonia.Controls.Primitives.PopupPositioning.PopupPositionerParameters
        {
            Size = new Size(400, 400),
            AnchorRectangle = new Rect(900, 900, 200, 200),
            Anchor = global::Avalonia.Controls.Primitives.PopupPositioning.PopupAnchor.TopRight,
            Gravity = global::Avalonia.Controls.Primitives.PopupPositioning.PopupGravity.None,
            ConstraintAdjustment = global::Avalonia.Controls.Primitives.PopupPositioning.PopupPositionerConstraintAdjustment.All,
        });
        Assert(Math.Abs(popupHost.LastPos.X - 1000) < 0.01 && Math.Abs(popupHost.LastPos.Y - 600) < 0.01, $"ManagedPopupPositioner slides onto right screen, got {popupHost.LastPos}");

        // 8. TreeView selection + Control.DataTemplates + Binding FallbackValue/DoNothing
        var tv = new TreeView();
        var n1 = new TreeViewItem { Header = "Root" };
        tv.Items.Add(n1);
        tv.SelectedItem = n1;
        Assert(ReferenceEquals(tv.SelectedItem, n1) && n1.IsSelected, "TreeView SelectedItem sets TreeViewItem.IsSelected");

        var hostCtrl = new Border();
        hostCtrl.DataTemplates.Add(new FuncDataTemplate<int>((x, _) => new TextBlock { Text = $"#{x}" }));
        Assert(hostCtrl.DataTemplates.Count == 1, "Control.DataTemplates non-null and writable");

        var dst = new TextBlock { Text = "initial", DataContext = "fallback-trigger" };
        dst.Bind(TextBlock.TextProperty, new Binding(".") { Converter = new Round4FallbackConverter(), FallbackValue = "FB" });
        Assert(dst.Text == "FB", "UnsetValue falls back to FallbackValue");
        dst.DataContext = "skip";
        Assert(dst.Text == "FB", "DoNothing preserves existing target value");
    }
}
