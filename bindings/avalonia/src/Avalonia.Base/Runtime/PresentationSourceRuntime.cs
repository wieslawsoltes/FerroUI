#nullable enable
// What shows a tree: its root says it (IPresentationSource), and FerroUI finds what is at a place.
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public partial class Visual
    {
        private static readonly ConditionalWeakTable<Visual, IPresentationSource> s_sources = new();

        /// <summary>What shows the tree this element is in; a tree in no window, popup or other root that lays out has none.</summary>
        internal IPresentationSource? PresentationSource => VisualRoot is { } root and (ILayoutRoot or IPresentationSource) ? SourceOf(root) : null;

        internal static IPresentationSource SourceOf(Visual root) => root as IPresentationSource ?? s_sources.GetValue(root, static root => new FerroPresentationSource(root));

        internal IReadOnlyList<Visual> TypedVisualChildren => HasVisualChildren ? VisualChildren : Array.Empty<Visual>();
    }
}

namespace Avalonia.Rendering
{
    internal sealed class FerroPresentationSource(Visual root) : IPresentationSource, IHitTester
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

        public IEnumerable<Visual> HitTest(Point p, Visual root, Func<Visual, bool>? filter)
        {
            foreach (var hit in Test(root, p, null, isFirst: false, filter)) yield return hit.VisualHit;
        }

        public IEnumerable<GeometryHitTestResult> HitTest(Geometry geometry, Visual root, Func<Visual, bool> filter) => Test(root, default, geometry, isFirst: false, filter);
        public Visual? HitTestFirst(Point p, Visual root, Func<Visual, bool>? filter) => Test(root, p, null, isFirst: true, filter) is [var hit, ..] ? hit.VisualHit : null;
        public GeometryHitTestResult? HitTestFirst(Geometry geometry, Visual root, Func<Visual, bool>? filter) => Test(root, default, geometry, isFirst: true, filter) is [var hit, ..] ? hit : null;

        private sealed class Hits(Func<Visual, bool>? filter)
        {
            public readonly Func<Visual, bool>? Filter = filter;
            public readonly List<GeometryHitTestResult> Found = [];
        }

        private static unsafe List<GeometryHitTestResult> Test(Visual visual, Point p, Geometry? geometry, bool isFirst, Func<Visual, bool>? filter)
        {
            var hits = new Hits(filter);
            FerroSharedRing.FlushIfPending();
            var state = GCHandle.Alloc(hits);
            try { FerroElementBridge.Call(() => FerroImports.HitTest(visual.FerroHandle, p.X, p.Y, geometry?.FerroHandle ?? 0, isFirst, (void*)GCHandle.ToIntPtr(state), &Counts, &OnFound)); }
            finally { state.Free(); }
            return hits.Found;
        }

        private static unsafe Hits At(void* state) => (Hits)GCHandle.FromIntPtr((nint)state).Target!;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe int Counts(void* state, void* element)
        {
            try { return At(state).Filter is not { } filter || FerroElementBridge.ElementOfData((nint)element) is not Visual visual || filter(visual) ? 1 : 0; }
            catch (Exception e)
            {
                FerroElementBridge.Failed(e);
                return 0;
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe void OnFound(void* state, void* element, int how)
        {
            // The parts of an element that only FerroUI knows are the element.
            var found = At(state).Found;
            if (FerroElementBridge.ElementOfData((nint)element) is Visual visual && !(found.Count > 0 && found[^1].VisualHit == visual)) found.Add(new GeometryHitTestResult(visual, (IntersectionResult)how));
        }
    }
}
