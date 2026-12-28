#nullable enable
using Avalonia.Media;

namespace Avalonia.Rendering.Composition
{
    public unsafe partial class Compositor
    {
        /// <summary>The stops in the list of a brush, for which FerroUI asks when it commits that (<c>members_handlers.rs</c>).</summary>
        private static void Give(List<IGradientStop> stops, void* into)
            => FerroNative.Check(FerroImports.CompositionStops(into, stops.Select(static stop => (stop as CompositionGradientStop)?.FerroHandle ?? 0).ToArray(), Described.Stops(stops)));
    }

    public abstract unsafe partial class CompositionCustomVisualHandler
    {
        private FerroOwned? _host;
        /// <summary>What FerroUI has of the handler, from the first frame its visual is in on.</summary>
        private ulong Host => (_host ?? throw new InvalidOperationException("Object is not yet attached to the compositor")).Handle;
        internal void Attach(ulong host) => _host = new(host);
        internal void OnRender(FerroImmediateDrawing* drawing) => ImmediateDrawingContext.Render(this, drawing);
    }
}
