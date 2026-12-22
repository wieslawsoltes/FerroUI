#nullable enable
using System.Diagnostics.CodeAnalysis;
using Avalonia.Animation.Animators;
using Avalonia.Media;

namespace Avalonia.Animation
{
    /// <summary>What finds the values between two others in .NET, for FerroUI at each step: an animator or a transition of an application.</summary>
    internal interface IAnimator
    {
        /// <summary>The values lie in the form they cross in, and there is room for the result, which is there for true.</summary>
        bool Step(int property, double progress, nint old, nint next, nint result);
    }

    internal unsafe interface IAnimator<T> : IAnimator
    {
        T Interpolate(double progress, T oldValue, T newValue);

        bool IAnimator.Step(int property, double progress, nint old, nint next, nint result)
        {
            var (values, of) = (NativeStyles.Values, (StyledProperty<T>)AvaloniaProperty.OfNumber(property));
            of.WriteGiven(values, Interpolate(progress, values.FromForm(of, (void*)old), values.FromForm(of, (void*)next)), (void*)result);
            return true;
        }
    }

    public abstract partial class InterpolatingTransitionBase<T> : IAnimator<T>
    {
        T IAnimator<T>.Interpolate(double progress, T oldValue, T newValue) => Interpolate(progress, oldValue, newValue);
    }

    /// <summary>FerroUI has the same list: it gets what is in it at every change, and asks a transition that starts what that is.</summary>
    public sealed unsafe partial class Transitions : IFerroOwned
    {
        private FerroOwned? _own;

        ulong IFerroOwned.FerroHandle
        {
            get
            {
                if (_own is not null) return _own.Handle;
                NativeAnimations.Start();
                _own = new(Give(0));
                CollectionChanged += (_, _) => Give(_own.Handle);
                return _own.Handle;
            }
        }

        private ulong Give(ulong own)
        {
            var forms = this.Cast<TransitionBase>().Select(static one => new TransitionForm { Own = (void*)one.WeakHandle, Property = MovedBy(one) }).ToArray();
            fixed (TransitionForm* first = forms) return FerroCalls.TransitionsSet(own, first, forms.Length);
        }

        /// <summary>The property of FerroUI beside one of .NET whose values are objects, unless they are found here.</summary>
        private static void* MovedBy(TransitionBase one) => one.Property!.Slot.Address is var at && one is not IAnimator && one.Property.Place.Own is var own && own != null ? own : at;
    }

    /// <summary>FerroUI runs the animation: it gets the time and the key frames when one starts.</summary>
    public sealed partial class Animation
    {
        private static readonly List<(Func<AvaloniaProperty, bool> Condition, Type Animator, Func<IAnimator> Factory)> Animators = [];

        internal IDisposable Apply(Animatable control, IClock? clock, IObservable<bool> match, Action? onComplete, bool isManuallyStarted = false) => NativeAnimations.Run(this, control, onComplete);

        /// <summary>The animator of .NET for a setter, if it has one.</summary>
        internal static IAnimator? AnimatorOf(IAnimationSetter setter, AvaloniaProperty property) => (GetAnimator(setter) ?? GetAnimatorType(property))?.Factory() ?? Between(property);

        /// <summary>What has FerroUI find the values between two objects, for a property only .NET has.</summary>
        internal static IAnimator? Between(AvaloniaProperty property) => property.FerroPropertyId > 0 ? null
            : property switch { StyledProperty<IBrush?> => new ObjectAnimator<IBrush>(), StyledProperty<IEffect?> => new ObjectAnimator<IEffect>(), StyledProperty<ITransform?> => new ObjectAnimator<ITransform>(), _ => null };
    }

    /// <summary>What FerroUI asks .NET for its animations (<c>managed_animations.rs</c>).</summary>
    internal static unsafe partial class NativeAnimations
    {
        private static readonly Dictionary<long, Action?> s_runs = new();
        private static long s_number;

        /// <summary>Gives FerroUI what the animation is now, for an object it starts on: the handle of the animation.</summary>
        internal static ulong Prepare(Animation animation, AvaloniaObject target)
        {
            var (handle, count) = (animation.FerroHandle, animation.IterationCount);
            FerroChanges.TakeIfPending();
            FerroCalls.AnimationSet(handle, animation.Duration.Ticks, animation.Delay.Ticks, animation.DelayBetweenIterations.Ticks, count.IsInfinite ? -1 : (long)count.Value,
                (int)animation.PlaybackDirection, (int)animation.PlaybackBehavior, (int)animation.FillMode, animation.SpeedRatio, OwnTransitions.WordsOf(animation.Easing));
            foreach (var frame in animation.Children)
            {
                ReadOnlySpan<double> curve = frame.KeySpline is { } spline ? [spline.ControlPointX1, spline.ControlPointY1, spline.ControlPointX2, spline.ControlPointY2] : [];
                FerroCalls.AnimationFrame(handle, frame.Cue.CueValue, frame._chosen == 1, frame.KeyTime.Ticks, curve);
                foreach (var setter in frame.Setters) Give(animation, setter, target);
            }
            return handle;
        }

        /// <summary>A setter as FerroUI takes it. What both sides have crosses in its form; a property of FerroUI beside one of .NET gets what the value is there.</summary>
        private static void Give(Animation animation, IAnimationSetter setter, AvaloniaObject target)
        {
            var property = setter.Property ?? throw new InvalidOperationException("No Setter property assigned.");
            var (value, text, animator) = (setter.Value, default(string), (object?)Animation.AnimatorOf(setter, property));
            var form = new SetterForm { Kind = property.IsDirect ? 0 : property.Slot.Kind };
            if (form.Kind != 0) form.Property = property.Slot.Address;
            if (form.Kind != 0 && (animator != null || !property.NeedsSync && form.Kind != FerroSlots.Object && (form.Kind != 12 || !property.PropertyType.IsEnum)))
            {
                if (value is not BindingBase) property.WriteGiven(animation, value, &form.Value);
                else { NativeBindings.Start(); form.What = 1; *(FerroObjectForm*)&form.Value = animation.KeepValue(value); }
            }
            else if (property.FerroPropertyId <= 0)
                throw new InvalidOperationException($"No animator registered for the property {property}. Add an animator to the Animation.Animators collection that matches this property to animate it.");
            else
            {
                if (value is BindingBase binding) value = ValueOf(binding, target, property);
                (form.Second, form.Value) = ((ulong)property.FerroPropertyId, NativeMedia.HandleOf(value));
                if (form.Value == 0 && value is not null) text = AvaloniaObject.TextOf(value) ?? throw new InvalidOperationException($"{value} is no value {property} is animated to.");
                form.What = text is null ? 5u : 6u;
                // The value of .NET is that of FerroUI while it animates it.
                if (form.Kind == FerroSlots.Object && property.NeedsSync) animator = AvaloniaProperty.UnsetValue;
            }
            var own = animator is null ? default : animation.KeepValue(animator);
            FerroCalls.AnimationSetter(animation.FerroHandle, target.FerroHandle, &form, &own, text);
        }

        /// <summary>What a binding gives the property of an object now.</summary>
        private static object? ValueOf(BindingBase binding, AvaloniaObject target, AvaloniaProperty property)
        {
            using var expression = binding.CreateInstance(target, property, null);
            expression.Attach(target, null, target, property, BindingPriority.Animation);
            return PropertyStore.IValueEntry.TryGetValue<object?>(expression, out var value) ? value : null;
        }

        /// <summary>Starts an animation on an object. <paramref name="onComplete"/> is called when it is over, which may be before this returns.</summary>
        internal static IDisposable Run(Animation animation, AvaloniaObject target, Action? onComplete) => Run(number => FerroCalls.AnimationRun(Prepare(animation, target), target.FerroHandle, number), onComplete);

        /// <summary>Starts what FerroUI knows by a number.</summary>
        internal static IDisposable Run(Action<long> start, Action? onComplete)
        {
            long number = ++s_number;
            s_runs[number] = onComplete;
            try { start(number); }
            catch { s_runs.Remove(number); throw; }
            return Reactive.Disposable.Create(number, FerroImports.AnimationCancel);
        }

        /// <summary>Says what a transition that starts is now. One of an application finds the values itself.</summary>
        private static void Begin(TransitionBase transition, nint start)
        {
            var own = (transition as IAnimator ?? Animation.Between(transition.Property!)) is { } found ? transition.KeepValue(found) : default;
            FerroNative.Check(FerroImports.TransitionStart((void*)start, transition.Duration.Ticks, transition.Delay.Ticks, OwnTransitions.WordsOf(transition.Easing), &own));
        }

        private static void Ended(long number) { if (s_runs.Remove(number, out var ended)) ended?.Invoke(); }
    }

    /// <summary>The members of the transitions of these packages: a call each, for who calls them without a control that has the transition.</summary>
    internal static class PageTransitions
    {
        /// <summary>What the transition is without what a class of an application adds to it, which calls it. What was written to the elements is there first.</summary>
        private static string Now(IPageTransition transition) { FerroSharedRing.FlushIfPending(); return ((IFerroWords)transition).Words; }

        internal static async Task Start(IPageTransition transition, Visual? from, Visual? to, CancellationToken cancellationToken, bool forward = true)
        {
            if (cancellationToken.IsCancellationRequested) return;
            var over = new TaskCompletionSource();
            using var cancellation = cancellationToken.Register(NativeAnimations.Run(number => FerroCalls.TransitionRun(Now(transition), from?.FerroHandle ?? 0, to?.FerroHandle ?? 0, forward, number), over.SetResult).Dispose);
            await over.Task;
        }

        internal static void Reset(IPageTransition transition, Visual visual) => FerroCalls.TransitionUpdate(Now(transition), visual.FerroHandle, 0, false, null, null);

        internal static void Update(IPageTransition transition, double progress, Visual? from, Visual? to, bool forward, double pageLength, IReadOnlyList<PageTransitionItem> visibleItems)
            => FerroCalls.TransitionUpdate(Now(transition), from?.FerroHandle ?? 0, to?.FerroHandle ?? 0, forward, visibleItems.Select(static item => item.Visual.FerroHandle).ToArray(),
                [progress, pageLength, .. visibleItems.SelectMany(static item => (double[])[item.Index, item.ViewportCenterOffset])]);
    }

    /// <summary>The transitions and easings applications write. FerroUI says when one starts, and waits for the end of a transition.</summary>
    internal static unsafe partial class OwnTransitions
    {
        private sealed class Handle(object own)
        {
            public readonly GCHandle Weak = FerroWeak.For(own);
            ~Handle() => Weak.Free();
        }

        private static readonly ConditionalWeakTable<object, Handle> s_handles = new();
        private static readonly Dictionary<long, CancellationTokenSource> s_running = new();

        static OwnTransitions() => FerroImports.Transitions(&StartCalled, &CancelCalled, &UpdateCalled);

        /// <summary>The weak handle of an object of an application.</summary>
        public static nint NumberOf(object own) => GCHandle.ToIntPtr(s_handles.GetValue(own, static own => new Handle(own)).Weak);

        /// <summary>What FerroUI knows an easing or a transition by: the words of one it has, or the handle of one an application writes.</summary>
        [return: NotNullIfNotNull(nameof(own))]
        public static string? WordsOf(object? own)
            => own is null ? null : OwnAssemblies.Contains(own.GetType()) ? ((IFerroWords)own).Words : $"{(own is IProgressPageTransition ? "progress" : "own")}:{NumberOf(own)}";

        /// <summary>A property with transitions as its values has those of an application known by a number.</summary>
        public static StyledProperty<IPageTransition?> Bring(StyledProperty<IPageTransition?> property)
        {
            AvaloniaObject.WordsOf = static value => value is IPageTransition ? WordsOf(value) : null;
            return property;
        }

        /// <summary>The same for an easing: only one an application writes, and only that, needs what runs animations.</summary>
        [return: NotNullIfNotNull(nameof(own))]
        public static string? WordsOf(Easings.Easing? own)
        {
            if (own is not null) NativeAnimations.Start();
            return WordsOf((object?)own);
        }

        private static int Start(IPageTransition own, Visual? from, Visual? to, bool forward, long question)
        {
            var source = new CancellationTokenSource();
            var task = own.Start(from, to, forward, source.Token);
            if (task.IsCompletedSuccessfully) return 0;
            s_running[question] = source;
            task.ContinueWith(ended =>
            {
                s_running.Remove(question);
                FerroImports.PageAnswer(question, true);
                if (ended.Exception is { } e) FerroElementBridge.Failed(e.InnerException ?? e);
            }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.FromCurrentSynchronizationContext());
            return 2;
        }

        private static void Update(IProgressPageTransition own, FerroPageProgress* e)
        {
            var (from, to) = (FerroReceivers.At((nint)e->From) as Visual, FerroReceivers.At((nint)e->To) as Visual);
            if (e->Count < 0)
            {
                if (from != null) own.Reset(from);
                return;
            }
            var items = new List<PageTransitionItem>(e->Count);
            foreach (ref readonly var item in new ReadOnlySpan<FerroPageItem>(e->Items, e->Count)) if (FerroReceivers.At((nint)item.Page) is Visual page) items.Add(new((int)item.Index, page, item.Offset));
            own.Update(e->Progress, from, to, e->Forward != 0, e->PageLength, items);
        }

        private static void Cancel(long question)
        {
            if (s_running.TryGetValue(question, out var source)) source.Cancel();
        }
    }
}

namespace Avalonia.Animation.Animators
{
    /// <summary>What the animators of the original are here: FerroUI has the key frames and the time, and asks for each step.</summary>
    internal abstract class Animator<T> : IAnimator<T>
    {
        public abstract T Interpolate(double progress, T oldValue, T newValue);
    }

    /// <summary>The values between two objects as FerroUI finds them. One without numbers, as a brush with a picture, is there from the middle on.</summary>
    internal sealed class ObjectAnimator<T> : Animator<T?> where T : class
    {
        public override T? Interpolate(double progress, T? oldValue, T? newValue)
            => Described.Read(FerroImports.Between<double>(NativeMedia.HandleOf(oldValue), NativeMedia.HandleOf(newValue), progress)) as T ?? (progress < 0.5 ? oldValue : newValue);
    }
}
