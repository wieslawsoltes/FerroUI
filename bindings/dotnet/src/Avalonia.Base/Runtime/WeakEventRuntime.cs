using System.Buffers;

namespace Avalonia.Utilities;

public partial class WeakEvent
{
    /// <summary>One who hears an event, and how many times. The same class for every event: the table of them is compiled for just that.</summary>
    private protected sealed class Place
    {
        public readonly WeakReference<object> Who = new(null!);
        public Place? Next;
        public int Hash, Times;
    }

    /// <summary>Finds one by which object that is.</summary>
    private protected readonly struct Key(Place place) : IEquatable<Key>
    {
        private readonly Place _place = place;
        public override int GetHashCode() => _place.Hash;
        public bool Equals(Key other) => _place == other._place || _place.Who.TryGetTarget(out var one) && other._place.Who.TryGetTarget(out var two) && one == two;
    }
}

public partial class WeakEvent<TSender, TEventArgs>
{
    /// <summary>The one handler an event of an object has, for all who hear it, none of whom it keeps: most events have one, and those after it are in a table. One that
    /// leaves gives its place to the next that comes: a binding hears its source by another object each time its value is wanted again.</summary>
    private sealed class Subscription(WeakEvent<TSender, TEventArgs> of, TSender target)
    {
        private readonly WeakReference<IWeakEventSubscriber<TEventArgs>> _first = new(null!);
        private Dictionary<Key, Place>? _others;
        /// <summary>The places nobody has. With the first of them somebody is looked for.</summary>
        private Place? _free;
        private Action? _unsubscribe;
        /// <summary>How many hear it, below 0 when it is over. Who is gone and did not leave counts until the event is raised. It is written after the places are.</summary>
        private volatile int _heard;

        internal bool Add(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_heard < 0) return false;
                _unsubscribe ??= of._subscribe(target, OnEvent);
                if (_others is null && !_first.TryGetTarget(out _)) { _first.SetTarget(subscriber); _heard = 0; }
                else if (PlaceFor(subscriber) is var place && (_others ??= new()).TryAdd(new(place), place)) _free = place.Next;
                else _others[new(place)].Times++;
                return ++_heard > 0;
            }
        }

        internal void Remove(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_first.TryGetTarget(out var first) && first == subscriber) _first.SetTarget(null!);
                else if (_others is null || !_others.Remove(new(PlaceFor(subscriber)), out var place)) return;
                else if (--place.Times > 0) _others.Add(new(place), place);
                else (place.Next, _free) = (_free, place);
                Hear(_heard - 1);
            }
        }

        private Place PlaceFor(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            (_free ??= new()).Who.SetTarget(subscriber);
            (_free.Hash, _free.Times) = (RuntimeHelpers.GetHashCode(subscriber), 1);
            return _free;
        }

        /// <summary>So many are left. Without any it is over.</summary>
        private void Hear(int left)
        {
            if (_heard < 0 || (_heard = left) != 0) return;
            _heard = -1;
            _unsubscribe?.Invoke();
            of._subscriptions.Remove(target);
        }

        private void OnEvent(object? sender, TEventArgs e)
        {
            if (_heard == 1 && _first.TryGetTarget(out var first)) { first.OnEvent(target, of, e); return; }
            var (others, count) = (Array.Empty<IWeakEventSubscriber<TEventArgs>>(), 0);
            // Who comes while the event is raised hears the next one, and who leaves still this one.
            lock (_first)
            {
                if (_others != null)
                {
                    others = ArrayPool<IWeakEventSubscriber<TEventArgs>>.Shared.Rent(Math.Max(_heard, 0));
                    foreach (var (key, place) in _others)
                        if (!place.Who.TryGetTarget(out var one)) { _others.Remove(key); (place.Next, _free) = (_free, place); }
                        else for (int times = place.Times; times > 0; times--) others[count++] = Unsafe.As<IWeakEventSubscriber<TEventArgs>>(one);
                }
                Hear(_first.TryGetTarget(out first) ? count + 1 : count);
            }
            first?.OnEvent(target, of, e);
            foreach (var one in others.AsSpan(0, count)) one.OnEvent(target, of, e);
            ArrayPool<IWeakEventSubscriber<TEventArgs>>.Shared.Return(others, clearArray: true);
        }
    }
}
