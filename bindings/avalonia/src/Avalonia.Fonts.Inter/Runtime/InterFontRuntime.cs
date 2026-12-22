#nullable enable
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public static partial class AppBuilderExtension
    {
        public static AppBuilder WithInterFont(this AppBuilder appBuilder)
        {
            if (FerroNative.IsAvailable) FerroImports.OfferFontsInter();
            return appBuilder;
        }
    }
}
