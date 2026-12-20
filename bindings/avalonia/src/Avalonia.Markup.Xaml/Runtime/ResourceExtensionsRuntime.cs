#nullable enable
using System;
using System.Collections.Generic;
using System.Reflection;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Data.Core;
using Avalonia.Markup.Data;
using Avalonia.Markup.Xaml.Converters;
using Avalonia.Markup.Xaml.XamlIl.Runtime;
using Avalonia.Styling;

namespace Avalonia.Markup.Xaml.MarkupExtensions
{
    public partial class StaticResourceExtension
    {
        public StaticResourceExtension() { }
        public StaticResourceExtension(object resourceKey) { ResourceKey = resourceKey; }
        public object? ResourceKey { get; set; }

        public object? ProvideValue(IServiceProvider serviceProvider)
        {
            if (ResourceKey is not { } key) throw new ArgumentException("StaticResourceExtension.ResourceKey must be set.");
            var stack = serviceProvider.GetService<IAvaloniaXamlIlParentStackProvider>();
            var place = serviceProvider.GetService<IProvideValueTarget>();
            var target = place?.TargetObject;
            var property = place?.TargetProperty is PropertyInfo member ? new ReflectionClrPropertyInfo(member) : place?.TargetProperty as IPropertyInfo;
            var type = target is Setter { Property: { } set } ? set.PropertyType : property?.PropertyType;
            var theme = (target as IThemeVariantHost)?.ActualThemeVariant ?? GetDictionaryVariant(stack);
            if (stack != null)
                foreach (var parent in stack.Parents)
                    if (parent is IResourceNode node && node.TryGetResource(key, theme, out var found)) return ColorToBrushConverter.Convert(found, type);
            if (target is not Control control || property == null) throw new KeyNotFoundException($"Static resource '{key}' not found.");
            // An element without a place yet finds it when it gets one.
            DelayedBinding.Add(control, property, element => ColorToBrushConverter.Convert(element.FindResource(key), type));
            return AvaloniaProperty.UnsetValue;
        }

        /// <summary>The theme of the dictionary that markup is in.</summary>
        internal static ThemeVariant? GetDictionaryVariant(IAvaloniaXamlIlParentStackProvider? stack)
        {
            if (stack != null)
                foreach (var parent in stack.Parents)
                    if (parent is IThemeVariantProvider { Key: { } key }) return key;
            return null;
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
            _anchor = serviceProvider.GetFirstParent<StyledElement>() ?? (object?)serviceProvider.GetFirstParent<IResourceProvider>() ?? serviceProvider.GetFirstParent<IResourceHost>();
            _theme = StaticResourceExtension.GetDictionaryVariant(around);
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
}
