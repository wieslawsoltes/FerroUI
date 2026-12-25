using System.Collections.Concurrent;

namespace Avalonia
{
    /// <summary>The objects of .NET for those FerroUI gives back.</summary>
    internal static unsafe class FerroObjects
    {
        private static ConcurrentDictionary<long, Func<AvaloniaObject>?> s_classes = new();
        private static Func<long, Func<AvaloniaObject>?>[] s_makers = [];

        /// <summary>Adds what makes the objects of the classes of an assembly, by their numbers (<c>FerroClasses.g.cs</c>): one may be loaded later
        /// than the first object is made.</summary>
        internal static void Add(Func<long, Func<AvaloniaObject>?> maker) => (s_makers, s_classes) = ([.. s_makers, maker], new());

        /// <summary>What makes the object of a class of FerroUI: for one .NET does not have, that of the nearest class above it.</summary>
        private static Func<AvaloniaObject>? MakerOf(long type) => s_classes.GetOrAdd(type, static type =>
        {
            for (long at = type; at != 0; at = FerroImports.BaseType(at))
            {
                if (FerroNative.IsLinked && FerroClassMap.MakerOf(at) is { } known) return () => (AvaloniaObject)known()!;
                foreach (var maker in s_makers) if (maker(at) is { } make) return make;
            }
            return null;
        });

        /// <summary>The object of a handle, whose reference it takes over. One FerroUI made itself gets an object of its class, or the one
        /// <paramref name="make"/> makes; null where that is no <typeparamref name="T"/>.</summary>
        public static T? Take<T>(ulong handle, Func<object>? make = null) where T : class
        {
            if (handle == 0) return null;
            var taken = FerroElementBridge.ObjectOf(FerroNative.Api->ManagedData(handle)) ?? Take((nint)FerroImports.ObjectAddress(handle), make);
            // The object has a reference of its own.
            FerroElementBridge.Release(handle);
            return taken as T;
        }

        /// <summary>The object for one of FerroUI that has none, at its address; null for a class .NET does not have. Where it is the child <paramref name="from"/> of an
        /// element on a way down a tree, those after it that have none get theirs too, for which there is <paramref name="room"/>: all FerroUI does for them is one call.</summary>
        internal static object? Take(nint place, Func<object>? make = null, nint below = 0, uint from = 0, bool isVisual = false, int room = 1)
        {
            var made = stackalloc FerroMade[room];
            var taken = stackalloc Taken[room];
            FerroChanges.TakeIfPending();
            int count = FerroImports.Take((void*)place, (void*)below, from, isVisual, (uint)AvaloniaProperty.HeardOfAll, made, taken, room);
            FerroElements.Fill(made, count);
            object? first = null;
            var around = t_taken;
            Interlocked.Increment(ref s_taking);
            try
            {
                for (int i = 0; i < count; i++)
                {
                    // One of these may ask for another of them while it is made, which gets its object then.
                    if (GCHandle.FromIntPtr((nint)made[i].Record->Data).Target != null || (make ?? MakerOf(taken[i].Class)) is not { } maker) continue;
                    t_taken = made + i;
                    var one = maker();
                    t_taken = around;
                    if (Unsafe.As<StyledElement>(FerroElementBridge.ElementOfData(taken[i].Owner)) is { } owner) owner.KeepPart(one);
                    else (one as AvaloniaObject)?.Taken();
                    if (i == 0) first = one;
                }
            }
            finally
            {
                t_taken = around;
                Interlocked.Decrement(ref s_taking);
                // The look after the next collection gives back what has no object.
                FerroImports.ElementsMade(made, count, true);
            }
            return first;
        }

        /// <summary>An object is being made for one FerroUI has: its values are there already, and FerroUI does with it what it did.</summary>
        public static bool IsTaking => s_taking != 0 && t_taken != null;
        /// <summary>What FerroUI has for that object, 1 once it has it, null most of the time.</summary>
        [ThreadStatic] private static FerroMade* t_taken;
        /// <summary>How many threads do that: none most of the time, which this finds without a look at the thread.</summary>
        private static int s_taking;

        /// <summary>What FerroUI has for the object that is being made, null for one that is a part of it.</summary>
        internal static FerroMade* ForThis()
        {
            var taken = t_taken;
            t_taken = (FerroMade*)1;
            return taken != (FerroMade*)1 ? taken : null;
        }
    }
}
