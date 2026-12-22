#nullable enable
using System.Diagnostics.CodeAnalysis;
using Avalonia.Rendering.SceneGraph;

namespace Avalonia.Media
{
    /// <summary>A drawing of FerroUI. Its calls wait as records in the ring (`drawing.rs`), and go when the drawing ends or something else is asked.</summary>
    /// <param name="isOwn">Whether the caller ends the drawing, as one into a bitmap or a group.</param>
    internal sealed unsafe partial class FerroDrawingContext(long drawing, bool isOwn = false) : DrawingContext
    {
        /// <summary>Records a call. An object it draws with may change or go after this, so such a record is drawn at once.</summary>
        private void Record(FerroDraw what, ulong known, in FerroPaint fill, in FerroStroke stroke, params ReadOnlySpan<double> numbers)
        {
            var ring = FerroSharedRing.GetOrInit();
            ring.EnqueueDraw((ushort)what, drawing, known, fill, stroke, numbers);
            if ((known | fill.Object | stroke.Object | stroke.Paint.Object) != 0) ring.Flush();
        }

        /// <summary>Draws a line or a layout, and says how many runs in it an application draws itself.</summary>
        internal int DrawText(ulong text, Point origin)
        {
            FerroSharedRing.FlushIfPending();
            int own = FerroImports.TextDraw(drawing, text, origin.X, origin.Y);
            FerroNative.Check(Math.Min(own, 0));
            return own;
        }

        public override void Custom(ICustomDrawOperation custom)
        {
            FerroSharedRing.FlushIfPending();
            ImmediateDrawingContext.Draw(drawing, custom);
        }

        protected override void DisposeCore()
        {
            FerroSharedRing.FlushIfPending();
            if (isOwn) FerroImports.DrawingEnd(drawing);
        }
    }

    /// <summary>What a backend lends an operation of an application while it draws.</summary>
    internal abstract class CanvasFeature
    {
        internal abstract void Begin(nint canvas, double opacity);
        internal abstract void End();
    }

    /// <summary>Names the class that lends what an interface says, on that interface: only a program that asks for it has the class.</summary>
    [AttributeUsage(AttributeTargets.Interface)]
    internal sealed class LentByAttribute([DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicParameterlessConstructor)] Type by) : Attribute
    {
        internal CanvasFeature Make() => (CanvasFeature)Activator.CreateInstance(by)!;
    }

    public sealed unsafe partial class ImmediateDrawingContext
    {
        [ThreadStatic] private static ImmediateDrawingContext? t_free;
        private nint _canvas;
        private double _opacity;
        private CanvasFeature? _feature;

        public object? TryGetFeature(Type type)
        {
            if (_canvas == 0) return null;
            if (!type.IsInstanceOfType(_feature))
            {
                if (Attribute.GetCustomAttribute(type, typeof(LentByAttribute)) is not LentByAttribute lent) return null;
                _feature?.End();
                _feature = lent.Make();
            }
            _feature!.Begin(_canvas, _opacity);
            return _feature;
        }

        /// <summary>Adds an operation to a drawing, which FerroUI has until it drops it (`custom_draw.rs`).</summary>
        internal static void Draw(long drawing, ICustomDrawOperation operation)
        {
            var (bounds, held) = (operation.Bounds, GCHandle.Alloc(operation));
            int status = FerroNative.Api->CtxDrawCustom(drawing, bounds.X, bounds.Y, bounds.Width, bounds.Height, GCHandle.ToIntPtr(held), (void*)(delegate* unmanaged[Cdecl]<long, void*, double, void>)&RenderCalled,
                (void*)(delegate* unmanaged[Cdecl]<long, double, double, byte>)&HitTestCalled, (void*)(delegate* unmanaged[Cdecl]<long, void>)&DropCalled);
            if (status < 0) held.Free();
            FerroNative.Check(status);
        }

        private static void Render(ICustomDrawOperation operation, nint canvas, double opacity)
        {
            var context = t_free ?? new();
            (t_free, context._canvas, context._opacity) = (null, canvas, opacity);
            try { operation.Render(context); }
            finally
            {
                context._feature?.End();
                (t_free, context._canvas) = (context, 0);
            }
        }

        private static bool HitTest(ICustomDrawOperation operation, double x, double y) => operation.HitTest(new Point(x, y));

        private static void Drop(long operation)
        {
            var held = GCHandle.FromIntPtr((nint)operation);
            try { ((ICustomDrawOperation)held.Target!).Dispose(); }
            finally { held.Free(); }
        }
    }
}
