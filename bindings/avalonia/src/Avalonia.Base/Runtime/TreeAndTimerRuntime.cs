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
    public static partial class VisualExtensions
    {
        public static T? FindAncestorOfType<T>(this Visual? visual, bool includeSelf = false) where T : class
        {
            if (visual is null) return null;
            Visual? cur = includeSelf ? visual : visual.VisualParent;
            while (cur != null)
            {
                if (cur is T match) return match;
                cur = cur.VisualParent;
            }
            return null;
        }

        public static T? FindAncestorOfType<T>(this Visual? visual, bool includeSelf, Predicate<T> predicate) where T : class
        {
            if (visual is null) return null;
            if (predicate is null) throw new ArgumentNullException(nameof(predicate));
            Visual? cur = includeSelf ? visual : visual.VisualParent;
            while (cur != null)
            {
                if (cur is T match && predicate(match)) return match;
                cur = cur.VisualParent;
            }
            return null;
        }

        public static T? FindDescendantOfType<T>(this Visual? visual, bool includeSelf = false) where T : class
        {
            if (visual is null) return null;
            if (includeSelf && visual is T self) return self;
            foreach (var d in visual.GetVisualDescendants())
            {
                if (d is T match) return match;
            }
            return null;
        }

        public static T? FindDescendantOfType<T>(this Visual? visual, bool includeSelf, Predicate<T> predicate) where T : class
        {
            if (visual is null) return null;
            if (predicate is null) throw new ArgumentNullException(nameof(predicate));
            if (includeSelf && visual is T self && predicate(self)) return self;
            foreach (var d in visual.GetVisualDescendants())
            {
                if (d is T match && predicate(match)) return match;
            }
            return null;
        }

        public static ILayoutManager? GetLayoutManager(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
            {
                if (cur is ILayoutRoot lr) return lr.LayoutManager;
            }
            return null;
        }

        public static IPlatformSettings? GetPlatformSettings(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return DefaultPlatformSettings.Current;
        }

        public static IPresentationSource? GetPresentationSource(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
            {
                if (cur is IPresentationSource ps) return ps;
            }
            return null;
        }

        public static IEnumerable<Visual> GetSelfAndVisualAncestors(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            yield return visual;
            foreach (var a in visual.GetVisualAncestors())
                yield return a;
        }

        public static IEnumerable<Visual> GetSelfAndVisualDescendants(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            yield return visual;
            foreach (var d in visual.GetVisualDescendants())
                yield return d;
        }

        public static IEnumerable<Visual> GetVisualAncestors(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            var cur = visual.VisualParent;
            while (cur != null)
            {
                yield return cur;
                cur = cur.VisualParent;
            }
        }

        public static GeometryHitTestResult GetVisualAt(this Visual visual, Geometry geometry)
            => visual.GetVisualsAt(geometry).FirstOrDefault();

        public static Visual? GetVisualAt(this Visual visual, Point p, Func<Visual, bool> filter)
            => visual.GetVisualsAt(p, filter).FirstOrDefault();

        public static GeometryHitTestResult GetVisualAt(this Visual visual, Geometry geometry, Func<Visual, bool> filter)
            => visual.GetVisualsAt(geometry, filter).FirstOrDefault();

        public static IEnumerable<Visual> GetVisualChildren(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualChildren;
        }

        public static IEnumerable<Visual> GetVisualDescendants(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            // Asking for the children of an element without any makes a list for them.
            if (!visual.HasVisualChildren) yield break;
            var children = visual.VisualChildren;
            for (int i = 0; i < children.Count; i++)
            {
                var child = children[i];
                yield return child;
                if (!child.HasVisualChildren) continue;
                foreach (var desc in child.GetVisualDescendants())
                    yield return desc;
            }
        }

        public static Visual? GetVisualParent(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualParent;
        }

        public static T? GetVisualParent<T>(this Visual visual) where T : class
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualParent as T;
        }

        public static IEnumerable<GeometryHitTestResult> GetVisualsAt(this Visual visual, Geometry geometry)
            => visual.GetVisualsAt(geometry, v => v.IsVisible);

        /// <summary>An element that is left out takes what is in it along.</summary>
        public static IEnumerable<Visual> GetVisualsAt(this Visual visual, Point p, Func<Visual, bool> filter)
            => visual.GetVisualsAt(p).Where(hit => hit.GetSelfAndVisualAncestors().TakeWhile(above => above != visual).Append(visual).All(filter));

        public static IEnumerable<GeometryHitTestResult> GetVisualsAt(this Visual visual, Geometry geometry, Func<Visual, bool> filter)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (geometry is null) throw new ArgumentNullException(nameof(geometry));
            if (filter is null) throw new ArgumentNullException(nameof(filter));
            var gBounds = geometry.Bounds;
            var results = new List<GeometryHitTestResult>();
            foreach (var v in visual.GetSelfAndVisualDescendants())
            {
                if (!filter(v)) continue;
                if (v.Bounds.Intersects(gBounds))
                    results.Add(new GeometryHitTestResult(v, IntersectionResult.Intersects));
            }
            return results;
        }

        public static bool IsAttachedToVisualTree(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualRoot != null;
        }

        public static bool IsVisualAncestorOf(this Visual? visual, Visual? target)
        {
            var cur = target?.VisualParent;
            while (cur != null)
            {
                if (ReferenceEquals(cur, visual)) return true;
                cur = cur.VisualParent;
            }
            return false;
        }

        public static IEnumerable<Visual> SortByZIndex(this IEnumerable<Visual> elements)
        {
            if (elements is null) throw new ArgumentNullException(nameof(elements));
            return elements.Select((v, i) => (v, i)).OrderBy(x => x.v.ZIndex).ThenBy(x => x.i).Select(x => x.v);
        }
    }
}
