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

    internal static class FerroPlatform
    {
        /// <summary>Closes a window for the end of the application.</summary>
        public static void CloseCore(this Window window, WindowCloseReason reason, bool isProgrammatic, bool ignoreCancel) => window.Close(reason, ignoreCancel);

        /// <summary>FerroUI as the platform of an application, with its own drawing and text where the application names none.</summary>
        public static AppBuilder UseFerroWindowing(this AppBuilder builder, FerroWindowingBackend windowing, string name)
        {
            FerroBackendHost.ConfiguredWindowing = windowing;
            if (builder.RenderingSubsystemInitializer is null) builder.UseRenderingSubsystem(static () => { }, "FerroUI.AutoRenderer");
            if (builder.TextShapingSubsystemInitializer is null) builder.UseTextShapingSubsystem(static () => { }, "HarfBuzz");
            return builder.UseStandardRuntimePlatformSubsystem().UseWindowingSubsystem(() => Start(windowing), name);
        }

        private static void Start(FerroWindowingBackend windowing)
        {
            FerroBackendHost.Initialize(windowing);
            // What follows an await goes on in this thread.
            Threading.AvaloniaSynchronizationContext.InstallIfNeeded();
            FerroNative.PostFailed ??= static e => Threading.Dispatcher.UIThread.Post(() => System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(e), Threading.DispatcherPriority.Send);
        }
    }
}

namespace Avalonia.Controls.ApplicationLifetimes
{
    public partial class SingleViewApplicationLifetime
    {
        public Control? MainView { get; set; }
    }
}

