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

        internal long Drawing => drawing;

        /// <summary>FerroUI has the operation until it disposes it (<c>custom_draw.rs</c>).</summary>
        public override void Custom(ICustomDrawOperation custom)
        {
            FerroSharedRing.FlushIfPending();
            var (bounds, held) = (custom.Bounds, GCHandle.Alloc(custom));
            int status = FerroImports.CustomDraw(drawing, (void*)GCHandle.ToIntPtr(held), bounds.X, bounds.Y, bounds.Width, bounds.Height);
            if (status != 0) held.Free();
            FerroNative.Check(status);
        }

        protected override void DisposeCore()
        {
            FerroSharedRing.FlushIfPending();
            if (isOwn) FerroImports.DrawingEnd(drawing);
        }
    }

    /// <summary>Names the class that lends what an interface says, on that interface, until it is disposed: only a program that asks for it has the class.</summary>
    [AttributeUsage(AttributeTargets.Interface)]
    internal sealed class LentByAttribute([DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicConstructors)] Type by) : Attribute
    {
        internal IDisposable Make(ImmediateDrawingContext context) => (IDisposable)Activator.CreateInstance(by, context)!;
    }

    public sealed unsafe partial class ImmediateDrawingContext
    {
        [ThreadStatic] private static ImmediateDrawingContext? t_free;
        private IDisposable? _feature;
        internal nint Canvas;
        internal double Opacity;

        public object? TryGetFeature(Type type)
            => Canvas != 0 && type.IsInstanceOfType(_feature ??= (Attribute.GetCustomAttribute(type, typeof(LentByAttribute)) as LentByAttribute)?.Make(this)) ? _feature : null;

        private static void Render(ICustomDrawOperation operation, nint canvas, double opacity)
        {
            var context = t_free ?? new();
            (t_free, context.Canvas, context.Opacity) = (null, canvas, opacity);
            try { operation.Render(context); }
            finally
            {
                context._feature?.Dispose();
                (t_free, context.Canvas) = (context, 0);
            }
        }
    }
}
