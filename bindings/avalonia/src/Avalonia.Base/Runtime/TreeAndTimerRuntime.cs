#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Threading;

namespace Avalonia.Rendering.Composition
{
    public abstract partial class CompositionObject
    {
        private Compositor? _compositor;
        public Compositor Compositor
        {
            get => _compositor ??= new Compositor(null!);
            internal set => _compositor = value;
        }
    }

    internal sealed class FerroElementCompositionVisual : CompositionContainerVisual
    {
        public Visual OwnerVisual { get; }
        public FerroElementCompositionVisual(Visual visual, Compositor compositor)
        {
            OwnerVisual = visual;
            Compositor = compositor;
        }
    }

    public partial class Compositor
    {
        public System.Threading.Tasks.Task<Avalonia.Media.Imaging.Bitmap> CreateCompositionVisualSnapshot(CompositionVisual visual, double scaling)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (scaling <= 0) scaling = 1.0;

            double w = 100, h = 100;
            if (visual is FerroElementCompositionVisual fev)
            {
                var b = fev.OwnerVisual.Bounds;
                if (b.Width > 0 && b.Height > 0)
                {
                    w = b.Width;
                    h = b.Height;
                }
                else if (fev.OwnerVisual is Avalonia.Layout.Layoutable lay && lay.DesiredSize.Width > 0 && lay.DesiredSize.Height > 0)
                {
                    w = lay.DesiredSize.Width;
                    h = lay.DesiredSize.Height;
                }
            }
            else if (visual.Size.X > 0 && visual.Size.Y > 0)
            {
                w = visual.Size.X;
                h = visual.Size.Y;
            }

            var pxW = Math.Max(1, (int)Math.Round(w * scaling));
            var pxH = Math.Max(1, (int)Math.Round(h * scaling));
            var bmp = new Avalonia.Media.Imaging.WriteableBitmap(
                new PixelSize(pxW, pxH),
                new Vector(96.0 * scaling, 96.0 * scaling),
                Avalonia.Platform.PixelFormats.Bgra8888,
                Avalonia.Platform.AlphaFormat.Premul);
            return System.Threading.Tasks.Task.FromResult<Avalonia.Media.Imaging.Bitmap>(bmp);
        }
    }

    public static partial class ElementComposition
    {
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Visual, CompositionVisual> s_visuals = new();
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Visual, CompositionVisual> s_childVisuals = new();
        private static readonly Compositor s_defaultCompositor = new(null!);

        public static CompositionVisual? GetElementVisual(Visual visual)
        {
            if (visual is null) return null;
            return s_visuals.GetValue(visual, v => new FerroElementCompositionVisual(v, s_defaultCompositor));
        }

        public static CompositionVisual? GetElementChildVisual(Visual visual)
        {
            if (visual is null) return null;
            return s_childVisuals.TryGetValue(visual, out var cv) ? cv : null;
        }

        public static void SetElementChildVisual(Visual visual, CompositionVisual? compositionVisual)
        {
            if (visual is null) return;
            s_childVisuals.Remove(visual);
            if (compositionVisual != null)
                s_childVisuals.Add(visual, compositionVisual);
        }
    }
}

namespace Avalonia.VisualTree
{
}
