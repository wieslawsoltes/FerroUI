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
        {
            var priority = priorityOverride ?? _ownPriority;
            if (Resource is not { } resource) throw new InvalidOperationException("DynamicResource must have a ResourceKey.");
            if (valueSink is null) return targetProperty.IsDirect ? base.CreateExpression(target, targetProperty, priority) : new ResourceExpression(target, targetProperty, resource, priority);
            // Who takes the values itself.
            Func<object?, object?> convert = value => ColorToBrushConverter.Convert(value, targetProperty.PropertyType);
            var values = (target as IResourceHost ?? _anchor as IResourceHost) is { } host ? host.GetResourceObservable(resource.Key, convert)
                : _anchor is IResourceProvider provider ? provider.GetResourceObservable(resource.Key, _theme, convert) : Avalonia.Reactive.Observable.Empty<object?>();
            return new ObservableBindingExpression<object?>(targetProperty, values, priority, valueSink);
        }

        internal override (object Key, object? Place, ThemeVariant? Variant)? Resource => ResourceKey is { } key ? (key, _anchor, _theme) : null;
    }
}
