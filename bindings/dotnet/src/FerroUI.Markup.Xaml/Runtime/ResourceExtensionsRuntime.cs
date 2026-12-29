using FerroUI.Logging;
using FerroUI.Markup.Xaml.Converters;
using FerroUI.Media;
using FerroUI.Reactive;
using FerroUI.DotNet.Interop;

namespace FerroUI.Markup.Xaml.MarkupExtensions
{
    public sealed unsafe partial class DynamicResourceExtension : IFollowedBinding
    {
        BindingPriority? IFollowedBinding.Followed(FerroProperty property, FollowedForm* form)
        {
            if (ResourceKey is null) return null;
            (form->Variant, form->Place) = (_themeVariant?.Number ?? 0, _anchor is FerroObject or IResourceProvider ? NativeResources.HandleOf(_anchor) : 0);
            // The number of a key holds for the next call.
            form->Key = NativeResources.KeyOf(ResourceKey);
            return _priority;
        }

        /// <summary>The values of the resource for what is no property of the store.</summary>
        private IObservable<object?> ValuesFor(FerroObject target, FerroProperty? property)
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
            void Give() => property.Set(target, ColorToBrushConverter.Convert(target.FindResource(key), type));
            if (target.IsInitialized) Give();
            // Raised once in the life of an element.
            else target.Initialized += (_, _) =>
            {
                try { Give(); }
                catch (Exception error) { Logger.TryGet(LogEventLevel.Error, LogArea.Property)?.Log(target, "Error setting {Property} on {Target}: {Exception}", property.Name, target, error); }
            };
        }
    }
}
