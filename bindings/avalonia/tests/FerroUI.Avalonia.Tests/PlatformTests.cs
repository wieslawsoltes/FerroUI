using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Embedding;
using Avalonia.Controls.Embedding.Offscreen;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Input.Raw;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Platform.Surfaces;
using Avalonia.Threading;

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

    private sealed class OwnPlatform : OffscreenTopLevelImplBase
    {
        public readonly OwnPane Pane = new();
        public readonly OwnInsets Insets = new();
        public readonly List<string?> Cursors = new();
        public override IPlatformRenderSurface[] Surfaces => [];
        public override IMouseDevice MouseDevice { get; } = new MouseDevice(new Pointer(Pointer.GetNextFreeId(), PointerType.Mouse, true));
        public override void SetCursor(ICursorImpl? cursor) => Cursors.Add((cursor as OwnCursor)?.Name);
        public override object? TryGetFeature(Type featureType) => featureType == typeof(IInputPane) ? Pane : featureType == typeof(IInsetsManager) ? Insets : base.TryGetFeature(featureType);
        public void Move(ulong at, Point point) => Input!(new RawPointerEventArgs(MouseDevice, at, InputRoot!, RawPointerEventType.Move, point, RawInputModifiers.None));
    }

    private sealed class ToldWindow(string name, List<string> told) : Window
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
    }

    /// <summary>A window and a flyout of an application hear when FerroUI shows and hides them.</summary>
    private static void TestShownByFerro()
    {
        var told = new List<string>();
        var (owner, child) = (new ToldWindow("owner", told) { Width = 200, Height = 200 }, new ToldWindow("child", told) { Width = 100, Height = 100 });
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
        var point = new Point(100, 100);
        owner.MouseMove(point);
        owner.MouseDown(point, MouseButton.Left);
        owner.MouseUp(point, MouseButton.Left);
        Assert(flyout.Told is ["at button"], $"The button shows its flyout, got {string.Join("|", flyout.Told)}");
        button.Flyout = null;
        Assert(flyout.Told is ["at button", "hide"], $"And hides the one it had, got {string.Join("|", flyout.Told)}");
        child.Close();
        owner.Close();
    }
}
