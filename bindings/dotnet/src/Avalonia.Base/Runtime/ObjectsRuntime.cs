using System.Collections.Generic;

namespace Avalonia
{
    /// <summary>The objects of .NET for those FerroUI gives back.</summary>
    internal static unsafe class FerroObjects
    {
        /// <summary>What makes the objects of the classes that were asked for last, each at a place its number finds. On the UI thread.</summary>
        private static (long Type, Func<AvaloniaObject>? Make)[] s_recent = new (long, Func<AvaloniaObject>?)[256];
        private static Makers? s_makers;
        /// <summary>What makes the objects of the classes of another assembly, by their numbers, and the class it is in, which keeps its code for as long as this is here.</summary>
        private sealed class Makers(Type of, Makers? next) { public delegate*<long, Func<AvaloniaObject>?> Maker; public readonly Type Of = of; public readonly Makers? Next = next; }
        /// <summary>Adds what makes the objects of the classes of another assembly (<c>FerroClasses.g.cs</c>): one may be loaded later than the first object is made.</summary>
        internal static void Add(delegate*<long, Func<AvaloniaObject>?> maker, Type of) => (s_makers, s_recent) = (new Makers(of, s_makers) { Maker = maker }, new (long, Func<AvaloniaObject>?)[256]);

        /// <summary>What makes the object of a class of FerroUI: for one .NET does not have, that of the nearest class above it.</summary>
        private static Func<AvaloniaObject>? MakerOf(long type)
            => s_recent[(int)type & 255] is var recent && recent.Type == type ? recent.Make : (s_recent[(int)type & 255] = (type, Find(type))).Make;

        private static Func<AvaloniaObject>? Find(long type)
        {
            for (; type != 0; type = FerroImports.BaseType(type))
            {
                if (FerroNative.IsLinked && FerroClassMap.MakerOf(type) is { } known) return () => (AvaloniaObject)known()!;
                for (var one = s_makers; one != null; one = one.Next) if (one.Maker(type) is { } make) return make;
                if (!FerroNative.IsLinked && global::FerroUI.Avalonia.Generated.Avalonia_Base_Classes.Of(type) is { } own) return own;
            }
            return null;
        }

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

        /// <summary>The object for one of FerroUI that has none, at its address; null for a class .NET does not have. Where it is on a <paramref name="way"/> down a tree,
        /// whose last step has it as a child, those after it that have none get theirs too, for which there is <paramref name="room"/>: all FerroUI does for them is one call.</summary>
        [SkipLocalsInit]
        internal static object? Take(nint place, Func<object>? make = null, ReadOnlySpan<(AvaloniaObject Of, uint Next, uint Version)> way = default, bool isVisual = false, int room = 1)
        {
            way = room == 1 ? default : way[Math.Max(way.Length - 32, 0)..];
            var steps = stackalloc WayStep[32];
            for (int i = 0; i < way.Length; i++) steps[i] = new() { Element = (void*)way[i].Of._address, Next = way[i].Next };
            var made = stackalloc FerroMade[room];
            var taken = stackalloc Taken[room];
            FerroChanges.TakeIfPending();
            int count = FerroImports.Take((void*)place, steps, way.Length, isVisual, (uint)AvaloniaProperty.HeardOfAll, made, taken, room);
            FerroElements.Fill(made, count);
            var (first, owner, of, around) = ((object?)null, (StyledElement?)null, (nint)0, (nint)s_taken);
            try
            {
                for (int i = 0; i < count; i++)
                {
                    // One of these may ask for another of them while it is made, which gets its object then.
                    if (GCHandle.FromIntPtr((nint)made[i].Record->Data).Target != null || (make ?? MakerOf(taken[i].Class)) is not { } maker) continue;
                    s_taken = made + i;
                    var one = maker();
                    s_taken = (FerroMade*)around;
                    if (taken[i].Owner != of) owner = Unsafe.As<StyledElement>(FerroElementBridge.ElementOfData(of = taken[i].Owner));
                    if (owner != null) owner.KeepPart(one);
                    else (one as AvaloniaObject)?.Taken();
                    if (i == 0) first = one;
                }
            }
            finally
            {
                // The look after the next collection gives back what has no object. On another thread there is none of all this.
                if (count > 0) { s_taken = (FerroMade*)around; FerroImports.ElementsMade(made, count, true); }
            }
            return first;
        }

        /// <summary>An object is being made for one FerroUI has: its values are there already, and FerroUI does with it what it did.</summary>
        public static bool IsTaking => s_taken != null && FerroNative.IsUiThread;
        /// <summary>What FerroUI has for that object, 1 once it has it, null most of the time. Only the UI thread makes one.</summary>
        private static FerroMade* s_taken;

        /// <summary>What FerroUI has for the object that is being made, null for one that is a part of it.</summary>
        internal static FerroMade* ForThis() { var taken = s_taken; s_taken = (FerroMade*)1; return taken != (FerroMade*)1 ? taken : null; }
    }
}
