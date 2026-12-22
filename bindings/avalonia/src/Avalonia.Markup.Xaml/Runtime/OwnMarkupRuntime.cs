#nullable enable
using Avalonia.Markup.Xaml.XamlIl.Runtime;

namespace Avalonia.Markup.Xaml
{
    /// <summary>The documents of these packages, which are in them as upstream wrote them and are loaded when they are needed.</summary>
    internal static class OwnMarkup
    {
        /// <summary>Sets up an object from the document of its class.</summary>
        public static void Load(object root) => Load(root.GetType().Assembly, root.GetType().FullName + ".xaml", root);

        /// <summary>Loads a document; <paramref name="around"/> has the resources it names besides its own.</summary>
        public static object Load(Assembly assembly, string name, object? root = null, params IResourceProvider[] around)
        {
            using var stream = assembly.GetManifestResourceStream(name) ?? throw new XamlLoadException($"{assembly} has no document {name}.");
            var services = around.Length > 0 ? new MarkupServices([null, null, null, null, null, null, null, .. around]) : null;
            return AvaloniaRuntimeXamlLoader.Load(new RuntimeXamlLoaderDocument(null, root, stream) { ServiceProvider = services }, new RuntimeXamlLoaderConfiguration { LocalAssembly = assembly });
        }

        /// <summary>The resources of documents by their keys. A document is loaded when somebody asks for one of its keys.</summary>
        public static ResourceDictionary Documents(Assembly assembly, ResourceDictionary around, params (string Name, object[] Keys)[] documents)
        {
            ResourceDictionary all = new();
            foreach (var (name, keys) in documents)
            {
                ResourceDictionary? loaded = null;
                foreach (var key in keys) all.AddDeferred(key, _ => (loaded ??= Own((ResourceDictionary)Load(assembly, name, null, all, around)))[key]);
            }
            return all;

            ResourceDictionary Own(ResourceDictionary made)
            {
                if (all.Owner is { } owner) ((IResourceProvider)made).AddOwner(owner);
                return made;
            }
        }
    }
}
