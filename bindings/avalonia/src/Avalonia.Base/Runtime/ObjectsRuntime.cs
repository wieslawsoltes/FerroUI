#nullable enable
using System;
using System.Collections.Generic;
using FerroUI.Avalonia.Interop;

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
            return AvaloniaObject.Existing(handle, () => (T)s_classes[FerroNative.Api->TypeOf(handle)]());
        }
    }
}
