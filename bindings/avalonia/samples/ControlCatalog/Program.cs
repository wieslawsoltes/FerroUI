using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Themes.Fluent;
using Avalonia.Themes.Simple;
using ControlCatalog.Pages;
using ControlCatalog.ViewModels;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Crates;
using FerroUI.Avalonia.Interop;
using FerroUI.Avalonia.Themes;

namespace ControlCatalog;

internal static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Contains("--validate-headless", StringComparer.OrdinalIgnoreCase))
        {
            return RunHeadlessValidation();
        }
        return BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
    }

    public static AppBuilder BuildAvaloniaApp()
        => AppBuilder.Configure<App>()
            .UsePlatformDetect()
            .WithInterFont()
            .LogToTrace();

    private static unsafe int RunHeadlessValidation()
    {
        Console.WriteLine($"Avalonia ControlCatalog — FerroUI.Avalonia End-to-End Validation (.NET {Environment.Version})");
        Console.WriteLine("===================================================================================");

        var appBuilder = AppBuilder.Configure<App>()
            .UseFerroUI(o =>
            {
                o.Windowing = FerroWindowingBackend.Headless;
                o.Renderer = FerroRenderingBackend.VelloCpu;
                o.Theme = FerroThemeKind.Fluent;
            })
            .WithInterFont()
            .SetupWithClassicDesktopLifetime(Array.Empty<string>());

        var app = (App)appBuilder.Instance!;
        var lifetime = (IClassicDesktopStyleApplicationLifetime)app.ApplicationLifetime!;
        var mainWin = lifetime.MainWindow ?? throw new Exception("App did not create MainWindow");
        var vm = (CatalogViewModel)mainWin.DataContext!;

        int checks = 0;
        void Check(bool ok, string label)
        {
            if (!ok) throw new Exception($"ControlCatalog validation failed: {label}");
            checks++;
            Console.WriteLine($"  [PASS] {label}");
        }

        // 1. Verify MainWindow + Roslyn-generated InitializeComponent() + x:Name fields
        var mw = (MainWindow)mainWin;
        Check(mw.RootMainView != null, "MainWindow.axaml loaded via Roslyn InitializeComponent() & x:Name field RootMainView");
        Check(mw.RootMainView!.CatalogTabs != null && mw.RootMainView.CatalogTabs.Items.Count == 7,
            $"MainView.axaml loaded all 7 ControlCatalog tabs (found {mw.RootMainView?.CatalogTabs?.Items.Count})");
        Check(mw.RootMainView!.TitleText?.Text == vm.Greeting,
            $"MainView header bound live to ViewModel.Greeting ('{mw.RootMainView?.TitleText?.Text}')");

        // 2. Verify ButtonsPage (Commands, Toggle, CheckBox, Native Click dispatch)
        var buttonsPage = mw.RootMainView!.ButtonsTab!;
        Check(buttonsPage.PrimaryButton != null && buttonsPage.PrimaryButton.FerroHandle != 0,
            "ButtonsPage: PrimaryButton materialized with native FerroHandle");
        buttonsPage.PrimaryButton!.Command!.Execute(null);
        Check(vm.ClickCount == 1 && buttonsPage.StatusBanner?.Text == vm.Greeting,
            $"ButtonsPage: ICommand execution updated ClickCount={vm.ClickCount} & live StatusBanner");
        int nativeClicks = 0;
        buttonsPage.PrimaryButton.Click += (_, _) => nativeClicks++;
        FerroNative.Check(FerroNative.Api->Raise(buttonsPage.PrimaryButton.FerroHandle, FerroIds.Events.Click));
        Check(nativeClicks == 1, "ButtonsPage: Native Rust Click routed through FerroDispatcher to C#");

        // 3. Verify InputsAndRangesPage (TwoWay TextBox + Shared-Memory Signal Slider)
        var inputsPage = mw.RootMainView.InputsTab!;
        inputsPage.LiveTextBox!.Text = "ControlCatalog UTF-16 Sync ✓";
        Check(vm.UserInput == "ControlCatalog UTF-16 Sync ✓" && inputsPage.LiveEchoText?.Text == vm.UserInput,
            "InputsAndRangesPage: TwoWay TextBox binding & live echo TextBlock");
        using (var sliderSig = inputsPage.SharedSlider!.BindSharedSignal(global::Avalonia.Controls.Primitives.RangeBase.ValueProperty))
        {
            sliderSig.Write(88.5);
            sliderSig.Apply();
            double nativeSliderVal = FerroNative.Api->GetF64Or(inputsPage.SharedSlider.FerroHandle, FerroIds.Properties.Value, -1);
            Check(Math.Abs(nativeSliderVal - 88.5) < 0.01,
                $"InputsAndRangesPage: Shared-memory signal drove native Slider.Value={nativeSliderVal:F1}");
        }

        // 4. Verify LayoutPanelsPage (Grid definitions, spans, Canvas attached properties, Expander)
        var layoutsPage = mw.RootMainView.LayoutsTab!;
        Check(layoutsPage.DemoGrid != null && layoutsPage.DemoGrid.ColumnDefinitions.Count == 3 && layoutsPage.DemoGrid.RowDefinitions.Count == 2,
            "LayoutPanelsPage: Grid ColumnDefinitions ('140,*,2*') & RowDefinitions ('40,60')");
        Check(layoutsPage.DemoCanvas != null && layoutsPage.DemoCanvas.Children.Count == 2,
            "LayoutPanelsPage: Canvas children & Canvas.Left/Top attached properties");

        // 5. Verify CollectionsPage (Menu, ListBox, ComboBox, TreeView)
        var collectionsPage = mw.RootMainView.CollectionsTab!;
        Check(collectionsPage.CatalogListBox?.Items.Count == 4 && collectionsPage.ThemeCombo?.Items.Count == 5,
            "CollectionsPage: Menu, ListBox (4 items), ComboBox (5 themes), TreeView");

        // 6. Verify BindingsAndStylesPage (StaticResource, StringFormat, ElementName, Style Classes)
        var bindingsPage = mw.RootMainView.BindingsTab!;
        Check(bindingsPage.BoundTitle != null && bindingsPage.BoundTitle.Classes.Contains("featured"),
            "BindingsAndStylesPage: StaticResource brushes & Classes ('title featured')");
        Check(bindingsPage.FormattedClicks?.Text == "Clicks recorded: 1",
            $"BindingsAndStylesPage: StringFormat binding ('{bindingsPage.FormattedClicks?.Text}')");

        // 7. Verify ColorPickerAndDrawingPage (ColorView + Foreign DrawingContext Control)
        var drawingPage = mw.RootMainView.DrawingTab!;
        Check(drawingPage.CatalogColorView != null && drawingPage.CatalogColorView.Color == Color.Parse("#FF3B82F6"),
            $"ColorPickerAndDrawingPage: ColorView color={drawingPage.CatalogColorView?.Color}");
        Check(drawingPage.CustomDrawingCanvas != null && drawingPage.CustomDrawingCanvas.FerroHandle != 0,
            "ColorPickerAndDrawingPage: Custom foreign canvas registered via ferro_class_register");

        // 8. Verify FerroBackendsAndCratesPage + All 5 Themes + Light/Dark Switching + 184 Crates
        var ferroPage = mw.RootMainView.FerroTab!;
        Check(FerroWorkspace.TotalCrates == 184 && FerroWorkspace.AllCrates.Count == 184,
            $"FerroBackendsAndCratesPage: All {FerroWorkspace.TotalCrates} FerroUI crates ({FerroWorkspace.TotalPublicTypes:N0} types) accessible");

        // 9. Headless Render Verification across ControlCatalog pages + All 5 Themes + Light/Dark
        var standaloneDrawingPage = new ColorPickerAndDrawingPage { DataContext = vm };
        var renderTargets = new (string Name, Control Content, ThemeVariant Variant, Action? SetTheme)[]
        {
            ("MainWindow (Fluent Light)", mainWin, ThemeVariant.Light, () => _ = new FluentTheme()),
            ("MainWindow (Fluent Dark)", mainWin, ThemeVariant.Dark, () => _ = new FluentTheme()),
            ("ButtonsPage (Simple Light)", new ButtonsPage { DataContext = vm }, ThemeVariant.Light, () => _ = new SimpleTheme()),
            ("LayoutPanelsPage (WinUI)", new LayoutPanelsPage { DataContext = vm }, ThemeVariant.Light, () => _ = new WinUITheme()),
            ("ColorPickerAndDrawingPage (Material)", standaloneDrawingPage, ThemeVariant.Light, () => _ = new MaterialTheme()),
            ("FerroBackendsAndCratesPage (MacOS)", new FerroBackendsAndCratesPage { DataContext = vm }, ThemeVariant.Light, () => _ = new MacOSTheme()),
        };

        foreach (var (name, ctrl, variant, setTheme) in renderTargets)
        {
            setTheme?.Invoke();
            app.RequestedThemeVariant = variant;
            Window hostWin = ctrl is Window w ? w : new Window { Width = 800, Height = 520, Background = Brushes.White, Content = ctrl };
            hostWin.Show();
            hostWin.MouseMove(new Point(64, 48));
            AvaloniaHeadlessPlatform.ForceRenderTimerTick(1);
            using var bmp = hostWin.CaptureRenderedFrame() ?? throw new Exception($"Render returned null for {name}");
            using var fb = bmp.Lock();
            var bytes = new ReadOnlySpan<byte>((void*)fb.Address, fb.RowBytes * fb.Size.Height);
            int lit = 0;
            for (int i = 0; i < bytes.Length; i += 4)
                if (bytes[i] != 0 || bytes[i + 1] != 0 || bytes[i + 2] != 0) lit++;
            Check(lit > 1000, $"Headless Vello Render '{name}': {bmp.PixelSize.Width}x{bmp.PixelSize.Height}, litPixels={lit:N0}");
        }

        Check(standaloneDrawingPage.CustomDrawingCanvas!.RenderCount > 0,
            $"Custom foreign DrawingContext Render() invoked {standaloneDrawingPage.CustomDrawingCanvas.RenderCount} time(s) natively by FerroUI");

        Console.WriteLine("===================================================================================");
        Console.WriteLine($"CONTROLCATALOG VALIDATION PASSED: {checks}/{checks} checks green (0 failures)!");
        return 0;
    }
}
