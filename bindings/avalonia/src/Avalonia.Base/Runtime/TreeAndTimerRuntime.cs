#nullable enable
using Avalonia.Media.Imaging;

namespace Avalonia.Rendering.Composition
{
    public abstract partial class CompositionObject
    {
        public Compositor Compositor { get => field ??= new Compositor(null!); internal set; }
    }

    /// <summary>The composition visual of an element. FerroUI composes the elements itself.</summary>
    internal sealed class FerroElementVisual : CompositionContainerVisual
    {
        private static readonly Compositor s_compositor = new(null!);
        public Visual Element { get; }
        public CompositionVisual? Child { get; set; }
        public FerroElementVisual(Visual element) => (Element, Compositor) = (element, s_compositor);
    }

    public partial class Compositor
    {
        /// <summary>A picture of an element. A visual that is no element's has no content here.</summary>
        public Task<Bitmap> CreateCompositionVisualSnapshot(CompositionVisual visual, double scaling)
        {
            ArgumentNullException.ThrowIfNull(visual);
            if (scaling <= 0) scaling = 1;
            var element = (visual as FerroElementVisual)?.Element;
            var size = PixelSize.FromSize(element?.Bounds.Size ?? new Size(visual.Size.X, visual.Size.Y), scaling);
            var bitmap = new RenderTargetBitmap(new PixelSize(Math.Max(1, size.Width), Math.Max(1, size.Height)), new Vector(96, 96) * scaling);
            if (element != null) bitmap.Render(element);
            return Task.FromResult<Bitmap>(bitmap);
        }
    }

    public static partial class ElementComposition
    {
        private static readonly ConditionalWeakTable<Visual, FerroElementVisual> s_visuals = new();

        private static FerroElementVisual Of(Visual visual) => s_visuals.GetValue(visual, static visual => new FerroElementVisual(visual));

        public static CompositionVisual? GetElementVisual(Visual visual) => visual is null ? null : Of(visual);
        public static CompositionVisual? GetElementChildVisual(Visual visual) => visual is null ? null : Of(visual).Child;
        public static void SetElementChildVisual(Visual visual, CompositionVisual? compositionVisual) { if (visual != null) Of(visual).Child = compositionVisual; }
    }
}
