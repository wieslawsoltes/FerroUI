#nullable enable
using System.Diagnostics.CodeAnalysis;
using Avalonia.Rendering.SceneGraph;

namespace Avalonia.Media
{
    /// <summary>A drawing of FerroUI. Its calls are records in the ring (<c>drawing.rs</c>), which FerroUI draws when `Render` returns, and before anything that may change what they name.</summary>
    /// <param name="isOwn">Whether the caller ends the drawing, as one into a bitmap or a group.</param>
    internal sealed unsafe partial class FerroDrawingContext(long drawing, bool isOwn = false) : DrawingContext
    {
        /// <summary>What a record names, until it is drawn.</summary>
        private static List<object?> Kept => FerroSharedRing.GetOrInit().Kept;

        /// <summary>Records a call. FerroUI follows the brushes, pens and geometries of an element that is drawn: what they become is seen, now or later. In a bitmap they are drawn as they
        /// are now, and so is every other object.</summary>
        private void Record(FerroDraw what, ulong known, in FerroPaint fill, in FerroStroke stroke, params ReadOnlySpan<double> numbers)
        {
            var ring = FerroSharedRing.GetOrInit();
            ring.EnqueueDraw((ushort)what, drawing, known, fill, stroke, numbers);
            // The handle of an object is one without the highest bit.
            if ((long)known > 0 && (isOwn || what is not (FerroDraw.DrawGeometry or FerroDraw.PushGeometryClip)) || isOwn && ((long)fill.Object > 0 || (long)stroke.Object > 0)) ring.Flush();
        }

        internal long Drawing => drawing;

        /// <summary>Draws a line or a layout of lines without anything an application draws itself.</summary>
        internal void DrawLines(FerroOwned text, Point origin) => Record(FerroDraw.DrawText, text.ForRecord(Kept), default, default, origin.X, origin.Y);

        /// <summary>FerroUI has the operation until it disposes it (<c>custom_draw.rs</c>).</summary>
        public override void Custom(ICustomDrawOperation custom)
        {
            FerroChanges.TakeIfPending(); ImmediateDrawingContext.Start();
            var (bounds, held) = (custom.Bounds, GCHandle.Alloc(custom));
            int status = FerroImports.CustomDraw(drawing, (void*)GCHandle.ToIntPtr(held), bounds.X, bounds.Y, bounds.Width, bounds.Height);
            if (status != 0) held.Free();
            FerroNative.Check(status);
        }

        protected override void DisposeCore()
        {
            if (Kept.Count > 0) FerroSharedRing.GetOrInit().Flush();
            FerroChanges.TakeIfPending();
            if (isOwn) FerroImports.DrawingEnd(drawing);
        }
    }

    /// <summary>Names the class that lends what an interface says, on that interface, until it is disposed: only a program that asks for it has the class.</summary>
    [AttributeUsage(AttributeTargets.Interface)]
    internal sealed class LentByAttribute([DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicConstructors)] Type by) : Attribute
    {
        internal IDisposable Make(ImmediateDrawingContext context) => (IDisposable)Activator.CreateInstance(by, context)!;
    }

    /// <summary>The records of an operation of an application, on the thread that draws the frame (<c>immediate_drawing.rs</c>).</summary>
    internal sealed unsafe class OperationRecords : FerroRecords
    {
        private FerroImmediateDrawing* _drawing;

        internal FerroImmediateDrawing* Drawing
        {
            get => _drawing != null ? _drawing : throw new ObjectDisposedException(nameof(ImmediateDrawingContext));
            set => _drawing = value;
        }

        internal void Add(FerroDraw what, ulong known, in FerroPaint fill, in FerroStroke stroke, ReadOnlySpan<double> numbers)
        {
            var to = Drawing;
            if (to->IsLent != 0) throw new InvalidOperationException("The underlying graphics API is currently leased");
            Add(to->Buffer, to->Capacity, &to->WritePos, (ushort)what, 0, known, fill, stroke, numbers);
        }

        protected override void Draw() => FerroImports.ImmediateFlush(Drawing);
    }

    public sealed unsafe partial class ImmediateDrawingContext
    {
        [ThreadStatic] private static ImmediateDrawingContext? t_free;
        internal readonly OperationRecords Records = new();
        private IDisposable? _feature;
        private int _level;
        private List<object?> Kept => Records.Kept;

        public Matrix CurrentTransform
        {
            get
            {
                Records.Flush();
                return *(Matrix*)Records.Drawing->Transform;
            }
        }

        public object? TryGetFeature(Type type)
            => FerroImports.ImmediateLends(Records.Drawing) && type.IsInstanceOfType(_feature ??= (Attribute.GetCustomAttribute(type, typeof(LentByAttribute)) as LentByAttribute)?.Make(this)) ? _feature : null;

        private void Record(FerroDraw what, ulong known, in FerroPaint fill, in FerroStroke stroke, params ReadOnlySpan<double> numbers) => Records.Add(what, known, fill, stroke, numbers);

        private void Pop(int level)
        {
            if (level != _level) throw new InvalidOperationException("Wrong Push/Pop state order");
            Record(FerroDraw.Pop, 0, default, default);
            _level--;
        }

        public void Dispose()
        {
            while (_level > 0) Pop(_level);
        }

        /// <summary>FerroUI draws the records after this. Those that name an object of .NET are drawn while that lives.</summary>
        internal static void Render(object drawn, FerroImmediateDrawing* drawing)
        {
            var context = t_free ?? new();
            (t_free, context._level) = (null, 0);
            context.Records.Drawing = drawing;
            try
            {
                if (drawn is ICustomDrawOperation operation) operation.Render(context);
                else ((Rendering.Composition.CompositionCustomVisualHandler)drawn).OnRender(context);
            }
            finally
            {
                context._feature?.Dispose();
                if (context.Kept.Count > 0) context.Records.Flush();
                context.Records.Drawing = null;
                t_free = context;
            }
        }

        public readonly partial struct PushedState
        {
            private readonly ImmediateDrawingContext? _context;
            private readonly int _level;
            internal PushedState(ImmediateDrawingContext context, int level) => (_context, _level) = (context, level);
            public void Dispose() => _context?.Pop(_level);
        }
    }

    /// <summary>The glyphs of a run as they were, for any thread.</summary>
    internal sealed class ImmutableGlyphRunReference(ulong picture) : IImmutableGlyphRunReference, IFerroOwned
    {
        private readonly FerroOwned _picture = new(picture);
        public ulong FerroHandle => _picture.Handle;
        public void Dispose() => _picture.Release();
    }
}
