#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;

namespace Avalonia.Platform
{
    public static partial class AssetLoader
    {
        private static readonly StandardAssetLoader s_standard = new();

        static AssetLoader() => RegisterResUriParsers();

        private static IAssetLoader Current => AvaloniaLocator.Current.GetService<IAssetLoader>() ?? s_standard;

        internal static void RegisterResUriParsers()
        {
            if (!UriParser.IsKnownScheme("avares"))
                UriParser.Register(new GenericUriParser(GenericUriParserOptions.GenericAuthority | GenericUriParserOptions.NoUserInfo
                    | GenericUriParserOptions.NoPort | GenericUriParserOptions.NoQuery | GenericUriParserOptions.NoFragment), "avares", -1);
        }

        public static void SetDefaultAssembly(Assembly assembly) => Current.SetDefaultAssembly(assembly);
        public static bool Exists(Uri uri, Uri? baseUri = null) => Current.Exists(uri, baseUri);
        public static Stream Open(Uri uri, Uri? baseUri = null) => Current.Open(uri, baseUri);
        public static (Stream stream, Assembly assembly) OpenAndGetAssembly(Uri uri, Uri? baseUri = null) => Current.OpenAndGetAssembly(uri, baseUri);
        public static Assembly? GetAssembly(Uri uri, Uri? baseUri = null) => Current.GetAssembly(uri, baseUri);
        public static IEnumerable<Uri> GetAssets(Uri uri, Uri? baseUri) => Current.GetAssets(uri, baseUri);
        public static void InvalidateAssemblyCache() => Current.InvalidateAssemblyCache();
        public static void InvalidateAssemblyCache(string name) => Current.InvalidateAssemblyCache(name);
    }

    /// <summary>The assets of the assemblies: what the build packs into one resource, and the resources of their own.</summary>
    public partial class StandardAssetLoader
    {
        private readonly ConcurrentDictionary<string, Assets?> _known = new(StringComparer.OrdinalIgnoreCase);
        private Assets? _default;

        public StandardAssetLoader(Assembly? assembly = null)
        {
            if ((assembly ?? Assembly.GetEntryAssembly()) is { } own) _default = new Assets(own);
        }

        protected internal StandardAssetLoader() : this(null) { }

        public static void RegisterResUriParsers() => AssetLoader.RegisterResUriParsers();
        public void SetDefaultAssembly(Assembly assembly) => _default = new Assets(assembly);
        public void InvalidateAssemblyCache() => _known.Clear();
        public void InvalidateAssemblyCache(string name) => _known.TryRemove(name, out _);

        public bool Exists(Uri uri, Uri? baseUri = null) => Find(uri, baseUri, out _, out _);
        public Stream Open(Uri uri, Uri? baseUri = null) => OpenAndGetAssembly(uri, baseUri).stream;

        public (Stream stream, Assembly assembly) OpenAndGetAssembly(Uri uri, Uri? baseUri = null)
            => Find(uri, baseUri, out var assets, out var asset) ? (assets!.Open(asset), assets.Assembly) : throw new FileNotFoundException($"The resource {uri} could not be found.");

        public Assembly? GetAssembly(Uri uri, Uri? baseUri = null) => Of(Absolute(uri, baseUri))?.Assembly;

        public IEnumerable<Uri> GetAssets(Uri uri, Uri? baseUri)
        {
            uri = Absolute(uri, baseUri);
            if (!uri.IsAbsoluteUri || (Of(uri) ?? (uri.Scheme == "resm" ? _default : null)) is not { } assets) return Enumerable.Empty<Uri>();
            string path = Uri.UnescapeDataString(uri.AbsolutePath);
            if (uri.Scheme == "resm")
                return assets.Own.Where(name => name.Contains(path)).Select(name => new Uri($"resm:{name}?assembly={assets.Name}"));
            if (!path.EndsWith('/')) path += '/';
            return assets.Packed.Keys.Where(name => name.StartsWith(path, StringComparison.Ordinal)).Select(name => new Uri($"avares://{assets.Name}{name}"));
        }

        private static Uri Absolute(Uri uri, Uri? baseUri) => uri.IsAbsoluteUri || baseUri == null ? uri : new Uri(baseUri, uri);

        private Assets? Of(Uri? uri)
        {
            if (uri is not { IsAbsoluteUri: true }) return null;
            string? name = uri.Scheme switch
            {
                "avares" => uri.Authority,
                "resm" => uri.Query.TrimStart('?').Split('&').FirstOrDefault(part => part.StartsWith("assembly=", StringComparison.Ordinal))?[9..],
                _ => null,
            };
            return string.IsNullOrEmpty(name) ? null : _known.GetOrAdd(name, static name =>
            {
                var loaded = Array.Find(AppDomain.CurrentDomain.GetAssemblies(), known => string.Equals(known.GetName().Name, name, StringComparison.OrdinalIgnoreCase));
                try { return new Assets(loaded ?? Assembly.Load(new AssemblyName(Uri.UnescapeDataString(name)))); }
                catch (Exception e) when (e is IOException or BadImageFormatException or ArgumentException) { return null; }
            });
        }

        private bool Find(Uri uri, Uri? baseUri, out Assets? assets, out (string Resource, int Offset, int Length) asset)
        {
            uri = Absolute(uri, baseUri);
            assets = Of(uri) ?? (uri is { IsAbsoluteUri: true, Scheme: "resm" } ? Of(baseUri) : null) ?? _default;
            asset = default;
            return assets != null && assets.Find(Uri.UnescapeDataString(uri.IsAbsoluteUri ? uri.AbsolutePath : uri.OriginalString), out asset);
        }

        private sealed class Assets
        {
            private const string Pack = "!AvaloniaResources";
            public Assembly Assembly { get; }
            public string? Name => Assembly.GetName().Name;
            /// <summary>What the build packed, by rooted paths.</summary>
            public Dictionary<string, (int Offset, int Length)> Packed { get; } = new();
            public string[] Own { get; }

            public Assets(Assembly assembly)
            {
                Assembly = assembly;
                Own = assembly.IsDynamic ? Array.Empty<string>() : assembly.GetManifestResourceNames();
                if (Array.IndexOf(Own, Pack) < 0) return;
                Own = Own.Where(name => name != Pack).ToArray();
                using var reader = new BinaryReader(assembly.GetManifestResourceStream(Pack)!, Encoding.UTF8);
                int start = reader.ReadInt32() + sizeof(int);
                int version = reader.ReadInt32();
                if (version != 2) throw new NotSupportedException($"The assets of {Name} have the unknown format {version}.");
                for (int count = reader.ReadInt32(); count > 0; count--)
                {
                    string path = reader.ReadString();
                    Packed[path.StartsWith('/') ? path : "/" + path] = (start + reader.ReadInt32(), reader.ReadInt32());
                }
            }

            public bool Find(string path, out (string, int, int) asset)
            {
                if (Packed.TryGetValue(path.StartsWith('/') ? path : "/" + path, out var packed))
                {
                    asset = (Pack, packed.Offset, packed.Length);
                    return true;
                }
                // A resource of its own has the path as its name, or the namespace and the path with dots.
                path = path.TrimStart('/');
                string dotted = path.Replace('/', '.');
                var own = Array.Find(Own, name => name.Equals(path, StringComparison.OrdinalIgnoreCase) || name.Equals(dotted, StringComparison.OrdinalIgnoreCase)
                    || name.EndsWith("." + dotted, StringComparison.OrdinalIgnoreCase) || name.EndsWith("/" + path, StringComparison.OrdinalIgnoreCase));
                asset = (own!, 0, -1);
                return own != null;
            }

            public unsafe Stream Open((string Resource, int Offset, int Length) asset)
            {
                var stream = Assembly.GetManifestResourceStream(asset.Resource)!;
                if (asset.Length < 0) return stream;
                // The resources of an assembly are mapped as long as it is loaded.
                if (stream is UnmanagedMemoryStream mapped) return new UnmanagedMemoryStream(mapped.PositionPointer + asset.Offset, asset.Length);
                using (stream)
                {
                    var bytes = new byte[asset.Length];
                    stream.Position = asset.Offset;
                    stream.ReadExactly(bytes);
                    return new MemoryStream(bytes, writable: false);
                }
            }
        }
    }
}
