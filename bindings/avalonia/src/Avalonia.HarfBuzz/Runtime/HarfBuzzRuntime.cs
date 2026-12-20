#nullable enable
namespace Avalonia
{
    public static partial class HarfBuzzApplicationExtensions
    {
        /// <summary>FerroUI shapes every text with HarfBuzz.</summary>
        public static AppBuilder UseHarfBuzz(this AppBuilder builder) => builder.UseTextShapingSubsystem(static () => { }, "HarfBuzz");
    }
}
