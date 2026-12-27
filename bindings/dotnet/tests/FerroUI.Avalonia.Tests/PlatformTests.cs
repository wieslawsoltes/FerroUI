using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Chrome;
using Avalonia.Controls.Embedding;
using Avalonia.Controls.Embedding.Offscreen;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Primitives.PopupPositioning;
using Avalonia.Controls.Templates;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Input.Raw;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Platform.Surfaces;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>What FerroUI calls of a window, a flyout and a platform an application has a class for.</summary>
internal static partial class Program
{
    private sealed class OwnCursor(string name) : ICursorImpl
    {
        public string Name => name;
        public void Dispose() { }
    }

    private sealed class OwnCursors : ICursorFactory
    {
        private readonly Dictionary<StandardCursorType, OwnCursor> _known = new();
        public ICursorImpl GetCursor(StandardCursorType cursorType) => _known.TryGetValue(cursorType, out var known) ? known : _known[cursorType] = new OwnCursor(cursorType.ToString());
        public ICursorImpl CreateCursor(Bitmap cursor, PixelPoint hotSpot) => new OwnCursor($"{cursor.PixelSize} {hotSpot}");
    }

    private sealed class OwnPane : InputPaneBase
    {
        private Rect _covered;
        public override Rect OccludedRect { get => _covered; protected set => _covered = value; }

        public void Say(InputPaneState state, Rect covered)
        {
            (State, OccludedRect) = (state, covered);
            OnStateChanged(new InputPaneStateEventArgs(state, null, covered));
        }
    }

    private sealed class OwnInsets : InsetsManagerBase
    {
        private Color? _color;
        public override Color? SystemBarColor { get => _color; set => _color = value; }

        public void Say(Thickness padding)
        {
            SafeAreaPadding = padding;
            OnSafeAreaChanged(new SafeAreaChangedArgs(padding));
        }
    }

    private sealed class OwnPlatform : OffscreenTopLevelImplBase, ITopLevelImpl
    {
        public readonly OwnPane Pane = new();
        public readonly OwnInsets Insets = new();
        public readonly List<string?> Cursors = new();
        public readonly List<string> TransparencyHints = new();
        public override IPlatformRenderSurface[] Surfaces => [];
        public override IMouseDevice MouseDevice { get; } = new MouseDevice(new global::Avalonia.Input.Pointer(global::Avalonia.Input.Pointer.GetNextFreeId(), PointerType.Mouse, true));
        public override void SetCursor(ICursorImpl? cursor) => Cursors.Add((cursor as OwnCursor)?.Name);
        void ITopLevelImpl.SetTransparencyLevelHint(IReadOnlyList<WindowTransparencyLevel> transparencyLevels) => TransparencyHints.Add(string.Join(",", transparencyLevels));
        public PixelPoint Place { get; init; }
        public override PixelPoint PointToScreen(Point point) => PixelPoint.FromPoint(point, 1) + Place;
        public override Point PointToClient(PixelPoint point) => (point - Place).ToPoint(1);
        public override object? TryGetFeature(Type featureType) => featureType == typeof(IInputPane) ? Pane : featureType == typeof(IInsetsManager) ? Insets : base.TryGetFeature(featureType);
        public void Move(ulong at, Point point) => Input!(new RawPointerEventArgs(MouseDevice, at, InputRoot!, RawPointerEventType.Move, point, RawInputModifiers.None));
    }

    private sealed class OwnedWindow(string name, List<string> told) : Window
    {
        protected override Type StyleKeyOverride => typeof(Window);
        public override void Show() { told.Add($"show {name}"); base.Show(); }
        public override void Hide() { told.Add($"hide {name}"); base.Hide(); }
    }

    private sealed class ToldFlyout : FlyoutBase
    {
        public readonly List<string> Told = new();
        public override void ShowAt(Control placementTarget)
        {
            Told.Add($"at {placementTarget.Name}");
            IsOpen = true;
        }

        public override void Hide()
        {
            Told.Add("hide");
            IsOpen = false;
        }
    }

    /// <summary>A platform of a window that wants the title bar drawn: it keeps what it is given.</summary>
    internal class OwnWindowPlatform : DispatchProxy
    {
        private readonly Dictionary<string, object?> _kept = new() { ["NeedsManagedDecorations"] = true, ["RequestedDrawnDecorations"] = PlatformRequestedDrawnDecoration.TitleBar };

        protected override object? Invoke(MethodInfo? method, object?[]? given)
        {
            var (name, answer) = (method!.Name, method.ReturnType);
            if (name.StartsWith("set_", StringComparison.Ordinal)) _kept[name[4..]] = given![0];
            return name.StartsWith("get_", StringComparison.Ordinal) && _kept.TryGetValue(name[4..], out var known) ? known : answer.IsValueType && answer != typeof(void) ? Activator.CreateInstance(answer) : null;
        }
    }

    /// <summary>A platform that has what only Windows has.</summary>
    internal interface IWindowsWindow : IWindowImpl, IWin32OptionsTopLevelImpl;

    /// <summary>What an application adds for the styles and the messages of a window is one callback of the platform, and none when all are gone.</summary>
    private static void TestCallbacksOfWindows()
    {
        var platform = DispatchProxy.Create<IWindowsWindow, OwnWindowPlatform>();
        var window = new Window(platform);
        var asked = new List<string>();
        Win32Properties.CustomWindowStylesCallback first = (style, more) => { asked.Add("first"); return (style | 1, more); }, second = (style, more) => { asked.Add("second"); return (style, more | 2); };
        Win32Properties.AddWindowStylesCallback(window, first);
        Win32Properties.AddWindowStylesCallback(window, second);
        Assert(platform.WindowStylesCallback!(8, 8) == (8u, 10u) && asked is ["first", "second"], $"Both are asked, and the last one answers: {string.Join(' ', asked)}");
        Win32Properties.RemoveWindowStylesCallback(window, second);
        Assert(platform.WindowStylesCallback!(8, 8) == (9u, 8u), "One is left");
        Win32Properties.RemoveWindowStylesCallback(window, first);
        Assert(platform.WindowStylesCallback is null, "None is left");
        Win32Properties.CustomWndProcHookCallback hook = (nint _, uint message, nint _, nint _, ref bool isHandled) => { isHandled = message == 5; return 7; };
        Win32Properties.AddWndProcHookCallback(window, hook);
        bool handled = false;
        Assert(platform.WndProcHookCallback!(0, 5, 0, 0, ref handled) == 7 && handled, "The platform shows a message to the application");
        Win32Properties.RemoveWndProcHookCallback(window, hook);
        Assert(platform.WndProcHookCallback is null, "and does not when nobody asks for it");

        // A window of FerroUI has its platform there: on another system nobody calls, and nothing is refused.
        var own = new Window();
        Win32Properties.AddWindowStylesCallback(own, first);
        Win32Properties.AddWndProcHookCallback(own, hook);
        Win32Properties.RemoveWindowStylesCallback(own, first);
        Win32Properties.RemoveWndProcHookCallback(own, hook);
    }

    private sealed class OwnDecorations : IWindowDrawnDecorationsTemplate
    {
        public readonly List<Button> Built = new();
        object? ITemplate.Build() => Build();
        public TemplateResult<WindowDrawnDecorationsContent> Build()
        {
            var (close, names) = (new Button { Name = "PART_CloseButton" }, new NameScope());
            names.Register(close.Name!, close);
            Built.Add(close);
            return new(new WindowDrawnDecorationsContent { Overlay = new Panel { Children = { close } } }, names);
        }
    }

    /// <summary>The platform of an application is told the cursor, and its insets and its input pane are those of the window.</summary>
    private static void TestPlatformOfAnApplication()
    {
        using var scope = AvaloniaLocator.EnterScope();
        AvaloniaLocator.CurrentMutable.Bind<ICursorFactory>().ToConstant(new OwnCursors());
        var platform = new OwnPlatform();
        var filled = new Border { Background = Brushes.Blue, Cursor = new Cursor(StandardCursorType.Hand) };
        var decorator = new InputPaneAwareDecorator { Behavior = InputPaneAwareBehavior.Resize, Child = filled };
        var page = new UserControl { Content = decorator };
        using var root = new EmbeddableControlRoot(platform) { Content = page };
        root.Prepare();
        root.StartRendering();
        void Settle() { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); Dispatcher.UIThread.RunJobs(); }
        Settle();

        platform.Move(1, new Point(20, 60));
        Assert(platform.Cursors is [.., "Hand"], $"The platform shows the cursor of the element, got {string.Join("|", platform.Cursors)}");
        filled.Cursor = new Cursor(StandardCursorType.Cross);
        Assert(platform.Cursors is [.., "Cross"], $"And the other one it gets, got {string.Join("|", platform.Cursors)}");
        using var picture = new WriteableBitmap(new PixelSize(4, 3), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul);
        filled.Cursor = new Cursor(picture, new PixelPoint(1, 2));
        Assert(platform.Cursors[^1]?.EndsWith("1, 2", StringComparison.Ordinal) == true, $"One of a picture is that of the factory, got {string.Join("|", platform.Cursors)}");
        filled.Cursor = null;
        Assert(platform.Cursors[^1] is null, $"None is the default one, got {string.Join("|", platform.Cursors)}");

        TopLevel.SetSystemBarColor(root, new SolidColorBrush(Colors.Red));
        Assert(platform.Insets.SystemBarColor == Colors.Red, $"The bars have the color of the window, got {platform.Insets.SystemBarColor}");
        platform.Insets.Say(new Thickness(0, 20, 0, 0));
        Settle();
        Assert(page.Padding == new Thickness(0, 20, 0, 0), $"The content keeps clear of the bars, got {page.Padding}");

        double height = filled.Bounds.Height;
        platform.Pane.Say(InputPaneState.Open, new Rect(0, root.Bounds.Height - 100, root.Bounds.Width, 100));
        Settle();
        Assert(height > 100 && Math.Abs(filled.Bounds.Height - (height - 100)) < 0.01, $"The input pane takes its height, got {filled.Bounds.Height} of {height}");
        platform.Pane.Say(InputPaneState.Closed, default);
        Settle();
        Assert(Math.Abs(filled.Bounds.Height - height) < 0.01, $"And gives it back, got {filled.Bounds.Height} of {height}");

        // Window transparency hints reach the platform and FerroUI, and actual transparency level changes notify .NET.
        var levels = new List<WindowTransparencyLevel>();
        root.PropertyChanged += (_, e) => { if (e.Property == TopLevel.ActualTransparencyLevelProperty) levels.Add((WindowTransparencyLevel)e.NewValue!); };
        root.TransparencyLevelHint = [WindowTransparencyLevel.Mica, WindowTransparencyLevel.Blur];
        Assert(platform.TransparencyHints is [.., "Mica,Blur"], $"Transparency hint reached the platform, got {string.Join("|", platform.TransparencyHints)}");
        platform.TransparencyLevelChanged?.Invoke(WindowTransparencyLevel.AcrylicBlur);
        Assert(root.ActualTransparencyLevel == WindowTransparencyLevel.AcrylicBlur, $"ActualTransparencyLevel updated from platform, got {root.ActualTransparencyLevel}");
        platform.TransparencyLevelChanged?.Invoke(WindowTransparencyLevel.None);
        Assert(root.ActualTransparencyLevel == WindowTransparencyLevel.None && levels.SequenceEqual([WindowTransparencyLevel.AcrylicBlur, WindowTransparencyLevel.None]),
            $"ActualTransparencyLevel notifications fired in order, got {string.Join(",", levels)}");
    }

    /// <summary>A popup of the platform of an application: it keeps where it was told to be.</summary>
    internal class OwnPopupPlatform : DispatchProxy, IPopupPositioner
    {
        public readonly List<PopupPositionerParameters> Places = new();
        public int Gone;

        protected override object? Invoke(MethodInfo? method, object?[]? given)
        {
            if (method!.Name == "Dispose") Gone++;
            var answer = method.ReturnType;
            return method.Name == "get_PopupPositioner" ? this : answer.IsValueType && answer != typeof(void) ? Activator.CreateInstance(answer) : null;
        }

        public void Update(PopupPositionerParameters parameters) => Places.Add(parameters);
    }

    /// <summary>A window whose platform makes popups of its own, or none.</summary>
    internal class PopupWindowPlatform : OwnWindowPlatform
    {
        public readonly List<IPopupImpl> Made = new();
        public bool MakesNone;

        protected override object? Invoke(MethodInfo? method, object?[]? given)
        {
            if (method!.Name != "CreatePopup") return method.Name == "get_NeedsManagedDecorations" ? false : base.Invoke(method, given);
            if (MakesNone) return null;
            Made.Add(DispatchProxy.Create<IPopupImpl, OwnPopupPlatform>());
            return Made[^1];
        }
    }

    /// <summary>The platform of a window is asked for each popup: the root has the very one it made, which hears where to be, once for each place, and goes with
    /// the root.</summary>
    private static void TestPopupsOfAPlatform()
    {
        var platform = DispatchProxy.Create<IWindowImpl, PopupWindowPlatform>();
        var known = (PopupWindowPlatform)(object)platform;
        var target = new Border { Width = 50, Height = 20, HorizontalAlignment = global::Avalonia.Layout.HorizontalAlignment.Left, VerticalAlignment = global::Avalonia.Layout.VerticalAlignment.Top };
        var child = new Border { Width = 40, Height = 30 };
        var popup = new Popup { PlacementTarget = target, Placement = PlacementMode.Bottom, Child = child };
        var window = new Window(platform) { Width = 200, Height = 200, Content = new Panel { Children = { target, popup } } };
        void Settle() { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); Dispatcher.UIThread.RunJobs(); }
        static OwnPopupPlatform Of(IPopupImpl made) => (OwnPopupPlatform)(object)made;
        window.Show();
        Settle();

        popup.IsOpen = true;
        Settle();
        Assert(known.Made.Count == 1 && TopLevel.GetTopLevel(child) is PopupRoot { PlatformImpl: { } first } && ReferenceEquals(first, known.Made[0]), $"The root has the popup the platform made, got {TopLevel.GetTopLevel(child)} with {TopLevel.GetTopLevel(child)?.PlatformImpl}, {Of(known.Made[0]).Gone} gone, of {known.Made.Count}");
        var places = Of(known.Made[0]).Places;
        Assert(places.Count > 0 && places[^1] is { Size: { Width: 40, Height: 30 }, AnchorRectangle: { Width: 50, Height: 20 }, Anchor: PopupAnchor.Bottom, Gravity: PopupGravity.Bottom }, $"It hears where to be, got {places.LastOrDefault()}");
        Assert(TopLevel.GetTopLevel(child)!.ClientSize == new Size(40, 30), $"The size of the root stays, got {TopLevel.GetTopLevel(child)!.ClientSize}");
        int count = places.Count;
        for (int i = 0; i < 3; i++) { target.InvalidateMeasure(); window.UpdateLayout(); Settle(); }
        Assert(places.Count == count, $"The same place is not said again, got {places.Count - count} more");
        target.Margin = new Thickness(10, 5, 0, 0);
        Settle();
        Assert(places.Count == count + 1 && places[^1].AnchorRectangle.Position == new Point(10, 5), $"It follows its target, got {places.Count - count} more, the last {places[^1]}");

        popup.IsOpen = false;
        Settle();
        Assert(Of(known.Made[0]).Gone == 1 && known.Made.Count == 1, $"It goes once with the root, got {Of(known.Made[0]).Gone}");
        popup.IsOpen = true;
        Settle();
        Assert(known.Made.Count == 2 && ReferenceEquals((TopLevel.GetTopLevel(child) as PopupRoot)?.PlatformImpl, known.Made[1]) && Of(known.Made[1]).Places.Count > 0, $"The next one is another, of {known.Made.Count}");
        popup.IsOpen = false;
        Settle();
        Assert(Of(known.Made[0]).Gone == 1 && Of(known.Made[1]).Gone == 1, $"Each goes once, got {Of(known.Made[0]).Gone} and {Of(known.Made[1]).Gone}");

        known.MakesNone = true;
        popup.IsOpen = true;
        Settle();
        Assert(child.FindAncestorOfType<OverlayPopupHost>() is not null && TopLevel.GetTopLevel(child) == window, $"Without one it is drawn in the window, got {TopLevel.GetTopLevel(child)}");
        window.Close();
        Assert(known.Made.Count == 2, $"and none is made, got {known.Made.Count}");
    }

    /// <summary>The platform of an application knows where its window is; one that is closed is nowhere.</summary>
    private static void TestPlaceOfAnApplication()
    {
        static (OwnPlatform, EmbeddableControlRoot, Border) Shown(PixelPoint place)
        {
            var platform = new OwnPlatform { Place = place };
            var filled = new Border { Background = Brushes.Blue };
            var root = new EmbeddableControlRoot(platform) { Content = filled };
            root.Prepare();
            root.StartRendering();
            Dispatcher.UIThread.RunJobs();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick();
            Dispatcher.UIThread.RunJobs();
            return (platform, root, filled);
        }

        var (platform, first, from) = Shown(new PixelPoint(500, 300));
        var (_, second, to) = Shown(new PixelPoint(400, 280));
        Assert(from.PointToScreen(new Point(10, 20)) == new PixelPoint(510, 320), $"The place of a point is that of the platform, got {from.PointToScreen(new Point(10, 20))}");
        Assert(from.PointToClient(new PixelPoint(510, 320)) == new Point(10, 20), $"And back, got {from.PointToClient(new PixelPoint(510, 320))}");

        PointerEventArgs? moved = null;
        from.PointerMoved += (_, e) => moved = e;
        platform.Move(1, new Point(20, 60));
        Assert(moved?.GetPosition(from) == new Point(20, 60), $"The pointer is where the platform says, got {moved?.GetPosition(from)}");
        Assert(moved?.GetPosition(to) == new Point(120, 80), $"In another window it is as far away as that, got {moved?.GetPosition(to)}");
        second.Dispose();
        Assert(moved?.GetPosition(to) == default(Point), $"A closed window has no place for it, got {moved?.GetPosition(to)}");
        (_, second, to) = Shown(new PixelPoint(400, 280));
        first.Dispose();
        Assert(moved?.GetPosition(to) == default(Point), $"Nor has an event of a closed one, got {moved?.GetPosition(to)}");
        second.Dispose();
    }

    /// <summary>A window and a flyout of an application hear when FerroUI shows and hides them.</summary>
    private static void TestShownByFerro()
    {
        var told = new List<string>();
        var (owner, child) = (new OwnedWindow("owner", told) { Width = 200, Height = 200 }, new OwnedWindow("child", told) { Width = 100, Height = 100 });
        var flyout = new ToldFlyout();
        var button = new Button { Name = "button", Width = 100, Height = 40, Flyout = flyout };
        owner.Content = button;
        owner.Show();
        child.Show(owner);
        owner.IsVisible = false;
        Assert(string.Join("|", told) == "show owner|hide owner|hide child", $"A window that is not visible hides, and its children, got {string.Join("|", told)}");
        told.Clear();
        owner.IsVisible = true;
        owner.Hide();
        owner.Show();
        Assert(string.Join("|", told) == "show owner|hide owner|show owner", $"Each is said once, got {string.Join("|", told)}");
        Assert(owner.IsVisible && !child.IsVisible, "The window is shown again");

        Dispatcher.UIThread.RunJobs();
        AvaloniaHeadlessPlatform.ForceRenderTimerTick();
        var point = button.Bounds.Center;
        owner.MouseMove(point);
        owner.MouseDown(point, MouseButton.Left);
        owner.MouseUp(point, MouseButton.Left);
        Assert(flyout.Told is ["at button"], $"The button shows its flyout, got {string.Join("|", flyout.Told)}: it lies at {button.Bounds} in {owner.ClientSize}, visible {button.IsEffectivelyVisible}, there is {owner.InputHitTest(point)}, over it {button.IsPointerOver}");
        button.Flyout = null;
        Assert(flyout.Told is ["at button", "hide"], $"And hides the one it had, got {string.Join("|", flyout.Told)}");
        child.Close();
        owner.Close();
    }
    /// <summary>A style of an application gives its templates to elements FerroUI made too: the parts of a theme, and the decorations of a window whose platform
    /// wants them drawn.</summary>
    private static void TestTemplatesForFerro()
    {
        var bars = new List<ScrollBar>();
        var content = new WindowDrawnDecorationsContent { Overlay = new Border(), Underlay = new Panel() };
        Assert(content.Overlay is Border over && content.GetLogicalChildren().SequenceEqual([over, content.Underlay!]) && over.Parent == content, "The decorations have what they are given as children");
        content.Overlay = null;
        Assert(content.Overlay is null && content.GetLogicalChildren().Single() == content.Underlay && content.FullscreenPopover is null, "And no longer what is taken away");

        var viewer = new ScrollViewer { Width = 100, Height = 100, Content = new Border { Height = 400 } };
        var template = new FuncControlTemplate<ScrollBar>((bar, _) =>
        {
            bars.Add(bar);
            return new Border { Name = "own" };
        });
        // The theme gives a bar its template by the pseudo class of its orientation, which only a style with one stands above.
        var window = new Window { Width = 200, Height = 200, Content = viewer, Styles = { new Style(static x => x.OfType<ScrollBar>().Class(":vertical")) { Setters = { new Setter(TemplatedControl.TemplateProperty, template) } } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var shown = viewer.GetVisualDescendants().OfType<ScrollBar>().Single(static bar => bar.Orientation == global::Avalonia.Layout.Orientation.Vertical);
        Assert(bars.SequenceEqual([shown]) && ReferenceEquals(shown.Template, template) && shown.GetVisualChildren().SingleOrDefault() is Border { Name: "own" },
            $"The bar of the theme has the template of the style, got {bars.Count} built and {shown.Template}");
        window.Close();

        var decorations = new OwnDecorations();
        var decorated = new Window(DispatchProxy.Create<IWindowImpl, OwnWindowPlatform>())
        {
            Width = 200, Height = 200,
            WindowDecorationsTheme = new ControlTheme(typeof(WindowDrawnDecorations)) { Setters = { new Setter(WindowDrawnDecorations.TemplateProperty, decorations) } },
        };
        bool isClosed = false;
        decorated.Closed += (_, _) => isClosed = true;
        decorated.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(decorations.Built.Count == 1 && decorations.Built[0].IsAttachedToVisualTree(), $"The window draws the decorations of its theme, got {decorations.Built.Count}");
        var close = decorations.Built[0];
        close.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(isClosed, "The button with the name of the part closes the window");
    }
}
