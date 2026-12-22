#nullable enable
namespace Avalonia.Markup.Xaml
{
    /// <summary>The documents of these packages, which are in them as upstream wrote them.</summary>
    internal static class OwnMarkup
    {
        /// <summary>Sets up an object from the document of its class.</summary>
        public static void Load(object root)
        {
            var (assembly, name) = (root.GetType().Assembly, root.GetType().FullName + ".xaml");
            using var stream = assembly.GetManifestResourceStream(name) ?? throw new XamlLoadException($"{assembly} has no document {name}.");
            AvaloniaRuntimeXamlLoader.Load(new RuntimeXamlLoaderDocument(null, root, stream), new RuntimeXamlLoaderConfiguration { LocalAssembly = assembly });
        }
    }
}
