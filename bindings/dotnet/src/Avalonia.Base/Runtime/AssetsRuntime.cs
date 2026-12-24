#nullable enable
// The assets of .NET in a program that uses them: what reads them is made when somebody asks for it, and a compiler ahead of time leaves it out where nobody does.
using System.Reflection;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

[assembly: TypeMap<FerroClassMap>("addresses", typeof(Avalonia.Platform.AssetUris), typeof(Uri))]

namespace Avalonia
{
    public partial class AvaloniaLocator
    {
        private Assembly? _application;
        private bool _hasAssets;

        /// <summary>The loader of the assets of an application is the service for them from now on. It is made when one asks.</summary>
        internal void HaveAssets(Assembly? application)
        {
            (_application, _hasAssets) = (application, true);
            foreach (var known in _registry.Keys)
                if (known == typeof(Platform.IAssetLoader))
                {
                    _registry.Remove(known);
                    break;
                }
        }

        private object ToLoader()
        {
            var loader = new Platform.StandardAssetLoader(_application);
            _registry[typeof(Platform.IAssetLoader)] = () => loader;
            return loader;
        }
    }
}

namespace Avalonia.Platform
{
    public partial class StandardAssetLoader
    {
        private Assembly? _application;
    }

    /// <summary>The assemblies of .NET for the loader of FerroUI (<c>managed_assets.rs</c>).</summary>
    internal static unsafe partial class NativeAssets
    {
        /// <summary>What is at an address: an asset at a place in the memory of its assembly, a resource of that by its name, or no name.</summary>
        internal static (Assembly? Assembly, string? Name, nint At, long Length) Ask(Uri uri, Uri? baseUri, Assembly? application, int what)
        {
            (Assembly?, string?, nint, long) answer = (application, null, 0, 0);
            FerroNative.Check(FerroImports.AssetFind(TextOf(uri), TextOf(baseUri), Unsafe.AsPointer(ref answer), what));
            return answer;
        }

        private static string? TextOf(Uri? uri) => uri is { IsAbsoluteUri: true } ? uri.AbsoluteUri : uri?.OriginalString;

        private static void Found(Assembly? assembly, void* answer, string name, nint at, long length) => Unsafe.AsRef<(Assembly?, string?, nint, long)>(answer) = (assembly, name, at, length);
        /// <summary>Where a resource of an assembly lies, and how long it is; 0 for none.</summary>
        private static nint Open(Assembly assembly, string name, long* length) => assembly.GetManifestResourceStream(name) is UnmanagedMemoryStream found && (*length = found.Length) >= 0 ? (nint)found.PositionPointer : 0;

        /// <summary>An assembly by the name of its module, which needs no culture, or the one of the question.</summary>
        private static void Find(string name, void* answer, void* into)
        {
            var assembly = name == "" ? Unsafe.AsRef<Assembly?>(answer) : Array.Find(AppDomain.CurrentDomain.GetAssemblies(), one => one.ManifestModule.ScopeName is var module &&
                module.StartsWith(name, StringComparison.OrdinalIgnoreCase) && module[name.Length..].ToLowerInvariant() is "" or ".dll" or ".exe") ?? Assembly.Load(Uri.UnescapeDataString(name));
            if (assembly != null) FerroImports.AssemblyIs(into, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(assembly)), string.Join('\n', [assembly.GetName().Name, .. assembly.GetManifestResourceNames()]));
        }

        /// <summary>An asset where it lies, which keeps its assembly loaded.</summary>
        internal sealed class Asset(nint at, long length, Assembly assembly) : UnmanagedMemoryStream((byte*)at, length)
        {
            private readonly Assembly _assembly = assembly;
        }
    }

    /// <summary>The schemes of the addresses of assets, which .NET reads as those of the web once it knows them: a program the library is linked into has them with
    /// the class of addresses.</summary>
    [AssetUris]
    internal sealed class AssetUris : FerroClass
    {
        public override void Enter() => AssetLoader.RegisterResUriParsers();

        internal static void Register()
        {
            if (FerroAbi.IsLinked) FerroClassMap.Enter("addresses");
            else AssetLoader.RegisterResUriParsers();
        }
    }
}
