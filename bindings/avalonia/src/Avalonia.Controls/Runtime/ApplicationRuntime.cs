#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public partial class Application
    {
        private static Application? s_current;
        private IResourceDictionary? _resources;
        private Styles? _styles;

        public Application()
        {
            s_current = this;
            FerroAppResourceRegistry.GlobalLookup = (key, theme) =>
            {
                if (TryGetResource(key, theme, out var v)) return (true, v);
                return (false, null);
            };
        }

        public static Application? Current => s_current;
        public IApplicationLifetime? ApplicationLifetime { get; set; }
        public Styles Styles => _styles ??= new Styles();
        public IResourceDictionary Resources { get => _resources ??= new ResourceDictionary(); set => _resources = value; }

        public ThemeVariant? RequestedThemeVariant
        {
            get => GetValue(RequestedThemeVariantProperty);
            set
            {
                SetValue(RequestedThemeVariantProperty, value);
                if (value != null && FerroNative.IsAvailable)
                {
                    FerroBackendHost.SetThemeVariant(value == ThemeVariant.Dark);
                }
                ActualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
            }
        }

        public ThemeVariant ActualThemeVariant => RequestedThemeVariant ?? ThemeVariant.Light;
        public event EventHandler? ActualThemeVariantChanged;

        public virtual void Initialize() { }
        public virtual void OnFrameworkInitializationCompleted() { }
        public virtual void RegisterServices() { }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (_resources != null && _resources.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            if (_styles != null && _styles.TryGetResource(key, theme ?? ActualThemeVariant, out value))
                return true;
            value = null;
            return false;
        }
    }

    public sealed partial class AppBuilder
    {
        private readonly Func<Application> _appFactory;
        private readonly List<Action<AppBuilder>> _afterSetup = new();
        private readonly List<Action<AppBuilder>> _afterPlatform = new();
        private readonly List<Action<AppBuilder>> _afterApp = new();
        private Action? _windowingInit;
        private Action? _renderingInit;
        private Action? _runtimePlatformInit;
        private string? _windowingName;
        private string? _renderingName;
        private string? _runtimePlatformName;
        private Application? _instance;
        private bool _isSetup;

        private AppBuilder(Func<Application> appFactory)
        {
            _appFactory = appFactory;
        }

        public Application? Instance => _instance;
        public Action? WindowingSubsystemInitializer => _windowingInit;
        public string? WindowingSubsystemName => _windowingName;
        public Action? RenderingSubsystemInitializer => _renderingInit;
        public string? RenderingSubsystemName => _renderingName;
        public Action? RuntimePlatformServicesInitializer => _runtimePlatformInit;
        public string? RuntimePlatformServicesName => _runtimePlatformName;

        public static AppBuilder Configure<TApp>() where TApp : Application, new()
            => new(() => new TApp());

        public static AppBuilder Configure<TApp>(Func<TApp> appFactory) where TApp : Application
            => new(() => appFactory());

        public AppBuilder UseWindowingSubsystem(Action initializer, string name = "")
        {
            _windowingInit = initializer;
            _windowingName = name;
            return this;
        }

        public AppBuilder UseRenderingSubsystem(Action initializer, string name = "")
        {
            _renderingInit = initializer;
            _renderingName = name;
            return this;
        }

        public AppBuilder UseRuntimePlatformSubsystem(Action initializer, string name = "")
        {
            _runtimePlatformInit = initializer;
            _runtimePlatformName = name;
            return this;
        }

        public AppBuilder UseStandardRuntimePlatformSubsystem()
        {
            _runtimePlatformName = "FerroUI.RuntimePlatform";
            return this;
        }

        public AppBuilder AfterSetup(Action<AppBuilder> callback) { _afterSetup.Add(callback); return this; }
        public AppBuilder AfterPlatformServicesSetup(Action<AppBuilder> callback) { _afterPlatform.Add(callback); return this; }
        public AppBuilder AfterApplicationSetup(Action<AppBuilder> callback) { _afterApp.Add(callback); return this; }
        public AppBuilder ConfigureFonts(Action<Media.FontManager> action) => this;

        public AppBuilder SetupWithoutStarting() => SetupWithLifetime(null);

        public AppBuilder SetupWithLifetime(IApplicationLifetime? lifetime)
        {
            if (_isSetup) return this;
            _isSetup = true;

            _runtimePlatformInit?.Invoke();
            _windowingInit?.Invoke();
            _renderingInit?.Invoke();

            // Initialize FerroUI native backend with configured windowing/renderer/theme
            FerroBackendHost.Initialize();

            foreach (var cb in _afterPlatform) cb(this);

            _instance = _appFactory();
            _instance.RegisterServices();
            _instance.ApplicationLifetime = lifetime;
            _instance.Initialize();

            foreach (var cb in _afterApp) cb(this);
            foreach (var cb in _afterSetup) cb(this);

            _instance.OnFrameworkInitializationCompleted();
            return this;
        }

        public void Start(AppMainDelegate main, string[] args)
        {
            SetupWithoutStarting();
            main(_instance!, args);
        }
    }

    public static partial class ClassicDesktopStyleApplicationLifetimeExtensions
    {
        public static AppBuilder SetupWithClassicDesktopLifetime(
            this AppBuilder builder,
            string[] args,
            Action<IClassicDesktopStyleApplicationLifetime>? lifetimeBuilder = null)
        {
            var lifetime = new ClassicDesktopStyleApplicationLifetime { Args = args };
            lifetimeBuilder?.Invoke(lifetime);
            builder.SetupWithLifetime(lifetime);
            return builder;
        }

        public static int StartWithClassicDesktopLifetime(
            this AppBuilder builder,
            string[] args,
            Action<IClassicDesktopStyleApplicationLifetime>? lifetimeBuilder = null)
        {
            var lifetime = new ClassicDesktopStyleApplicationLifetime { Args = args };
            lifetimeBuilder?.Invoke(lifetime);
            builder.SetupWithLifetime(lifetime);
            return lifetime.Start(args);
        }

        public static int StartWithClassicDesktopLifetime(
            this AppBuilder builder,
            string[] args,
            ShutdownMode shutdownMode)
        {
            return builder.StartWithClassicDesktopLifetime(args, lt => lt.ShutdownMode = shutdownMode);
        }
    }

    public static partial class LoggingExtensions
    {
        public static AppBuilder LogToTrace(this AppBuilder builder, Logging.LogEventLevel level = Logging.LogEventLevel.Warning, params string[] areas)
            => builder;
    }
}

namespace Avalonia.Controls.ApplicationLifetimes
{
    public partial class ClassicDesktopStyleApplicationLifetime
    {
        private readonly List<Window> _windows = new();
        private Window? _mainWindow;

        public string[]? Args { get; set; }
        public ShutdownMode ShutdownMode { get; set; }
        public IReadOnlyList<Window> Windows => _windows;
        public Window? MainWindow
        {
            get => _mainWindow;
            set
            {
                _mainWindow = value;
                if (value != null && !_windows.Contains(value))
                    _windows.Add(value);
            }
        }

        private int _exitCode;

        public int Start() => Start(Args ?? Array.Empty<string>());

        public int Start(string[] args)
        {
            Args = args;
            Startup?.Invoke(this, new ControlledApplicationLifetimeStartupEventArgs(args));
            if (_mainWindow != null)
            {
                if (FerroNative.IsAvailable && FerroBackendHost.ActiveWindowing != FerroWindowingBackend.Headless)
                {
                    _mainWindow.PrepareForDisplay(showWindowNow: false);
                    FerroBackendHost.RunDesktopLoop(_mainWindow.FerroHandle);
                }
                else
                {
                    _mainWindow.Show();
                }
            }
            return _exitCode;
        }

        public void Shutdown(int exitCode = 0) => TryShutdown(exitCode);

        public bool TryShutdown(int exitCode = 0)
        {
            var req = new ShutdownRequestedEventArgs();
            ShutdownRequested?.Invoke(this, req);
            if (req.Cancel) return false;
            _exitCode = exitCode;
            if (FerroNative.IsAvailable)
                FerroBackendHost.StopDesktopLoop();
            Exit?.Invoke(this, new ControlledApplicationLifetimeExitEventArgs(exitCode));
            return true;
        }

        public void Dispose() { }
    }

    public partial class SingleViewApplicationLifetime
    {
        public Control? MainView { get; set; }
    }
}
