namespace Avalonia.Utilities;

public partial class WeakEvent<TSender, TEventArgs>
{
    /// <summary>The one handler an event of an object has, for all who hear it, none of whom it keeps: most events have one, which has a place of its own, and those after
    /// it are in a weak table of .NET, which forgets those that are gone. One that leaves keeps its place there for when it comes again, as a binding that was hidden.</summary>
    private sealed class Subscription(WeakEvent<TSender, TEventArgs> of, TSender target)
    {
        private readonly WeakReference<IWeakEventSubscriber<TEventArgs>> _first = new(null!);
        private ConditionalWeakTable<IWeakEventSubscriber<TEventArgs>, StrongBox<int>>? _others;
        private Action? _unsubscribe;
        /// <summary>How many hear it, below 0 when it is over. Who is gone and did not leave counts until the event is raised.</summary>
        private int _heard;

        internal bool Add(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_heard < 0) return false;
                _unsubscribe ??= of._subscribe(target, OnEvent);
                if (_others != null || _first.TryGetTarget(out _)) (_others ??= new()).GetOrCreateValue(subscriber).Value++;
                else { _first.SetTarget(subscriber); _heard = 0; }
                return ++_heard > 0;
            }
        }

        internal void Remove(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_first.TryGetTarget(out var first) && first == subscriber) _first.SetTarget(null!);
                else if (_others?.TryGetValue(subscriber, out var times) == true && times.Value > 0) times.Value--;
                else return;
                if (--_heard == 0) EndUnheard();
            }
        }

        private void EndUnheard()
        {
            if (_heard < 0 || _first.TryGetTarget(out _) || _others?.Any(static one => one.Value.Value > 0) == true) return;
            _heard = -1;
            _unsubscribe?.Invoke();
            of._subscriptions.Remove(target);
        }

        private void OnEvent(object? sender, TEventArgs e)
        {
            // Who comes while the event is raised hears the next one.
            using var others = _others?.AsEnumerable().GetEnumerator();
            bool isHeard = _first.TryGetTarget(out var first);
            if (isHeard) first!.OnEvent(target, of, e);
            while (others?.MoveNext() == true)
                for (int times = others.Current.Value.Value; times > 0; times--, isHeard = true) others.Current.Key.OnEvent(target, of, e);
            if (!isHeard) lock (_first) EndUnheard();
        }
    }
}
