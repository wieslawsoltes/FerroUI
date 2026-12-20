#nullable enable
using System;
using System.Collections.Generic;
using FerroUI.Avalonia.Interop;
using FerroAbi = global::FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    /// <summary>The objects of .NET for those FerroUI gives back.</summary>
    internal static unsafe class FerroObjects
    {
        private static Dictionary<long, Func<AvaloniaObject>>? s_classes;

        /// <summary>Adds what makes the objects of an assembly, by the numbers of their classes (<c>FerroClasses.g.cs</c>).</summary>
        internal static event Action<Dictionary<long, Func<AvaloniaObject>>>? Filling;

        /// <summary>The object of a handle, whose reference it takes over. One FerroUI made itself gets an object of its class, or null
        /// where .NET has none.</summary>
        public static T? Take<T>(ulong handle) where T : AvaloniaObject
        {
            if (handle == 0) return null;
            if (s_classes is null) Filling?.Invoke(s_classes = []);
            if (FerroElementBridge.ElementOf(handle) is not T && !s_classes.ContainsKey(FerroNative.Api->TypeOf(handle)))
            {
                FerroElementBridge.Release(handle);
                return null;
            }
            bool isNew = FerroElementBridge.ElementOf(handle) is not T;
            var taken = AvaloniaObject.Existing(handle, () =>
            {
                IsTaking = true;
                try { return (T)s_classes[FerroNative.Api->TypeOf(handle)](); }
                finally { IsTaking = false; }
            });
            if (isNew) taken?.Taken();
            return taken;
        }

        /// <summary>An object is being made for one FerroUI has: its values are there already.</summary>
        [ThreadStatic] public static bool IsTaking;
    }

    public partial class AvaloniaObject
    {
        /// <summary>The object was made for one FerroUI has: reads what it keeps beside its properties.</summary>
        private protected virtual void OnTaken() { }

        internal void Taken() => OnTaken();

        /// <summary>What a debugger shows of the object.</summary>
        internal string DebugDisplay => GetDebugDisplay(includeContent: true);

        internal string GetDebugDisplay(bool includeContent)
        {
            var builder = new System.Text.StringBuilder();
            BuildDebugDisplay(builder, includeContent);
            return builder.ToString();
        }

        internal virtual void BuildDebugDisplay(System.Text.StringBuilder builder, bool includeContent) => builder.Append(GetType().Name);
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

    public partial class PolylineGeometry
    {
        private protected override unsafe void OnTaken()
        {
            base.OnTaken();
            int rule;
            FerroAbi.Check(FerroAbi.ferro_polyline_geometry_fill_rule(FerroHandle, &rule));
            FillRule = (FillRule)rule;
        }
    }
}
