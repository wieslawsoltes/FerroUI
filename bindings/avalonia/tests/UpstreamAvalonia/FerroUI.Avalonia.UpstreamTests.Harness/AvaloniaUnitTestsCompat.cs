#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reactive.Concurrency;
using System.Reactive.Disposables;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Primitives.PopupPositioning;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Logging;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Rendering.Composition;
using Avalonia.Styling;
using Avalonia.Themes.Simple;
using Avalonia.Threading;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;
using Moq;
using Xunit;
using Xunit.v3;

[assembly: InternalsVisibleTo("Avalonia.Base.UnitTests, PublicKey=" + global::FerroUI.Avalonia.Interop.FerroPublicKeys.Avalonia)]
[assembly: InternalsVisibleTo("FerroUI.Avalonia.Controls.UpstreamTests, PublicKey=" + global::FerroUI.Avalonia.Interop.FerroPublicKeys.Avalonia)]
[assembly: InternalsVisibleTo("Avalonia.Markup.Xaml.UnitTests, PublicKey=" + global::FerroUI.Avalonia.Interop.FerroPublicKeys.Avalonia)]
[assembly: InternalsVisibleTo("FerroUI.Avalonia.Headless.UpstreamTests, PublicKey=" + global::FerroUI.Avalonia.Interop.FerroPublicKeys.Avalonia)]
[assembly: InternalsVisibleTo("FerroUI.Avalonia.ThemesAndExtras.UpstreamTests, PublicKey=" + global::FerroUI.Avalonia.Interop.FerroPublicKeys.Avalonia)]

namespace Avalonia.UnitTests
{
    /// <summary>On tests that bring the platform of the dispatcher themselves: they start without one, as all do in Avalonia.</summary>
    [AttributeUsage(AttributeTargets.Class)]
    public sealed class OwnDispatcherAttribute : Attribute;

    [Collection("Scoped Not Parallel")]
    public class ScopedTestBase : IDisposable
    {
        private readonly IDisposable _scope = AvaloniaLocator.EnterScope();

        public ScopedTestBase()
        {
            // The session the tests run in has an application; a test of upstream starts without one.
            AvaloniaLocator.CurrentMutable.Bind<Application>().ToConstant<Application>(null!);
            if (GetType().IsDefined(typeof(OwnDispatcherAttribute)))
            {
                Dispatcher.ResetBeforeUnitTests();
                SynchronizationContext.SetSynchronizationContext(null);
                return;
            }
            if (!FerroNative.IsAvailable) return;
            FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.None);
            UseTheme(false);
        }

        /// <summary>A test has a theme where it asks for one, as in Avalonia.</summary>
        internal static void UseTheme(bool has)
        {
            var theme = has ? FerroThemeKind.Simple : FerroThemeKind.None;
            if (FerroBackendHost.ActiveTheme != theme) FerroBackendHost.SetTheme(theme);
        }

        public virtual void Dispose()
        {
            if (FerroNative.IsAvailable)
                FerroHandleRegistry.DrainPendingReleases();
            _scope.Dispose();
            // The dispatcher of the session is the UI one again, before any other thread asks for one.
            if (GetType().IsDefined(typeof(OwnDispatcherAttribute)) && FerroNative.IsAvailable)
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.None);
        }
    }

    public sealed class VerifyEmptyDispatcherAfterTestAttribute : BeforeAfterTestAttribute
    {
        public override void After(System.Reflection.MethodInfo methodUnderTest, IXunitTest test)
        {
            Dispatcher.UIThread.RunJobs();
        }
    }

    public class TestServices
    {
        public static TestServices StyledWindow => new(theme: () => new SimpleTheme());
        public static TestServices MockPlatformRenderInterface => new();
        public static TestServices MockPlatformWrapper => new();
        public static TestServices MockThreadingInterface => new();
        public static TestServices MockWindowingPlatform => new();
        public static TestServices RealFocus => new();
        public static TestServices FocusableWindow => new(theme: () => new SimpleTheme());
        public static TestServices TextServices => new();

        public TestServices(
            IAssetLoader? assetLoader = null,
            object? inputManager = null,
            object? globalClock = null,
            Func<object?>? keyboardDevice = null,
            Func<object?>? keyboardNavigation = null,
            Func<object?>? mouseDevice = null,
            IRuntimePlatform? platform = null,
            object? renderInterface = null,
            IPlatformSettings? platformSettings = null,
            ICursorFactory? standardCursorFactory = null,
            Func<IStyle>? theme = null,
            IFontManagerImpl? fontManagerImpl = null,
            ITextShaperImpl? textShaperImpl = null,
            IWindowImpl? windowImpl = null,
            IWindowingPlatform? windowingPlatform = null,
            Func<object?>? accessKeyHandler = null)
        {
            AssetLoader = assetLoader;
            InputManager = inputManager;
            GlobalClock = globalClock;
            KeyboardDevice = keyboardDevice;
            KeyboardNavigation = keyboardNavigation;
            MouseDevice = mouseDevice;
            Platform = platform;
            RenderInterface = renderInterface as IPlatformRenderInterface;
            PlatformSettings = platformSettings;
            StandardCursorFactory = standardCursorFactory;
            Theme = theme;
            FontManagerImpl = fontManagerImpl;
            TextShaperImpl = textShaperImpl;
            WindowImpl = windowImpl;
            WindowingPlatform = windowingPlatform;
            AccessKeyHandler = accessKeyHandler;
        }

        public IAssetLoader? AssetLoader { get; }
        public object? InputManager { get; }
        public object? GlobalClock { get; set; }
        public Func<object?>? AccessKeyHandler { get; }
        public Func<object?>? KeyboardDevice { get; }
        public Func<object?>? KeyboardNavigation { get; }
        public Func<object?>? MouseDevice { get; }
        public IRuntimePlatform? Platform { get; }
        public IPlatformRenderInterface? RenderInterface { get; }
        public IPlatformSettings? PlatformSettings { get; }
        public IFontManagerImpl? FontManagerImpl { get; }
        public ITextShaperImpl? TextShaperImpl { get; }
        public ICursorFactory? StandardCursorFactory { get; }
        public Func<IStyle>? Theme { get; }
        public IWindowImpl? WindowImpl { get; }
        public IWindowingPlatform? WindowingPlatform { get; }

        public TestServices With(
            IAssetLoader? assetLoader = null,
            object? inputManager = null,
            object? globalClock = null,
            Func<object?>? accessKeyHandler = null,
            Func<object?>? keyboardDevice = null,
            Func<object?>? keyboardNavigation = null,
            Func<object?>? mouseDevice = null,
            IRuntimePlatform? platform = null,
            object? renderInterface = null,
            IPlatformSettings? platformSettings = null,
            IRenderTimer? renderLoop = null,
            IScheduler? scheduler = null,
            ICursorFactory? standardCursorFactory = null,
            Func<IStyle>? theme = null,
            IFontManagerImpl? fontManagerImpl = null,
            ITextShaperImpl? textShaperImpl = null,
            IWindowImpl? windowImpl = null,
            IWindowingPlatform? windowingPlatform = null)
        {
            return new TestServices(
                assetLoader: assetLoader ?? AssetLoader,
                inputManager: inputManager ?? InputManager,
                globalClock: globalClock ?? GlobalClock,
                accessKeyHandler: accessKeyHandler ?? AccessKeyHandler,
                keyboardDevice: keyboardDevice ?? KeyboardDevice,
                keyboardNavigation: keyboardNavigation ?? KeyboardNavigation,
                mouseDevice: mouseDevice ?? MouseDevice,
                platform: platform ?? Platform,
                renderInterface: renderInterface ?? RenderInterface,
                platformSettings: platformSettings ?? PlatformSettings,
                standardCursorFactory: standardCursorFactory ?? StandardCursorFactory,
                theme: theme ?? Theme,
                fontManagerImpl: fontManagerImpl ?? FontManagerImpl,
                textShaperImpl: textShaperImpl ?? TextShaperImpl,
                windowImpl: windowImpl ?? WindowImpl,
                windowingPlatform: windowingPlatform ?? WindowingPlatform);
        }
    }

    public class UnitTestApplication : Application
    {
        private readonly TestServices _services;

        public UnitTestApplication() : this(null) { }

        public UnitTestApplication(TestServices? services)
        {
            _services = services ?? new TestServices();
            AvaloniaLocator.CurrentMutable.BindToSelf<Application>(this);
            if (FerroNative.IsAvailable)
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.Simple);

            if (FerroNative.IsAvailable) ScopedTestBase.UseTheme(_services.Theme != null);
            var theme = _services.Theme?.Invoke();
            if (theme != null)
                Styles.Add(theme);
        }

        public static new UnitTestApplication Current => (UnitTestApplication)Application.Current!;

        public TestServices Services => _services;

        public static IDisposable Start(TestServices? services = null)
        {
            // FerroUI has one UI thread: another one fails here, before anything is changed.
            Dispatcher.UIThread.VerifyAccess();
            var locatorScope = AvaloniaLocator.EnterScope();
            var app = new UnitTestApplication(services);
            if (FerroNative.IsAvailable) FerroNative.Check(FerroImports.AnimationClockManual(MockGlobalClock.IsUsed = app.Services.GlobalClock is MockGlobalClock));
            if (app.Services.WindowingPlatform != null)
                AvaloniaLocator.CurrentMutable.Bind<IWindowingPlatform>().ToConstant(app.Services.WindowingPlatform);
            return Disposable.Create(() =>
            {
                Dispatcher.UIThread.RunJobs();
                if (FerroNative.IsAvailable)
                    FerroHandleRegistry.DrainPendingReleases();
                locatorScope.Dispose();
            });
        }
    }

    public class TestRoot : Decorator, IFocusScope, ILayoutRoot, IStyleHost, ILogicalRoot, IInputRoot
    {
        private FocusManager? _focusManager;

        public TestRoot()
        {
            LayoutManager = new RootLayoutManager(this);
            IsVisible = true;
            if (FerroNative.IsAvailable)
            {
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.None);
                // A root has the styles of the application where it is told to.
                ScopedTestBase.UseTheme(false);
                _host = FerroNative.Create(FerroIds.Types.Window);
                // In a canvas, which gives the root the size it wants. The window is larger than any root of the
                // tests, and the root clips, so that the viewport is that of the root.
                _canvas = FerroNative.Create(FerroIds.Types.Canvas);
                // The layers are those of the template of a window, which is there with a theme only.
                _layers = new Avalonia.Controls.Primitives.VisualLayerManager { EnableOverlayLayer = true, EnableAdornerLayer = true, EnableTextSelectorLayer = true, EnablePopupOverlayLayer = true };
                FerroNative.SetHandle(_layers.FerroHandle, FerroIds.Properties.Child, _canvas);
                FerroNative.SetHandle(_host, FerroIds.Properties.Content, _layers.FerroHandle);
                FerroNative.SetF64(_host, FerroIds.Properties.Width, 4000);
                FerroNative.SetF64(_host, FerroIds.Properties.Height, 4000);
                FerroElementBridge.ShowWindow(_host);
                FerroNative.SetBool(FerroHandle, FerroIds.Properties.ClipToBounds, true);
                FerroElementBridge.AddChild(_canvas, EnsureElement());
                if (MockGlobalClock.IsUsed) FerroNative.Check(FerroImports.AnimationClockAttach(FerroHandle, true));
                FerroElementBridge.UpdateLayout(_host);
            }
            AttachAsVisualRoot();
        }

        ~TestRoot()
        {
            var (host, canvas) = (_host, _canvas);
            if (host != 0) FerroNative.PostToUiThread(() => { FerroElementBridge.CloseWindow(host); FerroHandleRegistry.ScheduleRelease(canvas); FerroHandleRegistry.ScheduleRelease(host); });
        }

        /// <summary>FerroUI lays out what is in a window: the root is in a headless one.</summary>
        private readonly Avalonia.Controls.Primitives.VisualLayerManager? _layers;
        private readonly ulong _host, _canvas;

        /// <summary>A root in another one is its child, and no longer in a window of its own.</summary>
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ParentProperty && change.NewValue != null && _canvas != 0) FerroElementBridge.RemoveChild(_canvas, FerroHandle);
        }

        private double _layoutScaling = 1.0;

        /// <summary>The layout manager of the window the root is in. As in Avalonia's, the root has the size it wants.</summary>
        private sealed class RootLayoutManager(TestRoot root) : ILayoutManager
        {
            private readonly FerroLayoutManager _manager = new(root);
            public event EventHandler? LayoutUpdated { add => _manager.LayoutUpdated += value; remove => _manager.LayoutUpdated -= value; }
            public void ExecuteInitialLayoutPass() => _manager.ExecuteLayoutPass();

            public void ExecuteLayoutPass() => _manager.ExecuteLayoutPass();
            public void InvalidateMeasure(Layoutable control) => _manager.InvalidateMeasure(control);
            public void InvalidateArrange(Layoutable control) => _manager.InvalidateArrange(control);
            public void RegisterEffectiveViewportListener(Layoutable control) { }
            public void UnregisterEffectiveViewportListener(Layoutable control) { }
            public void Dispose() => _manager.Dispose();
        }

        public TestRoot(Control? child) : this(false, child) { }

        public TestRoot(bool useGlobalStyles, Control? child) : this()
        {
            if (useGlobalStyles)
            {
                StylingParent = UnitTestApplication.Current;
                if (FerroNative.IsAvailable) ScopedTestBase.UseTheme(UnitTestApplication.Current.Services.Theme != null);
            }
            Child = child;
        }

        public Size ClientSize { get; set; } = new Size(1000, 1000);
        public double LayoutScaling
        {
            get => _layoutScaling;
            set
            {
                _layoutScaling = value;
                if (_host != 0) FerroElementBridge.SetWindowScaling(_host, value);
            }
        }

        public double RenderScaling => LayoutScaling;
        public Visual? RootVisual => this;
        public IStyleHost? StylingParent { get; set; }
        IStyleHost? IStyleHost.StylingParent => StylingParent;
        public bool ShowAccessKeys { get; set; }
        public ILayoutManager LayoutManager { get; set; }
        Layoutable ILayoutRoot.RootVisual => this;
        ILayoutManager ILayoutRoot.LayoutManager => LayoutManager;
        public IFocusManager FocusManager => _focusManager ??= new FocusManager();
        public IPlatformSettings? PlatformSettings => AvaloniaLocator.Current.GetService<IPlatformSettings>();
        public IInputElement? PointerOverElement { get; set; }
        public IInputElement? CursorElement { get; set; }
        public InputElement RootElement => this;
        public InputElement FocusRoot => this;

        public void ExecuteInitialLayoutPass() => LayoutManager.ExecuteInitialLayoutPass();

        public void Invalidate(Rect rect) => InvalidateVisual();

        public Point? PointToClient(PixelPoint p) => p.ToPoint(LayoutScaling);
        public PixelPoint? PointToScreen(Point p) => PixelPoint.FromPoint(p, LayoutScaling);

        public void RegisterChildrenNames()
        {
            var scope = NameScope.GetNameScope(this) ?? new NameScope();
            NameScope.SetNameScope(this, scope);
            void Visit(StyledElement element, bool force = false)
            {
                if (element.Name != null && scope.Find(element.Name) != element)
                    scope.Register(element.Name, element);
                if (element is Visual visual && (force || NameScope.GetNameScope(element) == null))
                {
                    foreach (var child in visual.VisualChildren)
                        if (child is StyledElement se)
                            Visit(se);
                }
            }
            Visit(this, true);
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var w = double.IsNaN(Width) ? (double.IsInfinity(availableSize.Width) ? ClientSize.Width : availableSize.Width) : Width;
            var h = double.IsNaN(Height) ? (double.IsInfinity(availableSize.Height) ? ClientSize.Height : availableSize.Height) : Height;
            return base.MeasureOverride(new Size(w, h));
        }
    }

    public static class StyleHelpers
    {
        public static void TryAttach(Style style, StyledElement element, object? host = null)
        {
            if (style == null || element == null) return;
            element.AttachStyleForTest(style);
        }
    }

    /// <summary>Gives an event to the recognizer that captured the pointer, else to the element, as the devices do.</summary>
    internal static class Pointers
    {
        public static void Move(Avalonia.Input.Pointer pointer, Interactive target, PointerEventArgs e)
        {
            if (pointer.CapturedGestureRecognizer is { } recognizer) recognizer.PointerMovedInternal(e);
            else target.RaiseEvent(e);
        }

        public static void Release(Avalonia.Input.Pointer pointer, Interactive target, PointerReleasedEventArgs e)
        {
            if (pointer.CapturedGestureRecognizer is { } recognizer) recognizer.PointerReleasedInternal(e);
            else target.RaiseEvent(e);
        }
    }

    public class MouseTestHelper
    {
        private readonly Avalonia.Input.Pointer _pointer;
        private ulong _nextStamp = 1;
        private RawInputModifiers _pressedButtons;
        private MouseButton _pressedButton;

        public MouseTestHelper(PointerType pointerType = PointerType.Mouse)
        {
            _pointer = new Avalonia.Input.Pointer(1, pointerType, true);
        }

        public IInputElement? Captured => _pointer.Captured;

        private static RawInputModifiers Convert(MouseButton mouseButton) => mouseButton switch
        {
            MouseButton.Left => RawInputModifiers.LeftMouseButton,
            MouseButton.Right => RawInputModifiers.RightMouseButton,
            MouseButton.Middle => RawInputModifiers.MiddleMouseButton,
            _ => RawInputModifiers.None,
        };

        public void Down(Interactive target, MouseButton mouseButton = MouseButton.Left, Point? position = null,
            KeyModifiers modifiers = default, int clickCount = 1)
            => Down(target, target, mouseButton, position, modifiers, clickCount);

        public void Down(Interactive target, Interactive source, MouseButton mouseButton = MouseButton.Left,
            Point? position = null, KeyModifiers modifiers = default, int clickCount = 1)
        {
            _pressedButtons |= Convert(mouseButton);
            _pressedButton = mouseButton;
            var props = new PointerPointProperties(_pressedButtons,
                mouseButton == MouseButton.Left ? PointerUpdateKind.LeftButtonPressed
                : mouseButton == MouseButton.Middle ? PointerUpdateKind.MiddleButtonPressed
                : mouseButton == MouseButton.Right ? PointerUpdateKind.RightButtonPressed : PointerUpdateKind.Other);
            if (target is IInputElement ie) _pointer.Capture(ie);
            source.RaiseEvent(new PointerPressedEventArgs(source, _pointer, target, position ?? default, _nextStamp++, props, modifiers, clickCount));
        }

        public void Move(Interactive target, in Point position, KeyModifiers modifiers = default)
            => Move(target, target, position, modifiers);

        public void Move(Interactive target, Interactive source, in Point position, KeyModifiers modifiers = default)
        {
            var props = new PointerPointProperties(_pressedButtons, PointerUpdateKind.Other);
            Pointers.Move(_pointer, target, new PointerEventArgs(InputElement.PointerMovedEvent, source, _pointer, target, position, _nextStamp++, props, modifiers));
        }

        public void Up(Interactive target, MouseButton mouseButton = MouseButton.Left, Point? position = null, KeyModifiers modifiers = default)
            => Up(target, target, mouseButton, position, modifiers);

        public void Up(Interactive target, Interactive source, MouseButton mouseButton = MouseButton.Left, Point? position = null, KeyModifiers modifiers = default)
        {
            var conv = Convert(mouseButton);
            _pressedButtons = (_pressedButtons | conv) ^ conv;
            var props = new PointerPointProperties(_pressedButtons,
                mouseButton == MouseButton.Left ? PointerUpdateKind.LeftButtonReleased
                : mouseButton == MouseButton.Middle ? PointerUpdateKind.MiddleButtonReleased
                : mouseButton == MouseButton.Right ? PointerUpdateKind.RightButtonReleased : PointerUpdateKind.Other);
            Pointers.Release(_pointer, target, new PointerReleasedEventArgs(source, _pointer, target, position ?? default, _nextStamp++, props, modifiers, _pressedButton));
            _pointer.Capture(null);
        }

        public void Click(Interactive target, MouseButton button = MouseButton.Left, Point? position = null, KeyModifiers modifiers = default)
            => Click(target, target, button, position, modifiers);

        public void Click(Interactive target, Interactive source, MouseButton button = MouseButton.Left, Point? position = null, KeyModifiers modifiers = default)
        {
            Down(target, source, button, position, modifiers);
            Up(target, source, button, position, modifiers);
        }
    }

    public class TouchTestHelper
    {
        private readonly Avalonia.Input.Pointer _pointer = new Avalonia.Input.Pointer(2, PointerType.Touch, true);
        private ulong _nextStamp = 1;
        private int _clickCount;
        public IInputElement? Captured => _pointer.Captured;

        public void Down(Interactive target, Point position = default, KeyModifiers modifiers = default)
            => Down(target, target, position, modifiers);

        public void Down(Interactive target, Interactive source, Point position = default, KeyModifiers modifiers = default)
        {
            if (target is IInputElement ie) _pointer.Capture(ie);
            source.RaiseEvent(new PointerPressedEventArgs(source, _pointer, source, position, _nextStamp++,
                new PointerPointProperties(RawInputModifiers.LeftMouseButton, PointerUpdateKind.LeftButtonPressed),
                modifiers, ++_clickCount));
        }

        public void Move(Interactive target, in Point position, KeyModifiers modifiers = default)
            => Move(target, target, position, modifiers);

        public void Move(Interactive target, Interactive source, in Point position, KeyModifiers modifiers = default)
        {
            Pointers.Move(_pointer, target, new PointerEventArgs(InputElement.PointerMovedEvent, source, _pointer, target, position,
                _nextStamp++, new PointerPointProperties(RawInputModifiers.LeftMouseButton, PointerUpdateKind.Other), modifiers));
        }

        public void Up(Interactive target, Point position = default, KeyModifiers modifiers = default)
            => Up(target, target, position, modifiers);

        public void Up(Interactive target, Interactive source, Point position = default, KeyModifiers modifiers = default)
        {
            Pointers.Release(_pointer, source, new PointerReleasedEventArgs(source, _pointer, target, position, _nextStamp++,
                new PointerPointProperties(RawInputModifiers.None, PointerUpdateKind.LeftButtonReleased),
                modifiers, MouseButton.Left));
            Cancel();
        }

        public void Tap(Interactive target, Point position = default, KeyModifiers modifiers = default)
            => Tap(target, target, position, modifiers);

        public void Tap(Interactive target, Interactive source, Point position = default, KeyModifiers modifiers = default)
        {
            Down(target, source, position, modifiers);
            Up(target, source, position, modifiers);
        }

        public void Cancel() => _pointer.Capture(null);
    }

    public class MockAssetLoader : IAssetLoader
    {
        private readonly Dictionary<Uri, string> _assets;

        public MockAssetLoader(params (string, string)[] assets)
        {
            _assets = assets.ToDictionary(x => new Uri(x.Item1, UriKind.RelativeOrAbsolute), x => x.Item2);
        }

        public bool Exists(Uri uri, Uri? baseUri = null) => _assets.ContainsKey(uri);
        public Stream Open(Uri uri, Uri? baseUri = null) => new MemoryStream(Encoding.UTF8.GetBytes(_assets[uri]));
        public ValueTuple<Stream, Assembly> OpenAndGetAssembly(Uri uri, Uri? baseUri = null) => (Open(uri, baseUri), typeof(MockAssetLoader).Assembly);
        public Assembly? GetAssembly(Uri uri, Uri? baseUri = null) => null;
        public IEnumerable<Uri> GetAssets(Uri uri, Uri? baseUri)
        {
            var p = uri.IsAbsoluteUri ? Uri.UnescapeDataString(uri.AbsolutePath) : uri.OriginalString;
            return _assets.Keys.Where(x => (x.IsAbsoluteUri ? Uri.UnescapeDataString(x.AbsolutePath) : x.OriginalString).Contains(p, StringComparison.Ordinal));
        }
        public void InvalidateAssemblyCache(string name) { }
        public void InvalidateAssemblyCache() { }
        public void SetDefaultAssembly(Assembly asm) { }
    }

    public static class RendererMocks
    {
        public static Compositor CreateDummyCompositor(IRenderTimer? renderTimer = null)
            => new Compositor(null!);
    }

    public class MockWindowingPlatform : IWindowingPlatform
    {
        private static readonly Size s_screenSize = new Size(1280, 1024);
        private readonly Func<IWindowImpl>? _windowImpl;
        private readonly Func<IWindowBaseImpl, IPopupImpl>? _popupImpl;
        private readonly Func<ITrayIconImpl>? _trayIconImpl;

        public MockWindowingPlatform(
            Func<IWindowImpl>? window = null,
            Func<IWindowBaseImpl, IPopupImpl>? popup = null,
            Func<ITrayIconImpl>? trayIcon = null)
        {
            _windowImpl = window;
            _popupImpl = popup;
            _trayIconImpl = trayIcon;
        }

        public static Mock<IWindowImpl> CreateWindowMock(double initialWidth = 800, double initialHeight = 600, Compositor? compositor = null)
        {
            var windowImpl = new Mock<IWindowImpl>();
            var clientSize = new Size(initialWidth, initialHeight);
            windowImpl.SetupAllProperties();
            windowImpl.Setup(x => x.ClientSize).Returns(() => clientSize);
            windowImpl.Setup(x => x.MaxAutoSizeHint).Returns(s_screenSize);
            windowImpl.Setup(x => x.DesktopScaling).Returns(1);
            windowImpl.Setup(x => x.RenderScaling).Returns(1);
            windowImpl.Setup(r => r.TryGetFeature(It.IsAny<Type>())).Returns((object?)null);
            windowImpl.Setup(x => x.TryGetFeature(It.Is<Type>(t => t == typeof(IScreenImpl)))).Returns(CreateScreenMock().Object);
            windowImpl.Setup(x => x.CreatePopup()).Returns(() => CreatePopupMock(windowImpl.Object).Object);
            windowImpl.Setup(x => x.Move(It.IsAny<PixelPoint>())).Callback<PixelPoint>(x =>
            {
                windowImpl.Setup(w => w.Position).Returns(x);
                windowImpl.Object.PositionChanged?.Invoke(x);
            });
            windowImpl.Setup(x => x.PointToScreen(It.IsAny<Point>())).Returns<Point>(p => PixelPoint.FromPoint(p, 1) + windowImpl.Object.Position);
            windowImpl.Setup(x => x.PointToClient(It.IsAny<PixelPoint>())).Returns<PixelPoint>(p => (p - windowImpl.Object.Position).ToPoint(1));
            windowImpl.Setup(x => x.Resize(It.IsAny<Size>(), It.IsAny<WindowResizeReason>())).Callback<Size, WindowResizeReason>((x, y) =>
            {
                var constrained = x.Constrain(s_screenSize);
                if (constrained != clientSize)
                {
                    clientSize = constrained;
                    windowImpl.Object.Resized?.Invoke(clientSize, y);
                }
            });
            windowImpl.Setup(x => x.Show(true, It.IsAny<bool>())).Callback(() =>
            {
                windowImpl.Object.Resized?.Invoke(windowImpl.Object.ClientSize, WindowResizeReason.Unspecified);
                windowImpl.Object.Activated?.Invoke();
            });
            return windowImpl;
        }

        public static Mock<IPopupImpl> CreatePopupMock(IWindowBaseImpl parent)
        {
            var popupImpl = new Mock<IPopupImpl>();
            var clientSize = new Size();
            var position = new PixelPoint();
            popupImpl.SetupAllProperties();
            popupImpl.Setup(x => x.ClientSize).Returns(() => clientSize);
            popupImpl.Setup(x => x.MaxAutoSizeHint).Returns(s_screenSize);
            popupImpl.Setup(x => x.DesktopScaling).Returns(1);
            popupImpl.Setup(x => x.RenderScaling).Returns(1);
            popupImpl.Setup(x => x.Position).Returns(() => position);
            popupImpl.Setup(x => x.PointToScreen(It.IsAny<Point>())).Returns<Point>(p => PixelPoint.FromPoint(p, 1) + position);
            popupImpl.Setup(x => x.PointToClient(It.IsAny<PixelPoint>())).Returns<PixelPoint>(p => (p - position).ToPoint(1));
            popupImpl.Setup(r => r.TryGetFeature(It.IsAny<Type>())).Returns((object?)null);
            return popupImpl;
        }

        public static Mock<IScreenImpl> CreateScreenMock()
        {
            var screenImpl = new Mock<IScreenImpl>();
            var bounds = new PixelRect(0, 0, (int)s_screenSize.Width, (int)s_screenSize.Height);
            var screen = new MockScreen(96, bounds, bounds, true);
            screenImpl.Setup(x => x.AllScreens).Returns(new[] { screen });
            screenImpl.Setup(x => x.ScreenCount).Returns(1);
            return screenImpl;
        }

        public IWindowImpl CreateWindow()
        {
            if (_windowImpl != null) return _windowImpl();
            var mock = CreateWindowMock();
            if (_popupImpl != null)
                mock.Setup(x => x.CreatePopup()).Returns(() => _popupImpl(mock.Object));
            return mock.Object;
        }

        public ITopLevelImpl CreateEmbeddableTopLevel() => CreateWindow();
        public IWindowImpl CreateEmbeddableWindow() => CreateWindow();
        public ITrayIconImpl? CreateTrayIcon() => _trayIconImpl?.Invoke();
        public void GetWindowsZOrder(ReadOnlySpan<IWindowImpl> windows, Span<long> zOrder) => zOrder.Clear();
    }

    public class HeadlessUnitTestApplication : Application
    {
        public HeadlessUnitTestApplication()
        {
            Styles.Add(new SimpleTheme());
        }

        public static Scope Start(AvaloniaHeadlessPlatformOptions? options = null)
        {
            var scope = AvaloniaLocator.EnterScope();
            var oldCtx = SynchronizationContext.Current;
            if (FerroNative.IsAvailable)
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.Skia, FerroThemeKind.Simple);
            AppBuilder.Configure<HeadlessUnitTestApplication>()
                .UseHeadless(options ?? new AvaloniaHeadlessPlatformOptions())
                .SetupUnsafe();
            return new Scope(scope, oldCtx);
        }

        public sealed class Scope(IDisposable locatorScope, SynchronizationContext? oldContext) : IDisposable
        {
            public void RunJobs(DispatcherPriority? priority = null)
                => Dispatcher.UIThread.RunJobs(priority);

            public void Dispose()
            {
                if (Dispatcher.UIThread.CheckAccess())
                    Dispatcher.UIThread.RunJobs();
                locatorScope.Dispose();
                SynchronizationContext.SetSynchronizationContext(oldContext);
            }
        }
    }

    public class TestPlatformSettings(PlatformThemeVariant themeVariant) : DefaultPlatformSettings
    {
        private PlatformColorValues _colorValues = new() { ThemeVariant = themeVariant };
        public override PlatformColorValues GetColorValues() => _colorValues;
        public PlatformThemeVariant ThemeVariant
        {
            get => _colorValues.ThemeVariant;
            set => SetColorValues(new PlatformColorValues
            {
                ThemeVariant = value,
                ContrastPreference = _colorValues.ContrastPreference,
                AccentColor1 = _colorValues.AccentColor1,
                AccentColor2 = _colorValues.AccentColor2,
                AccentColor3 = _colorValues.AccentColor3,
            });
        }
        public void SetColorValues(PlatformColorValues colorValues)
        {
            _colorValues = colorValues;
            OnColorValuesChanged(colorValues);
        }
    }

    public class TestFontManager : IFontManagerImpl
    {
        private const string DefaultFamily = "avares://Avalonia.Fonts.Inter/Assets#Inter";
        public int TryCreateGlyphTypefaceCount { get; private set; }
        public string GetDefaultFontFamilyName() => DefaultFamily;
        string[] IFontManagerImpl.GetInstalledFontFamilyNames(bool checkForUpdates) => new[] { DefaultFamily };
        public bool TryMatchCharacter(int codepoint, FontStyle fontStyle, FontWeight fontWeight, FontStretch fontStretch,
            string? familyName, CultureInfo? culture, out IPlatformTypeface platformTypeface)
        {
            platformTypeface = null!;
            return false;
        }
        public virtual bool TryCreateGlyphTypeface(string familyName, FontStyle style, FontWeight weight,
            FontStretch stretch, [NotNullWhen(true)] out IPlatformTypeface? platformTypeface)
        {
            platformTypeface = null;
            TryCreateGlyphTypefaceCount++;
            return false;
        }
        public virtual bool TryCreateGlyphTypeface(Stream stream, FontSimulations fontSimulations,
            [NotNullWhen(true)] out IPlatformTypeface? platformTypeface)
        {
            platformTypeface = null;
            TryCreateGlyphTypefaceCount++;
            return false;
        }
        public bool TryGetFamilyTypefaces(string familyName, [NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces)
        {
            familyTypefaces = null;
            return false;
        }
    }

    /// <summary>The clock of FerroUI a test advances itself: the roots of the test have it.</summary>
    internal class MockGlobalClock
    {
        internal static bool IsUsed;
        private TimeSpan _now;
        public PlayState PlayState { get; set; } = PlayState.Run;
        public void Pulse(TimeSpan systemTime)
        {
            FerroNative.Check(FerroImports.AnimationClockAdvance((systemTime - _now).TotalSeconds));
            _now = systemTime;
        }
    }

    public static class DispatcherTimerUtils
    {
        public static void ForceFire(this DispatcherTimer timer)
        {
            Dispatcher.UIThread.RunJobs();
        }
    }
}

namespace Avalonia.Markup.Data
{
    internal static class _CompatNamespaceMarker { }
}

namespace Nito.AsyncEx
{
    internal static class _CompatNamespaceMarker { }
}
