#nullable enable
using FerroAbi = global::FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    /// <summary>The objects of .NET for those FerroUI gives back.</summary>
    internal static unsafe class FerroObjects
    {
        private static Dictionary<long, Func<AvaloniaObject>>? s_classes;

        /// <summary>Adds what makes the objects of an assembly, by the numbers of their classes (<c>FerroClasses.g.cs</c>).</summary>
        internal static event Action<Dictionary<long, Func<AvaloniaObject>>>? Filling;

        /// <summary>What makes the object of a class of FerroUI: for one .NET does not have, that of the nearest class above it.</summary>
        private static Func<AvaloniaObject>? MakerOf(long type)
        {
            if (s_classes is null) Filling?.Invoke(s_classes = []);
            Func<AvaloniaObject>? make = null;
            for (long at = type; at != 0 && !s_classes.TryGetValue(at, out make); at = FerroImports.BaseType(at)) { }
            if (make != null) s_classes[type] = make;
            return make;
        }

        /// <summary>The object of a handle, whose reference it takes over. One FerroUI made itself gets an object of its class, or null
        /// where that is no <typeparamref name="T"/>.</summary>
        public static T? Take<T>(ulong handle) where T : AvaloniaObject
        {
            if (handle == 0) return null;
            if (FerroElementBridge.ElementOf(handle) is { } known)
            {
                FerroElementBridge.Release(handle);
                return known as T;
            }
            if (MakerOf(FerroNative.Api->TypeOf(handle)) is not { } make)
            {
                FerroElementBridge.Release(handle);
                return null;
            }
            AvaloniaObject? taken;
            t_isTaking = true;
            System.Threading.Interlocked.Increment(ref s_taking);
            try { taken = AvaloniaObject.Existing(handle, make); }
            finally
            {
                t_isTaking = false;
                System.Threading.Interlocked.Decrement(ref s_taking);
            }
            taken?.Taken();
            return taken as T;
        }

        /// <summary>An object is being made for one FerroUI has: its values are there already, and FerroUI does with it what it did.</summary>
        public static bool IsTaking => s_taking != 0 && t_isTaking;
        [ThreadStatic] private static bool t_isTaking;
        private static int s_taking;
    }

    public partial class AvaloniaObject
    {
        /// <summary>The object was made for one FerroUI has: reads what it keeps beside its properties.</summary>
        private protected virtual void OnTaken() { }

        internal void Taken() => OnTaken();
    }
}

namespace Avalonia.Media
{
    public abstract partial class Geometry
    {
        private protected override unsafe void OnTaken()
        {
            ulong transform;
            FerroAbi.Check(FerroAbi.ferro_geometry_transform(FerroHandle, &transform));
            if (FerroObjects.Take<Transform>(transform) is { } taken) using (Adopting(TransformProperty)) SetCurrentValue(TransformProperty, taken);
        }
    }

    public sealed partial class MatrixTransform
    {
        /// <summary>One of FerroUI changes there, as that of an element a control turns.</summary>
        private protected override void OnTaken()
        {
            Read();
            Changed += (_, _) => Read();
        }

        private unsafe void Read()
        {
            Matrix matrix;
            FerroAbi.Check(FerroAbi.ferro_matrix_transform_matrix(FerroHandle, &matrix));
            using (Adopting(MatrixProperty)) SetCurrentValue(MatrixProperty, matrix);
        }
    }
}
