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

        /// <summary>The object of a handle, whose reference it takes over. One FerroUI made itself gets an object of its class, or the one
        /// <paramref name="make"/> makes; null where that is no <typeparamref name="T"/>.</summary>
        public static T? Take<T>(ulong handle, Func<AvaloniaObject>? make = null) where T : AvaloniaObject
        {
            if (handle == 0) return null;
            if (FerroElementBridge.ElementOf(handle) is var known && known is not null || (make ??= MakerOf(FerroNative.Api->TypeOf(handle))) is null)
            {
                FerroElementBridge.Release(handle);
                return known as T;
            }
            (t_isTaking, t_taken) = (true, handle);
            Interlocked.Increment(ref s_taking);
            AvaloniaObject taken;
            try { taken = make(); }
            finally
            {
                (t_isTaking, t_taken) = (false, 0);
                Interlocked.Decrement(ref s_taking);
            }
            taken.Taken();
            return taken as T;
        }

        /// <summary>An object is being made for one FerroUI has: its values are there already, and FerroUI does with it what it did.</summary>
        public static bool IsTaking => s_taking != 0 && t_isTaking;
        [ThreadStatic] private static bool t_isTaking;
        [ThreadStatic] private static ulong t_taken;
        /// <summary>How many threads do that: none most of the time, which this finds without a look at the thread.</summary>
        private static int s_taking;

        /// <summary>Whether the object that is being made is the one for the handle, and not one that has it as a part.</summary>
        internal static bool IsFor(out ulong handle)
        {
            (handle, t_taken) = (t_taken, 0);
            return handle != 0;
        }
    }

    public partial class AvaloniaObject
    {
        /// <summary>What FerroUI calls the first object of its class for: the members an application overrides, and what a class of this package needs for every
        /// object (<c>bridge.json</c>).</summary>
        private protected virtual FerroHooks OverriddenMembers() => 0;

        /// <summary>The object was made for one FerroUI has: reads what it keeps beside its properties, and hears what FerroUI computes.</summary>
        private protected virtual void OnTaken()
        {
            foreach (var name in (this is StyledElement ? null : ReportedProperties.Of(GetType().Name)) ?? [])
            {
                if (AvaloniaPropertyRegistry.Instance.FindRegistered(this, name) is not { } property) continue;
                property.ReportOf(this);
                property.ReadBack(this);
            }
        }

        /// <summary>FerroUI knows the object from now on, and gives it again for the same handle. An element told it already, with what its class overrides.</summary>
        internal void Taken()
        {
            if (this is not StyledElement) FerroElementBridge.Attach(_ferroHandle, _weak, 0);
            OnTaken();
        }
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
            Changed += (_, _) => Read();
            Read();

            unsafe void Read()
            {
                Matrix matrix;
                FerroAbi.Check(FerroAbi.ferro_matrix_transform_matrix(FerroHandle, &matrix));
                using (Adopting(MatrixProperty)) SetCurrentValue(MatrixProperty, matrix);
            }
        }
    }
}
