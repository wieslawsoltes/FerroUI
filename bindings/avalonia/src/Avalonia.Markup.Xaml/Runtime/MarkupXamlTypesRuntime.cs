#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Data.Core;
using Avalonia.Markup.Xaml.Diagnostics;
using Avalonia.Markup.Xaml.XamlIl.Runtime;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Metadata;
using Avalonia.Platform;
using Avalonia.Styling;

namespace Avalonia.Markup.Xaml
{
    public partial class XamlLoadException
    {
        public XamlLoadException() { }
        public XamlLoadException(string message) : base(message) { }
        public XamlLoadException(string message, Exception innerException) : base(message, innerException) { }
    }

    public partial class RuntimeXamlDiagnostic
    {
        public RuntimeXamlDiagnostic(string Id, RuntimeXamlDiagnosticSeverity Severity, string Title, int? LineNumber, int? LinePosition)
        {
            this.Id = Id;
            this.Severity = Severity;
            this.Title = Title;
            this.LineNumber = LineNumber;
            this.LinePosition = LinePosition;
        }

        protected internal RuntimeXamlDiagnostic() { }

        public string? Document { get; set; }
        protected virtual Type EqualityContract => typeof(RuntimeXamlDiagnostic);
        public string Id { get; init; } = string.Empty;
        public int? LineNumber { get; init; }
        public int? LinePosition { get; init; }
        public RuntimeXamlDiagnosticSeverity Severity { get; init; }
        public string Title { get; init; } = string.Empty;

        public void Deconstruct(out string Id, out RuntimeXamlDiagnosticSeverity Severity, out string Title, out int? LineNumber, out int? LinePosition)
        {
            Id = this.Id;
            Severity = this.Severity;
            Title = this.Title;
            LineNumber = this.LineNumber;
            LinePosition = this.LinePosition;
        }

        public virtual bool Equals(RuntimeXamlDiagnostic? other)
            => other != null && Id == other.Id && Severity == other.Severity && Title == other.Title
               && LineNumber == other.LineNumber && LinePosition == other.LinePosition && Document == other.Document;

        public override bool Equals(object? obj) => Equals(obj as RuntimeXamlDiagnostic);
        public override int GetHashCode() => HashCode.Combine(Id, Severity, Title, LineNumber, LinePosition, Document);
        public override string ToString() => $"{Severity} {Id}: {Title}";
        public static bool operator ==(RuntimeXamlDiagnostic? left, RuntimeXamlDiagnostic? right) => Equals(left, right);
        public static bool operator !=(RuntimeXamlDiagnostic? left, RuntimeXamlDiagnostic? right) => !Equals(left, right);
    }
}

namespace Avalonia.Markup.Xaml.Converters
{
    public partial class PointsListTypeConverter
    {
        public PointsListTypeConverter() { }

        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
        {
            if (value is string s)
                return ParsePoints(s);
            return base.ConvertFrom(context, culture, value);
        }

        internal static Points ParsePoints(string s)
        {
            var result = new Points();
            if (string.IsNullOrWhiteSpace(s)) return result;
            var tokens = s.Split(new[] { ' ', ',', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
            if ((tokens.Length & 1) != 0)
                throw new FormatException($"Invalid points list '{s}': odd number of coordinates.");
            for (int i = 0; i < tokens.Length; i += 2)
            {
                double x = double.Parse(tokens[i], CultureInfo.InvariantCulture);
                double y = double.Parse(tokens[i + 1], CultureInfo.InvariantCulture);
                result.Add(new Point(x, y));
            }
            return result;
        }
    }

    public partial class AvaloniaPropertyTypeConverter
    {
        public AvaloniaPropertyTypeConverter() { }

        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
        {
            if (value is not string raw)
                return base.ConvertFrom(context, culture, value);

            var text = raw.Trim();
            if (text.StartsWith('(') && text.EndsWith(')') && text.Length >= 2)
                text = text[1..^1].Trim();

            if (text.StartsWith("Classes.", StringComparison.Ordinal))
                return StyledElement.GetOrCreateClassProperty(text["Classes.".Length..]);

            var typeResolver = context?.GetService(typeof(IXamlTypeResolver)) as IXamlTypeResolver;
            var parentStack = context?.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider;

            int dot = text.LastIndexOf('.');
            if (dot > 0)
            {
                var ownerName = text[..dot].Trim();
                var propName = text[(dot + 1)..].Trim();
                var ownerType = ResolveType(ownerName, typeResolver);
                if (ownerType == null)
                    throw new XamlLoadException($"Could not find type '{ownerName}'.");
                var prop = FindPropertyOnType(ownerType, propName);
                if (prop == null)
                    throw new XamlLoadException($"Could not find property '{ownerName}.{propName}'.");
                return prop;
            }
            else
            {
                Type? targetType = context?.GetService(typeof(ISetterTargetTypeProvider)) is ISetterTargetTypeProvider sttp
                    ? sttp.SetterTargetType
                    : null;
                if (targetType == null && parentStack?.Parents != null)
                {
                    foreach (var parent in parentStack.Parents)
                    {
                        if (parent is Style st && st.Selector?.TargetType != null)
                        {
                            targetType = st.Selector.TargetType;
                            break;
                        }
                        if (parent is ControlTheme ct && ct.TargetType != null)
                        {
                            targetType = ct.TargetType;
                            break;
                        }
                    }
                }
                if (targetType != null)
                {
                    var prop = FindPropertyOnType(targetType, text);
                    if (prop != null) return prop;
                    throw new XamlLoadException($"Could not find property '{targetType.Name}.{text}'.");
                }
                var fallbackProp = FindPropertyOnType(typeof(Control), text);
                if (fallbackProp != null) return fallbackProp;
                throw new XamlLoadException($"Could not find property '{text}'.");
            }
        }

        private static Type? ResolveType(string name, IXamlTypeResolver? resolver)
        {
            if (resolver != null)
            {
                try
                {
                    var resolved = resolver.Resolve(name);
                    if (resolved != null) return resolved;
                }
                catch { }
            }
            return FerroXamlEngine.FindTypeByShortNamePublic(name, null);
        }

        internal static AvaloniaProperty? FindPropertyOnType(Type ownerType, string propName)
        {
            RuntimeHelpers.RunClassConstructor(ownerType.TypeHandle);
            var reg = AvaloniaPropertyRegistry.Instance.FindRegistered(ownerType, propName);
            if (reg != null) return reg;
            for (var cur = ownerType; cur != null; cur = cur.BaseType)
            {
                RuntimeHelpers.RunClassConstructor(cur.TypeHandle);
                var fi = cur.GetField(propName + "Property", BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly);
                if (fi?.GetValue(null) is AvaloniaProperty ap)
                    return ap;
            }
            return null;
        }
    }

    public partial class ColorToBrushConverter
    {
        public ColorToBrushConverter() { }

        public static object? Convert(object? value, Type targetType)
        {
            return targetType == typeof(IBrush) && value is Color color ? new ImmutableSolidColorBrush(color) : value;
        }

        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
            => Convert(value, targetType);

        public static object? ConvertBack(object? value, Type targetType)
        {
            return targetType == typeof(Color) && value is ISolidColorBrush brush ? brush.Color : value;
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
            => ConvertBack(value, targetType);
    }

    public partial class AvaloniaUriTypeConverter
    {
        public AvaloniaUriTypeConverter() { }

        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
            => value is string s ? new Uri(s, UriKind.RelativeOrAbsolute) : base.ConvertFrom(context, culture, value);
    }

    public partial class BitmapTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => sourceType == typeof(string);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value) => new Media.Imaging.Bitmap(Open(context, (string)value));

        /// <summary>The file or the asset of an address in markup.</summary>
        internal static System.IO.Stream Open(ITypeDescriptorContext? context, string address)
        {
            var uri = new Uri(address, address.StartsWith('/') ? UriKind.Relative : UriKind.RelativeOrAbsolute);
            return uri is { IsAbsoluteUri: true, IsFile: true } ? System.IO.File.OpenRead(uri.LocalPath)
                : AssetLoader.Open(uri, (context?.GetService(typeof(IUriContext)) as IUriContext)?.BaseUri);
        }
    }

    public partial class IconTypeConverter
    {
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType) => sourceType == typeof(string);
        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
            => value is Media.Imaging.Bitmap bitmap ? new WindowIcon(bitmap) : new WindowIcon(BitmapTypeConverter.Open(context, (string)value));
    }

    public partial class FontFamilyTypeConverter
    {
        public FontFamilyTypeConverter() { }

        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
            => value is string s ? FontFamily.Parse(s) : base.ConvertFrom(context, culture, value);
    }

    public partial class TimeSpanTypeConverter
    {
        public TimeSpanTypeConverter() { }

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
        {
            if (value is string s)
            {
                var t = s.Trim();
                if (t.EndsWith("ms", StringComparison.OrdinalIgnoreCase) && double.TryParse(t[..^2], NumberStyles.Float, CultureInfo.InvariantCulture, out var ms))
                    return TimeSpan.FromMilliseconds(ms);
                if (t.EndsWith('s') && !t.Contains(':') && double.TryParse(t[..^1], NumberStyles.Float, CultureInfo.InvariantCulture, out var sec))
                    return TimeSpan.FromSeconds(sec);
                if (TimeSpan.TryParse(t, CultureInfo.InvariantCulture, out var ts))
                    return ts;
            }
            return base.ConvertFrom(context, culture, value);
        }
    }
}

namespace Avalonia.Markup.Xaml.Diagnostics
{
    public partial class XamlSourceInfo
    {
        private static readonly ConditionalWeakTable<object, XamlSourceInfo> s_objectInfo = new();
        private static readonly ConditionalWeakTable<IResourceDictionary, Dictionary<object, XamlSourceInfo>> s_resourceInfo = new();

        public XamlSourceInfo(int line, int column, string? filePath)
        {
            LineNumber = line;
            LinePosition = column;
            if (!string.IsNullOrEmpty(filePath))
            {
                if (Uri.TryCreate(filePath, UriKind.Absolute, out var abs)
                    && abs.Scheme is "avares" or "resm" or "http" or "https" or "file")
                {
                    SourceUri = abs;
                }
                else
                {
                    SourceUri = new UriBuilder("file", "") { Path = filePath }.Uri;
                }
            }
        }

        protected internal XamlSourceInfo() { }

        protected virtual Type EqualityContract => typeof(XamlSourceInfo);
        public int LineNumber { get; }
        public int LinePosition { get; }
        public Uri? SourceUri { get; }

        public static XamlSourceInfo? GetXamlSourceInfo(object obj)
        {
            if (obj is null) return null;
            return s_objectInfo.TryGetValue(obj, out var info) ? info : null;
        }

        public static XamlSourceInfo? GetXamlSourceInfo(IResourceDictionary dictionary, object key)
        {
            if (dictionary is null || key is null) return null;
            if (s_resourceInfo.TryGetValue(dictionary, out var map) && map.TryGetValue(key, out var info))
                return info;
            return null;
        }

        public static void SetXamlSourceInfo(object obj, XamlSourceInfo? info)
        {
            if (obj is null) return;
            s_objectInfo.Remove(obj);
            if (info != null) s_objectInfo.Add(obj, info);
        }

        public static void SetXamlSourceInfo(IResourceDictionary dictionary, object key, XamlSourceInfo? info)
        {
            if (dictionary is null || key is null) return;
            var map = s_resourceInfo.GetOrCreateValue(dictionary);
            if (info is null) map.Remove(key);
            else map[key] = info;
        }

        public virtual bool Equals(XamlSourceInfo? other)
            => other != null && LineNumber == other.LineNumber && LinePosition == other.LinePosition && Equals(SourceUri, other.SourceUri);

        public override bool Equals(object? obj) => Equals(obj as XamlSourceInfo);
        public override int GetHashCode() => HashCode.Combine(LineNumber, LinePosition, SourceUri);
        public override string ToString() => $"{SourceUri}({LineNumber},{LinePosition})";
        public static bool operator ==(XamlSourceInfo? left, XamlSourceInfo? right) => Equals(left, right);
        public static bool operator !=(XamlSourceInfo? left, XamlSourceInfo? right) => !Equals(left, right);
    }
}

namespace Avalonia.Markup.Xaml.MarkupExtensions
{
    public partial class On<TReturn>
    {
        private IReadOnlyList<string> _options = Array.Empty<string>();
        public On() { }
        [Content]
        public TReturn Content { get; set; } = default!;
        public IReadOnlyList<string> Options
        {
            get => _options;
            internal set => _options = value ?? Array.Empty<string>();
        }
    }

    public abstract partial class OnFormFactorExtensionBase<TReturn, TOn>
    {
        protected OnFormFactorExtensionBase() { }
        [MarkupExtensionDefaultOption]
        public TReturn Default { get; set; } = default!;
        [MarkupExtensionOption(FormFactorType.Desktop)]
        public TReturn Desktop { get; set; } = default!;
        [MarkupExtensionOption(FormFactorType.Mobile)]
        public TReturn Mobile { get; set; } = default!;
        [MarkupExtensionOption(FormFactorType.TV)]
        public TReturn TV { get; set; } = default!;

        public object ProvideValue() => Default!;
        void IAddChild<TOn>.AddChild(TOn child) { }
    }

    public sealed partial class OnFormFactorExtension
    {
        public OnFormFactorExtension() { }
        public OnFormFactorExtension(object defaultValue) { Default = defaultValue; }

        public static bool ShouldProvideOption(IServiceProvider? serviceProvider, FormFactorType option)
        {
            var actual = AvaloniaLocator.Current?.GetService<IRuntimePlatform>()?.GetRuntimeInfo().FormFactor ?? FormFactorType.Desktop;
            return actual == option;
        }
    }

    public sealed partial class OnFormFactorExtension<TReturn>
    {
        public OnFormFactorExtension() { }
        public OnFormFactorExtension(TReturn defaultValue) { Default = defaultValue; }

        public static bool ShouldProvideOption(IServiceProvider? serviceProvider, FormFactorType option)
            => OnFormFactorExtension.ShouldProvideOption(serviceProvider, option);
    }

    public abstract partial class OnPlatformExtensionBase<TReturn, TOn>
    {
        protected OnPlatformExtensionBase() { }
        [MarkupExtensionDefaultOption]
        public TReturn Default { get; set; } = default!;
        [MarkupExtensionOption("WINDOWS")]
        public TReturn Windows { get; set; } = default!;
        [MarkupExtensionOption("OSX")]
        public TReturn macOS { get; set; } = default!;
        [MarkupExtensionOption("LINUX")]
        public TReturn Linux { get; set; } = default!;
        [MarkupExtensionOption("ANDROID")]
        public TReturn Android { get; set; } = default!;
        [MarkupExtensionOption("IOS")]
        public TReturn iOS { get; set; } = default!;
        [MarkupExtensionOption("BROWSER")]
        public TReturn Browser { get; set; } = default!;

        public object ProvideValue() => Default!;
        void IAddChild<TOn>.AddChild(TOn child) { }
    }

    public sealed partial class OnPlatformExtension
    {
        public OnPlatformExtension() { }
        public OnPlatformExtension(object defaultValue) { Default = defaultValue; }

        public static bool ShouldProvideOption(string option)
        {
            if (string.IsNullOrEmpty(option)) return false;
            return option.ToUpperInvariant() switch
            {
                "WINDOWS" => OperatingSystem.IsWindows(),
                "OSX" or "MACOS" => OperatingSystem.IsMacOS(),
                "LINUX" => OperatingSystem.IsLinux(),
                "ANDROID" => OperatingSystem.IsAndroid(),
                "IOS" => OperatingSystem.IsIOS(),
                "BROWSER" => OperatingSystem.IsBrowser(),
                _ => false,
            };
        }
    }

    public sealed partial class OnPlatformExtension<TReturn>
    {
        public OnPlatformExtension() { }
        public OnPlatformExtension(TReturn defaultValue) { Default = defaultValue; }
        public static bool ShouldProvideOption(string option) => OnPlatformExtension.ShouldProvideOption(option);
    }

    public sealed partial class ReflectionBindingExtension
    {
        public ReflectionBindingExtension() { }
        public ReflectionBindingExtension(string path) : base(path) { }
        public ReflectionBinding ProvideValue(IServiceProvider serviceProvider)
        {
            DefaultAnchor = MarkupPlace.AnchorOf(serviceProvider);
            if (serviceProvider?.GetService(typeof(INameScope)) is INameScope scope) NameScope = new(scope);
            if (serviceProvider?.GetService(typeof(IXamlTypeResolver)) is IXamlTypeResolver types)
                TypeResolver = (prefix, name) => types.Resolve(string.IsNullOrEmpty(prefix) ? name : $"{prefix}:{name}");
            return this;
        }
    }

    public sealed partial class CompiledBindingExtension
    {
        public CompiledBindingExtension() { }
        public CompiledBindingExtension(CompiledBindingPath path) : base(path) { }
        public Type? DataType { get; set; }
        public CompiledBinding ProvideValue(IServiceProvider provider)
        {
            DefaultAnchor = MarkupPlace.AnchorOf(provider);
            return this;
        }
    }

    public sealed partial class DynamicResourceExtension
    {
        public DynamicResourceExtension() { }
        public DynamicResourceExtension(object resourceKey) { ResourceKey = resourceKey; }
        [global::Avalonia.Metadata.ConstructorArgument("resourceKey")]
        public object? ResourceKey { get; set; }

        private BindingPriority _ownPriority = BindingPriority.LocalValue;
        private object? _anchor;
        private ThemeVariant? _theme;

        public BindingBase ProvideValue(IServiceProvider serviceProvider)
        {
            if (serviceProvider == null) return this;
            if (serviceProvider.GetService(typeof(IAvaloniaXamlIlControlTemplateProvider)) != null) _ownPriority = BindingPriority.Template;
            if ((serviceProvider.GetService(typeof(IProvideValueTarget)) as IProvideValueTarget)?.TargetObject is StyledElement) return this;
            var around = serviceProvider.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider;
            _anchor = MarkupPlace.First<StyledElement>(around) ?? (object?)MarkupPlace.First<IResourceProvider>(around) ?? MarkupPlace.First<IResourceHost>(around);
            _theme = StaticResourceExtension.VariantAround(around);
            return this;
        }

        internal override BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new DynamicResourceBindingExpression(target, targetProperty, ResourceKey, target as StyledElement ?? _anchor, _theme, priorityOverride ?? _ownPriority, valueSink);

        private sealed class DynamicResourceBindingExpression : BindingExpressionBase
        {
            private readonly AvaloniaObject _target;
            private readonly object? _key;
            private readonly Action<object?>? _valueSink;
            private bool _disposed;

            public DynamicResourceBindingExpression(
                AvaloniaObject target,
                AvaloniaProperty targetProperty,
                object? key,
                object? place,
                ThemeVariant? theme,
                BindingPriority priority,
                Action<object?>? valueSink)
            {
                _target = target;
                _targetProperty = targetProperty;
                _key = key;
                _priority = priority;
                _valueSink = valueSink;

                _element = place as StyledElement;
                if (_element != null)
                {
                    _element.ResourcesChanged += OnResourcesChanged;
                    _element.AttachedToLogicalTree += OnTreeChanged;
                    _element.ActualThemeVariantChanged += OnThemeChanged;
                }
                if (_element is Visual vis)
                    vis.AttachedToVisualTree += OnVisualTreeChanged;
                _provider = _element == null ? place as IResourceProvider : null;
                _theme = theme;
                if (_provider != null)
                {
                    _provider.OwnerChanged += OnOwnerChanged;
                    WatchOwner();
                }
                else if (_element == null && place is IResourceHost host)
                {
                    _owner = host;
                    host.ResourcesChanged += OnResourcesChanged;
                }
                UpdateTarget();
            }

            private readonly StyledElement? _element;
            private readonly IResourceProvider? _provider;
            private readonly ThemeVariant? _theme;
            private IResourceHost? _owner;

            /// <summary>A resource in a dictionary sees the ones of the element or the application that has it.</summary>
            private void OnOwnerChanged(object? sender, EventArgs e)
            {
                WatchOwner();
                UpdateTarget();
            }

            private void WatchOwner()
            {
                var owner = _provider?.Owner;
                if (ReferenceEquals(owner, _owner)) return;
                if (_owner != null) _owner.ResourcesChanged -= OnResourcesChanged;
                _owner = owner;
                if (owner != null) owner.ResourcesChanged += OnResourcesChanged;
            }

            private bool TryFind(object key, out object? found)
            {
                if (_element != null)
                    return _element.TryFindResource(key, _element.ActualThemeVariant, out found) || FerroAppResourceRegistry.TryGetGlobalResource(key, _element.ActualThemeVariant, out found);
                var theme = _theme ?? (_owner as IThemeVariantHost)?.ActualThemeVariant;
                return _owner != null && _owner.TryFindResource(key, theme, out found)
                    || _provider != null && _provider.TryGetResource(key, theme, out found)
                    || FerroAppResourceRegistry.TryGetGlobalResource(key, theme, out found);
            }

            private void OnResourcesChanged(object? sender, ResourcesChangedEventArgs e) => UpdateTarget();
            private void OnTreeChanged(object? sender, LogicalTree.LogicalTreeAttachmentEventArgs e) => UpdateTarget();
            private void OnVisualTreeChanged(object? sender, VisualTreeAttachmentEventArgs e) => UpdateTarget();
            private void OnThemeChanged(object? sender, EventArgs e) => UpdateTarget();

            public override void UpdateTarget()
            {
                if (_disposed || _key == null || _targetProperty == null) return;
                var val = TryFind(_key, out var found) ? Converters.ColorToBrushConverter.Convert(found, _targetProperty.PropertyType) : AvaloniaProperty.UnsetValue;
                if (_valueSink != null) _valueSink(val);
                else _target.ApplyUntypedBindingValueInternal(_targetProperty, val, _priority);
            }

            public override void Dispose()
            {
                if (_disposed) return;
                _disposed = true;
                if (_element != null)
                {
                    _element.ResourcesChanged -= OnResourcesChanged;
                    _element.AttachedToLogicalTree -= OnTreeChanged;
                    _element.ActualThemeVariantChanged -= OnThemeChanged;
                }
                if (_element is Visual vis)
                    vis.AttachedToVisualTree -= OnVisualTreeChanged;
                if (_provider != null) _provider.OwnerChanged -= OnOwnerChanged;
                if (_owner != null) _owner.ResourcesChanged -= OnResourcesChanged;
                if (_targetProperty != null)
                {
                    if (_valueSink != null) _valueSink(AvaloniaProperty.UnsetValue);
                    else _target.ApplyUntypedBindingValueInternal(_targetProperty, AvaloniaProperty.UnsetValue, _priority);
                }
            }
        }
    }

    /// <summary>The place in the markup where a value is asked for.</summary>
    internal static class MarkupPlace
    {
        public static T? First<T>(IAvaloniaXamlIlParentStackProvider? around) where T : class
        {
            if (around != null)
                foreach (var parent in around.Parents)
                    if (parent is T found) return found;
            return null;
        }

        /// <summary>The element that stands for a target which is none itself.</summary>
        public static WeakReference? AnchorOf(IServiceProvider? services)
        {
            if (services == null || (services.GetService(typeof(IProvideValueTarget)) as IProvideValueTarget)?.TargetObject is StyledElement) return null;
            var around = services.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider;
            object? anchor = First<Control>(around) ?? (object?)First<IDataContextProvider>(around);
            return anchor != null ? new WeakReference(anchor) : null;
        }
    }

    public partial class StaticResourceExtension
    {
        public StaticResourceExtension() { }
        public StaticResourceExtension(object resourceKey) { ResourceKey = resourceKey; }
        public object? ResourceKey { get; set; }

        public object? ProvideValue(IServiceProvider? serviceProvider)
        {
            if (ResourceKey == null) throw new ArgumentException("StaticResourceExtension.ResourceKey must be set.");
            var place = serviceProvider?.GetService(typeof(IProvideValueTarget)) as IProvideValueTarget;
            var target = place?.TargetObject;
            var property = place?.TargetProperty;
            var type = target is Setter { Property: { } set } ? set.PropertyType
                : property switch { IPropertyInfo known => known.PropertyType, PropertyInfo known => known.PropertyType, _ => null };
            var stack = serviceProvider?.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider;
            var theme = (target as IThemeVariantHost)?.ActualThemeVariant ?? VariantAround(stack);
            if (stack != null)
                foreach (var parent in stack.Parents)
                    if (parent is IResourceNode node && node.TryGetResource(ResourceKey, theme, out var found))
                        return Converters.ColorToBrushConverter.Convert(found, type!);
            if (FerroAppResourceRegistry.TryGetGlobalResource(ResourceKey, theme, out var ofApplication))
                return Converters.ColorToBrushConverter.Convert(ofApplication, type!);
            // An element without a place yet finds it when it gets one.
            if (target is StyledElement element && (property as AvaloniaProperty ?? (property is PropertyInfo member ? AvaloniaPropertyRegistry.Instance.FindRegistered(element, member.Name) : null)) is { } awaited)
                element.Bind(awaited, new DynamicResourceExtension(ResourceKey));
            else if (target is not StyledElement)
                throw new KeyNotFoundException($"Static resource '{ResourceKey}' not found.");
            return AvaloniaProperty.UnsetValue;
        }

        /// <summary>The theme of the dictionary that markup is in.</summary>
        internal static ThemeVariant? VariantAround(IAvaloniaXamlIlParentStackProvider? stack)
        {
            if (stack != null)
                foreach (var parent in stack.Parents)
                    if (parent is IThemeVariantProvider { Key: { } key }) return key;
            return null;
        }
    }

    public partial class RelativeSourceExtension
    {
        public RelativeSourceExtension() { }
        public RelativeSourceExtension(RelativeSourceMode mode) { Mode = mode; }
        public int AncestorLevel { get; set; } = 1;
        public Type? AncestorType { get; set; }
        [global::Avalonia.Metadata.ConstructorArgument("mode")]
        public RelativeSourceMode Mode { get; set; } = RelativeSourceMode.FindAncestor;
        public TreeType Tree { get; set; }
        public RelativeSource ProvideValue(IServiceProvider? serviceProvider)
            => new RelativeSource(Mode) { AncestorType = AncestorType, AncestorLevel = AncestorLevel, Tree = Tree };
    }

    public partial class ResolveByNameExtension
    {
        public ResolveByNameExtension(string name) { Name = name; }
        protected internal ResolveByNameExtension() { }
        public string Name { get; } = string.Empty;
        public object? ProvideValue(IServiceProvider? serviceProvider)
        {
            if (serviceProvider?.GetService(typeof(INameScope)) is INameScope scope)
            {
                var named = scope.FindAsync(Name);
                if (named.IsCompleted) return named.GetResult();
                if (serviceProvider.GetService(typeof(IProvideValueTarget)) is IProvideValueTarget { TargetProperty: IPropertyInfo property } place)
                {
                    var target = place.TargetObject;
                    named.OnCompleted(() => property.Set(target, named.GetResult()));
                }
                return AvaloniaProperty.UnsetValue;
            }
            return null;
        }
    }
}

namespace Avalonia.Markup.Xaml.Templates
{
    public static partial class TemplateContent
    {
        public static TemplateResult<Control>? Load(object? templateContent)
            => Load<Control>(templateContent);

        public static TemplateResult<T>? Load<T>(object? templateContent)
        {
            if (templateContent is null) return null;
            if (templateContent is TemplateResult<T> tr) return tr;
            if (templateContent is IDeferredContent deferred)
            {
                var scope = new NameScope();
                var res = deferred.Build(new TemplateServiceProvider(scope));
                if (res is TemplateResult<T> r) return r;
                if (res is ITemplateResult itr && itr.Result is T typedFromItr)
                    return new TemplateResult<T>(typedFromItr, itr.NameScope ?? scope);
                if (res is T typed) return new TemplateResult<T>(typed, scope);
                return null;
            }
            if (templateContent is Func<IServiceProvider?, object?> factory)
            {
                var scope = new NameScope();
                var res = factory(new TemplateServiceProvider(scope));
                if (res is TemplateResult<T> r) return r;
                if (res is ITemplateResult itr && itr.Result is T typedFromItr)
                    return new TemplateResult<T>(typedFromItr, itr.NameScope ?? scope);
                if (res is T typed) return new TemplateResult<T>(typed, scope);
                return null;
            }
            if (templateContent is T direct)
                return new TemplateResult<T>(direct, new NameScope());
            return null;
        }

        private sealed class TemplateServiceProvider(INameScope scope) : IServiceProvider
        {
            public object? GetService(Type serviceType)
                => serviceType == typeof(INameScope) ? scope : null;
        }
    }

    public partial class ControlTemplate
    {
        public ControlTemplate() { }
        [Content]
        [TemplateContent]
        public object? Content { get; set; }
        public Type? TargetType { get; set; }
        public TemplateResult<Control>? Build(TemplatedControl control) => TemplateContent.Load<Control>(Content);
    }

    public partial class DataTemplate
    {
        public DataTemplate() { }
        [Content]
        [TemplateContent]
        public object? Content { get; set; }
        [DataType]
        public Type? DataType { get; set; }

        public Control? Build(object? data) => TemplateContent.Load<Control>(Content)?.Result;
        public Control? Build(object? data, Control? existing) => existing ?? Build(data);
        public bool Match(object? data) => DataType == null || (data != null && DataType.IsInstanceOfType(data));
    }

    public partial class TreeDataTemplate
    {
        public TreeDataTemplate() { }
        [Content]
        [TemplateContent]
        public object? Content { get; set; }
        [DataType]
        public Type? DataType { get; set; }
        [global::Avalonia.Data.AssignBinding]
        public BindingBase? ItemsSource { get; set; }

        public Control? Build(object? data) => TemplateContent.Load<Control>(Content)?.Result;
        public bool Match(object? data) => DataType == null || (data != null && DataType.IsInstanceOfType(data));

        public IDisposable BindChildren(AvaloniaObject target, AvaloniaProperty targetProperty, object item)
        {
            if (ItemsSource != null)
                return target.Bind(targetProperty, ItemsSource);
            return new EmptyDisposable();
        }

        private sealed class EmptyDisposable : IDisposable { public void Dispose() { } }
    }

    public partial class ItemsPanelTemplate
    {
        public ItemsPanelTemplate() { }
        [Content]
        [TemplateContent]
        public object? Content { get; set; }
        public Panel? Build() => TemplateContent.Load<Panel>(Content)?.Result;
        object? ITemplate.Build() => Build();
    }

    public partial class Template
    {
        public Template() { }
        [Content]
        [TemplateContent]
        public object? Content { get; set; }
        public Control? Build() => TemplateContent.Load<Control>(Content)?.Result;
        object? ITemplate.Build() => Build();
    }
}
