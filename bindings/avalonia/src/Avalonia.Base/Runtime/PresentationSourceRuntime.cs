#nullable enable
// What shows a tree: its root says it (IPresentationSource), and FerroUI finds what is at a place.
using Avalonia.Rendering;
using Avalonia.VisualTree;

namespace Avalonia
{
    public partial class Visual
    {
        private static readonly ConditionalWeakTable<Visual, IPresentationSource> s_sources = new();

        /// <summary>What shows the tree this element is in; a tree in no window, popup or other root that lays out has none.</summary>
        internal IPresentationSource? PresentationSource => VisualRoot is { } root and (ILayoutRoot or IPresentationSource) ? SourceOf(root) : null;

        internal static IPresentationSource SourceOf(Visual root) => root as IPresentationSource ?? s_sources.GetValue(root, static root => new FerroPresentationSource(root));
    }
}

namespace Avalonia.Rendering
{
    internal sealed unsafe partial class FerroPresentationSource(Visual root) : IPresentationSource, IHitTester
    {
        public Visual? RootVisual => root;
        public double RenderScaling => (root as ILayoutRoot)?.LayoutScaling ?? 1;
        IPlatformSettings? IPresentationSource.PlatformSettings => DefaultPlatformSettings.Current;
        IRenderer IPresentationSource.Renderer => throw new NotSupportedException("FerroUI renders, and has no renderer in .NET.");
        IHitTester IPresentationSource.HitTester => this;
        IInputRoot IPresentationSource.InputRoot => root as IInputRoot ?? throw new NotSupportedException($"{root.GetType()} takes no input.");
        ILayoutRoot IPresentationSource.LayoutRoot => root as ILayoutRoot ?? throw new NotSupportedException($"{root.GetType()} lays nothing out.");
        Size IPresentationSource.ClientSize => root.Bounds.Size;
        PixelPoint? IPresentationSource.PointToScreen(Point point) => root.PointToScreen(point);
        Point? IPresentationSource.PointToClient(PixelPoint point) => root.PointToClient(point);

        public IEnumerable<Visual> HitTest(Point p, Visual root, Func<Visual, bool>? filter) => Test(root, p, null, isFirst: false, filter).ConvertAll(static hit => hit.VisualHit);
        public IEnumerable<GeometryHitTestResult> HitTest(Geometry geometry, Visual root, Func<Visual, bool> filter) => Test(root, default, geometry, isFirst: false, filter);
        public Visual? HitTestFirst(Point p, Visual root, Func<Visual, bool>? filter) => Test(root, p, null, isFirst: true, filter) is [var hit, ..] ? hit.VisualHit : null;
        public GeometryHitTestResult? HitTestFirst(Geometry geometry, Visual root, Func<Visual, bool>? filter) => Test(root, default, geometry, isFirst: true, filter) is [var hit, ..] ? hit : null;

        /// <summary>What is at a point of an element or meets a geometry, of the elements that count (`ferro_avalonia_hit_test`).</summary>
        internal static List<GeometryHitTestResult> Test(Visual? visual, Point p, Geometry? geometry, bool isFirst, Func<Visual, bool>? filter, int elements = 0)
        {
            if (visual is null) return [];
            int count;
            FerroHit* hits;
            var state = filter is null ? default : GCHandle.Alloc(filter);
            try { hits = FerroCalls.HitTest(visual.FerroHandle, p.X, p.Y, geometry?.FerroHandle ?? 0, isFirst, elements, (void*)GCHandle.ToIntPtr(state), &CountsCalled, &count); }
            finally { if (filter != null) state.Free(); }
            var found = new List<GeometryHitTestResult>(count);
            foreach (ref readonly var hit in new ReadOnlySpan<FerroHit>(hits, count))
                if (FerroElementBridge.ElementOfData((nint)hit.Element) is Visual element) found.Add(new GeometryHitTestResult(element, (IntersectionResult)hit.How));
            return found;
        }

        /// <summary>Whether an element counts: a part only FerroUI knows does.</summary>
        private static bool Counts(Func<Visual, bool> filter, Visual? visual) => visual is null || filter(visual);
    }
}
