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
        private Controls.Templates.DataTemplates? _dataTemplates;
        private Action<IReadOnlyList<IStyle>>? _globalStylesAdded;
        private Action<IReadOnlyList<IStyle>>? _globalStylesRemoved;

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
        public Styles Styles => _styles ??= new Styles(this);
        public Controls.Templates.DataTemplates DataTemplates => _dataTemplates ??= new Controls.Templates.DataTemplates();
        bool Controls.Templates.IDataTemplateHost.IsDataTemplatesInitialized => _dataTemplates != null;

        public IResourceDictionary Resources
        {
            get => _resources ??= new ResourceDictionary(this);
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                _resources?.RemoveOwner(this);
                _resources = value;
                _resources?.AddOwner(this);
            }
        }

        public event EventHandler<ResourcesChangedEventArgs>? ResourcesChanged;

        event Action<IReadOnlyList<IStyle>>? IGlobalStyles.GlobalStylesAdded
        {
            add => _globalStylesAdded += value;
            remove => _globalStylesAdded -= value;
        }

        event Action<IReadOnlyList<IStyle>>? IGlobalStyles.GlobalStylesRemoved
        {
            add => _globalStylesRemoved += value;
            remove => _globalStylesRemoved -= value;
        }

        bool IStyleHost.IsStylesInitialized => _styles != null;
        IStyleHost? IStyleHost.StylingParent => null;
        void IStyleHost.StylesAdded(IReadOnlyList<IStyle> styles)
        {
            _globalStylesAdded?.Invoke(styles);
            TopLevel.ForEachRoot(root => ((IStyleHost)root).StylesAdded(styles));
        }

        void IStyleHost.StylesRemoved(IReadOnlyList<IStyle> styles)
        {
            _globalStylesRemoved?.Invoke(styles);
            TopLevel.ForEachRoot(root => ((IStyleHost)root).StylesRemoved(styles));
        }
        void IResourceHost.NotifyHostedResourcesChanged(ResourcesChangedEventArgs e) => ResourcesChanged?.Invoke(this, e);
        bool IResourceNode.HasResources => (_resources != null && _resources.HasResources) || (_styles != null && ((IResourceNode)_styles).HasResources);

        public ThemeVariant? RequestedThemeVariant
        {
            get => GetValue(RequestedThemeVariantProperty);
            set
            {
                SetValue(RequestedThemeVariantProperty, value);
                if (value != null && FerroNative.IsAvailable) FerroBackendHost.SetThemeVariant(IsDark(value));
                ActualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
                TopLevel.OnApplicationThemeVariantChanged();
            }
        }

        /// <summary>Whether a variant is the dark one or comes from it.</summary>
        private static bool IsDark(ThemeVariant? variant)
        {
            for (; variant != null; variant = variant.InheritVariant)
                if (variant == ThemeVariant.Dark) return true;
            return false;
        }

        public ThemeVariant ActualThemeVariant => RequestedThemeVariant is { } requested && requested != ThemeVariant.Default ? requested : ThemeVariant.Light;
        public event EventHandler? ActualThemeVariantChanged;

        public virtual void Initialize() { }
        public virtual void OnFrameworkInitializationCompleted() { }
        public virtual void RegisterServices() { }

        public Platform.IPlatformSettings PlatformSettings => Platform.DefaultPlatformSettings.Current;

        public static readonly StyledProperty<object> DataContextProperty =
            StyledElement.DataContextProperty.AddOwner<Application>();

        public static readonly DirectProperty<Application, string> NameProperty =
            AvaloniaProperty.RegisterDirect<Application, string>(
                nameof(Name),
                static o => o.Name,
                static (o, v) => o.Name = v);

        private string? _name;

        public object? DataContext
        {
            get => GetValue(DataContextProperty);
            set => SetValue(DataContextProperty, value!);
        }

        public string? Name
        {
            get => _name;
            set
            {
                if (string.Equals(_name, value, StringComparison.Ordinal)) return;
                var old = _name;
                _name = value;
                RaisePropertyChanged(NameProperty, old!, value!);
            }
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            var effective = theme ?? ActualThemeVariant;
            if (_resources != null && _resources.TryGetResource(key, effective, out value))
                return true;
            if (_styles != null && _styles.TryGetResource(key, effective, out value))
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
            // What follows an await goes on in this thread.
            Avalonia.Threading.AvaloniaSynchronizationContext.InstallIfNeeded();
            FerroNative.PostFailed ??= static e => Threading.Dispatcher.UIThread.Post(() => System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e), Threading.DispatcherPriority.Send);
            Threading.Dispatcher.UIThread.PlaceAll();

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
            lifetime.HearWindows();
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
            lifetime.HearWindows();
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
        {
            Logging.Logger.Sink = new DelegateLogSink(
                msg => System.Diagnostics.Debug.WriteLine(msg),
                level,
                areas);
            return builder;
        }

        public static AppBuilder LogToTrace(this AppBuilder builder, LogToTraceAreaVerbosity verbosityCallback)
        {
            if (verbosityCallback is null) throw new ArgumentNullException(nameof(verbosityCallback));
            Logging.Logger.Sink = new DelegateLogSink(
                msg => System.Diagnostics.Debug.WriteLine(msg),
                verbosityCallback);
            return builder;
        }

        public static AppBuilder LogToDelegate(this AppBuilder builder, Action<string> logCallback, Logging.LogEventLevel level = Logging.LogEventLevel.Warning, params string[] areas)
        {
            if (logCallback is null) throw new ArgumentNullException(nameof(logCallback));
            Logging.Logger.Sink = new DelegateLogSink(logCallback, level, areas);
            return builder;
        }

        public static AppBuilder LogToDelegate(this AppBuilder builder, Action<string> logCallback, LogToTraceAreaVerbosity verbosityCallback)
        {
            if (logCallback is null) throw new ArgumentNullException(nameof(logCallback));
            if (verbosityCallback is null) throw new ArgumentNullException(nameof(verbosityCallback));
            Logging.Logger.Sink = new DelegateLogSink(logCallback, verbosityCallback);
            return builder;
        }

        private sealed class DelegateLogSink : Logging.ILogSink
        {
            private readonly Action<string> _callback;
            private readonly Logging.LogEventLevel _level;
            private readonly HashSet<string>? _areas;
            private readonly LogToTraceAreaVerbosity? _verbosity;

            public DelegateLogSink(Action<string> callback, Logging.LogEventLevel level, string[]? areas)
            {
                _callback = callback;
                _level = level;
                _areas = areas != null && areas.Length > 0 ? new HashSet<string>(areas, StringComparer.Ordinal) : null;
            }

            public DelegateLogSink(Action<string> callback, LogToTraceAreaVerbosity verbosity)
            {
                _callback = callback;
                _verbosity = verbosity;
            }

            public bool IsEnabled(Logging.LogEventLevel level, string area)
            {
                if (_verbosity != null)
                    return level >= _verbosity(area);
                return level >= _level && (_areas == null || _areas.Contains(area));
            }

            public void Log(Logging.LogEventLevel level, string area, object? source, string messageTemplate)
            {
                if (!IsEnabled(level, area)) return;
                _callback($"[{area}] {messageTemplate}");
            }

            public void Log(Logging.LogEventLevel level, string area, object? source, string messageTemplate, params object?[] propertyValues)
            {
                if (!IsEnabled(level, area)) return;
                _callback($"[{area}] {Format(messageTemplate, propertyValues)}");
            }

            private static string Format(string template, object?[] values)
            {
                if (values == null || values.Length == 0) return template;
                var sb = new System.Text.StringBuilder();
                int idx = 0, valIdx = 0;
                while (idx < template.Length)
                {
                    int open = template.IndexOf('{', idx);
                    if (open < 0) { sb.Append(template, idx, template.Length - idx); break; }
                    sb.Append(template, idx, open - idx);
                    int close = template.IndexOf('}', open);
                    if (close < 0) { sb.Append(template, open, template.Length - open); break; }
                    if (valIdx < values.Length) sb.Append(values[valIdx++]);
                    idx = close + 1;
                }
                return sb.ToString();
            }
        }
    }
}

namespace Avalonia.Controls.ApplicationLifetimes
{
    public partial class ClassicDesktopStyleApplicationLifetime
    {
        private readonly Avalonia.Collections.AvaloniaList<Window> _windows = new();
        private System.Threading.CancellationTokenSource? _running;
        private IDisposable? _opens, _closes;
        private int _exitCode;
        private bool _isShuttingDown;

        public string[]? Args { get; set; }
        public ShutdownMode ShutdownMode { get; set; }
        public IReadOnlyList<Window> Windows => _windows;
        public Window? MainWindow { get; set; }

        /// <summary>The windows that are open, from before the application makes its first one.</summary>
        internal void HearWindows()
        {
            _opens ??= Window.WindowOpenedEvent.AddClassHandler<Window>((window, _) => { if (!_windows.Contains(window)) _windows.Add(window); });
            _closes ??= Window.WindowClosedEvent.AddClassHandler<Window>((window, _) =>
            {
                _windows.Remove(window);
                if (_isShuttingDown) return;
                if (ShutdownMode == ShutdownMode.OnLastWindowClose ? _windows.Count == 0 : ShutdownMode == ShutdownMode.OnMainWindowClose && ReferenceEquals(window, MainWindow)) TryShutdown();
            });
        }

        public int Start() => Start(Args ?? Array.Empty<string>());

        public int Start(string[] args)
        {
            Args = args;
            HearWindows();
            Startup?.Invoke(this, new ControlledApplicationLifetimeStartupEventArgs(args));
            var running = _running = new System.Threading.CancellationTokenSource();
            MainWindow?.Show();
            Threading.Dispatcher.UIThread.MainLoop(running.Token);
            return Environment.ExitCode = _exitCode;
        }

        public void Shutdown(int exitCode = 0) => Shutdown(new ShutdownRequestedEventArgs(), isForced: true, exitCode);
        public bool TryShutdown(int exitCode = 0) => Shutdown(new ShutdownRequestedEventArgs(), isForced: false, exitCode);

        private bool Shutdown(ShutdownRequestedEventArgs request, bool isForced, int exitCode)
        {
            if (!isForced)
            {
                ShutdownRequested?.Invoke(this, request);
                if (request.Cancel) return false;
                if (_isShuttingDown) throw new InvalidOperationException("The application is already shutting down.");
            }
            _exitCode = exitCode;
            _isShuttingDown = true;
            bool isCanceled = false;
            try
            {
                // A window over another one closes with it.
                foreach (var window in new List<Window>(_windows))
                    if (window.Owner is null) window.Close(WindowCloseReason.ApplicationShutdown, isForced || ShutdownMode == ShutdownMode.OnMainWindowClose && window != MainWindow);
                if (!isForced && _windows.Count > 0)
                {
                    isCanceled = request.Cancel = true;
                    return false;
                }
                var exit = new ControlledApplicationLifetimeExitEventArgs(exitCode);
                Exit?.Invoke(this, exit);
                _exitCode = exit.ApplicationExitCode;
            }
            finally
            {
                _isShuttingDown = false;
                if (!isCanceled)
                {
                    _running?.Cancel();
                    _running = null;
                    Threading.Dispatcher.UIThread.InvokeShutdown();
                }
            }
            return true;
        }

        public void Dispose()
        {
            _opens?.Dispose();
            _closes?.Dispose();
            _opens = _closes = null;
        }
    }

    public partial class SingleViewApplicationLifetime
    {
        public Control? MainView { get; set; }
    }
}

namespace Avalonia.Controls
{
    public static partial class DesktopApplicationExtensions
    {
        public static void Run(this Application app, Avalonia.Input.ICloseable closable)
        {
            if (app is null) throw new ArgumentNullException(nameof(app));
            if (closable is null) throw new ArgumentNullException(nameof(closable));
        }

        public static void Run(this Application app, Window mainWindow)
        {
            if (app is null) throw new ArgumentNullException(nameof(app));
            if (mainWindow is null) throw new ArgumentNullException(nameof(mainWindow));
            mainWindow.Show();
        }

        public static void Run(this Application app, System.Threading.CancellationToken token)
        {
            if (app is null) throw new ArgumentNullException(nameof(app));
        }

        public static void RunWithMainWindow<TWindow>(this Application app) where TWindow : Window, new()
        {
            if (app is null) throw new ArgumentNullException(nameof(app));
            app.Run(new TWindow());
        }
    }
}
