#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Avalonia.Controls;
using Avalonia.Markup.Xaml.XamlIl.Runtime;
using Avalonia.Styling;

namespace Avalonia.Markup.Xaml
{
    /// <summary>The documents of these packages, which are in them as upstream wrote them and are loaded when they are needed.</summary>
    internal static class OwnMarkup
    {
        /// <summary>Sets up an object from the document of its class.</summary>
        public static void Load(object root) => Load(root.GetType().Assembly, root.GetType().FullName + ".xaml", root);

        /// <summary>Loads a document; <paramref name="around"/> has the resources it names besides its own.</summary>
        public static object Load(Assembly assembly, string name, object? root = null, IResourceProvider? around = null)
        {
            using var stream = assembly.GetManifestResourceStream(name) ?? throw new XamlLoadException($"{assembly} has no document {name}.");
            var services = around != null ? new MarkupServices([null, null, null, null, null, null, null, around]) : null;
            return AvaloniaRuntimeXamlLoader.Load(new RuntimeXamlLoaderDocument(null, root, stream) { ServiceProvider = services }, new RuntimeXamlLoaderConfiguration { LocalAssembly = assembly });
        }
    }

    /// <summary>The themes of controls an assembly has documents for, named after the first control of each: a document is loaded when
    /// somebody asks for the theme of a control in it.</summary>
    internal sealed class OwnThemes(Assembly assembly) : ResourceProvider
    {
        private const string Place = "Theme.", Shared = "Theme.+";
        private readonly string[] _waiting = assembly.GetManifestResourceNames().Where(name => name.StartsWith(Place, StringComparison.Ordinal)).OrderByDescending(name => name.Length).ToArray();
        private readonly Dictionary<string, IResourceProvider> _loaded = new();
        private string? _loading;

        public override bool HasResources => _waiting.Length > 0;

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (key is Type { Namespace: { } space } control && space.StartsWith("Avalonia.Controls", StringComparison.Ordinal))
                foreach (var name in _waiting)
                    if (control.Name.AsSpan().StartsWith(name.AsSpan(Place.Length, name.Length - Place.Length - ".xaml".Length), StringComparison.Ordinal))
                        return Document(name)?.TryGetResource(key, theme, out value) ?? (value = null) != null;
            return Find(key, theme, isInside: false, out value);
        }

        private bool Find(object key, ThemeVariant? theme, bool isInside, out object? value)
        {
            foreach (var name in _waiting)
                if ((name.StartsWith(Shared, StringComparison.Ordinal) ? isInside : _loaded.ContainsKey(name)) && Document(name)?.TryGetResource(key, theme, out value) == true) return true;
            value = null;
            return false;
        }

        /// <summary>What a document finds around it. What the documents share is theirs alone: controls have the themes of FerroUI.</summary>
        private sealed class Inside(OwnThemes themes) : ResourceProvider
        {
            public override bool HasResources => true;
            public override bool TryGetResource(object key, ThemeVariant? theme, out object? value) => themes.Find(key, theme, isInside: true, out value);
        }

        private IResourceProvider? Document(string name)
        {
            // A document that is being loaded has no theme for itself yet.
            if (_loaded.TryGetValue(name, out var known) || _loading == name) return known;
            (var outer, _loading) = (_loading, name);
            try { known = (IResourceProvider)OwnMarkup.Load(assembly, name, around: new Inside(this)); }
            finally { _loading = outer; }
            if (Owner is { } owner && known.Owner is null) known.AddOwner(owner);
            return _loaded[name] = known;
        }
    }
}
