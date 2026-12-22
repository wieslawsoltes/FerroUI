#nullable enable
using Avalonia.Logging;
using Avalonia.Markup.Xaml.Converters;
using Avalonia.Media;
using Avalonia.Reactive;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml.MarkupExtensions
{
    public sealed unsafe partial class DynamicResourceExtension : IFollowedBinding
    {
        BindingPriority IFollowedBinding.Priority => _priority;
        string IFollowedBinding.Description => $"DynamicResource {ResourceKey}";
        bool IFollowedBinding.IsFollowed(AvaloniaProperty property) => ResourceKey is not null;
        long IFollowedBinding.Follow(AvaloniaObject target, AvaloniaProperty property, FerroObjectForm* expression)
            => NativeResources.Follow(target, property, (ResourceKey!, _anchor, _themeVariant), _priority, expression);
        ulong IFollowedBinding.ReferenceFor(AvaloniaProperty property) => ResourceKey is { } key ? (ulong)NativeResources.Follow(null, property, (key, _anchor, _themeVariant)) : 0;

        /// <summary>The values of the resource for what is no property of the store.</summary>
        private IObservable<object?> ValuesFor(AvaloniaObject target, AvaloniaProperty? property)
        {
            Func<object?, object?>? convert = property?.PropertyType == typeof(IBrush) ? static value => ColorToBrushConverter.Convert(value, typeof(IBrush)) : null;
            return (target as IResourceHost ?? _anchor as IResourceHost) is { } host ? host.GetResourceObservable(ResourceKey!, convert)
                : _anchor is IResourceProvider provider ? provider.GetResourceObservable(ResourceKey!, _themeVariant, convert)
                : Observable.Empty<object?>();
        }
    }

    public partial class StaticResourceExtension
    {
        /// <summary>Gives a property of .NET its resource when its object is initialized: then the object is in its tree, where it looks.</summary>
        private static void GiveLater(Control target, IPropertyInfo property, object key, Type? type)
        {
            void Give(object? sender, EventArgs? e)
            {
                target.Initialized -= Give;
                try { property.Set(target, ColorToBrushConverter.Convert(target.FindResource(key), type)); }
                catch (Exception error) when (sender != null)
                {
                    Logger.TryGet(LogEventLevel.Error, LogArea.Property)?.Log(target, "Error setting {Property} on {Target}: {Exception}", property.Name, target, error);
                }
            }
            if (target.IsInitialized) Give(null, null);
            else target.Initialized += Give;
        }
    }
}
