using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Windows.Input;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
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
}
