#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public partial class Application : IResourceListener
    {
        private static Application? s_current;
        private IResourceDictionary? _resources;
        private Styles? _styles;
        private Controls.Templates.DataTemplates? _dataTemplates;
        private Action<IReadOnlyList<IStyle>>? _globalStylesAdded;
        private Action<IReadOnlyList<IStyle>>? _globalStylesRemoved;
        private EventHandler? _actualThemeVariantChanged;
        private EventHandler<ResourcesChangedEventArgs>? _resourcesChanged;
        private int _watched;

        public unsafe Application()
        {
            s_current = this;
            NativeResources.Application = static () => s_current;
            FerroElementBridge.Call(() => FerroImports.Application((void*)NativeAddress));
        }

        public static Application? Current => s_current;
        /// <summary>The styles of the application, which FerroUI has after those of its theme.</summary>
        public Styles Styles
        {
            get
            {
                if (_styles != null) return _styles;
                _styles = new Styles();
                FerroNative.Check(FerroImports.ApplicationStyles(_styles.FerroHandle));
                return _styles;
            }
        }
        public Controls.Templates.DataTemplates DataTemplates => _dataTemplates ??= new Controls.Templates.DataTemplates();
        bool Controls.Templates.IDataTemplateHost.IsDataTemplatesInitialized => _dataTemplates != null;

        public IResourceDictionary Resources
        {
            get => _resources ??= NativeResources.Give<IResourceDictionary>(this, new ResourceDictionary());
            set { if (!ReferenceEquals(_resources, value)) _resources = NativeResources.Give(this, value); }
        }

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
        void IStyleHost.StylesAdded(IReadOnlyList<IStyle> styles) => _globalStylesAdded?.Invoke(styles);
        void IStyleHost.StylesRemoved(IReadOnlyList<IStyle> styles) => _globalStylesRemoved?.Invoke(styles);
        void IResourceHost.NotifyHostedResourcesChanged(ResourcesChangedEventArgs e) => NativeResources.Notify(this);
        bool IResourceNode.HasResources => NativeResources.Has(this);
        public bool TryGetResource(object key, ThemeVariant? theme, out object? value) => NativeResources.Find(this, 1, key, theme, out value);

        public event EventHandler<ResourcesChangedEventArgs>? ResourcesChanged
        {
            add { NativeResources.Watch(this, NativeResources.Changed, ref _watched); _resourcesChanged += value; }
            remove => _resourcesChanged -= value;
        }

        public event EventHandler? ActualThemeVariantChanged
        {
            add { NativeResources.Watch(this, NativeResources.Variant, ref _watched); _actualThemeVariantChanged += value; }
            remove => _actualThemeVariantChanged -= value;
        }

        void IResourceListener.Told(int what, int number)
        {
            if (what == NativeResources.Changed) _resourcesChanged?.Invoke(this, new(number));
            else _actualThemeVariantChanged?.Invoke(this, EventArgs.Empty);
        }

        public ThemeVariant? RequestedThemeVariant
        {
            get => GetValue(RequestedThemeVariantProperty);
            set => SetValue(RequestedThemeVariantProperty, value);
        }

        public unsafe ThemeVariant ActualThemeVariant => ThemeVariant.Of(FerroImports.VariantOf((void*)NativeAddress)) ?? ThemeVariant.Light;

        public Platform.IPlatformSettings PlatformSettings => Platform.DefaultPlatformSettings.Current;

        private string? _name;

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

