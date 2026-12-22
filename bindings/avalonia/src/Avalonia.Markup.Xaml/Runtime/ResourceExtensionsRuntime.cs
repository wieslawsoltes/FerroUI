#nullable enable
namespace Avalonia.Markup.Xaml.MarkupExtensions
{
    public sealed partial class DynamicResourceExtension : IResourceBinding
    {
        (object Key, object? Place, ThemeVariant? Variant)? IResourceBinding.Resource => ResourceKey is { } key ? (key, _anchor, _themeVariant) : null;
        BindingPriority IResourceBinding.Priority => _priority;
    }
}
