#nullable enable
namespace Avalonia.Utilities;

public partial class WeakEvent<TSender, TEventArgs>
{
    /// <summary>The one handler an event of an object has, for all who hear it. It keeps none of them: most events have one, which has a place of its own, and those
    /// after it are in a weak table of .NET, which finds each at once and forgets those that are gone.</summary>
    private sealed class Subscription(WeakEvent<TSender, TEventArgs> of, TSender target)
    {
        private readonly WeakReference<IWeakEventSubscriber<TEventArgs>> _first = new(null!);
        private ConditionalWeakTable<IWeakEventSubscriber<TEventArgs>, StrongBox<int>>? _others;
        private Action? _unsubscribe;
        private bool _isOver;

        internal bool Add(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_isOver) return false;
                _unsubscribe ??= of._subscribe(target, OnEvent);
                if (_others is null && !_first.TryGetTarget(out _)) _first.SetTarget(subscriber);
                else (_others ??= new()).GetOrCreateValue(subscriber).Value++;
                return true;
            }
        }

        internal void Remove(IWeakEventSubscriber<TEventArgs> subscriber)
        {
            lock (_first)
            {
                if (_first.TryGetTarget(out var first) && first == subscriber) _first.SetTarget(null!);
                else if (_others?.TryGetValue(subscriber, out var times) != true) return;
                else if (--times!.Value == 0) _others.Remove(subscriber);
                EndUnheard();
            }
        }

        private void EndUnheard()
        {
            if (_isOver || _first.TryGetTarget(out _) || _others?.Any() == true) return;
            _isOver = true;
            _unsubscribe?.Invoke();
            of._subscriptions.Remove(target);
        }

        private void OnEvent(object? sender, TEventArgs e)
        {
            // Who comes while the event is raised hears the next one.
            using var others = _others?.AsEnumerable().GetEnumerator();
            bool isHeard = _first.TryGetTarget(out var first);
            if (isHeard) first!.OnEvent(target, of, e);
            for (; others?.MoveNext() == true; isHeard = true)
                for (int times = others.Current.Value.Value; times > 0; times--) others.Current.Key.OnEvent(target, of, e);
            if (!isHeard) lock (_first) EndUnheard();
        }
    }
}
