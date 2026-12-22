#nullable enable
// The assets of .NET in a program that uses them: what reads them is made when somebody asks for it, and a compiler ahead of time leaves it out where nobody does.
using System.Reflection;
using System.Runtime.InteropServices;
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
