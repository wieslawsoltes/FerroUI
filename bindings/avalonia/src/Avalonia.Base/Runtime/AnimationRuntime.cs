#nullable enable
using Avalonia.Animation.Animators;

namespace Avalonia.Animation
{
    /// <summary>What finds the values between two others in .NET, for FerroUI at each step: an animator of an application, or one for numbers FerroUI has no property of.</summary>
    internal interface IAnimator
    {
        /// <summary>The values lie in the form they cross in, and there is room for the result.</summary>
        void Step(AvaloniaProperty property, double progress, nint old, nint next, nint result);
    }

    /// <summary>FerroUI runs the animation: it gets the time and the key frames when one starts.</summary>
    public sealed partial class Animation
    {
        private static readonly List<(Func<AvaloniaProperty, bool> Condition, Type Animator, Func<IAnimator> Factory)> Animators = [];

        /// <summary>What FerroUI does not animate itself.</summary>
        static Animation()
        {
            RegisterAnimator<float, FloatAnimator>();
            RegisterAnimator<decimal, DecimalAnimator>();
            RegisterAnimator<byte, ByteAnimator>();
            RegisterAnimator<short, Int16Animator>();
            RegisterAnimator<ushort, UInt16Animator>();
            RegisterAnimator<uint, UInt32Animator>();
            RegisterAnimator<ulong, UInt64Animator>();
        }

        internal IDisposable Apply(Animatable control, IClock? clock, IObservable<bool> match, Action? onComplete, bool isManuallyStarted = false) => NativeAnimations.Run(this, control, onComplete);

        /// <summary>The animator of .NET for a setter, if it has one.</summary>
        internal static IAnimator? AnimatorOf(IAnimationSetter setter, AvaloniaProperty property) => (GetAnimator(setter) ?? GetAnimatorType(property))?.Factory();
    }

    /// <summary>What FerroUI asks .NET for its animations (<c>managed_animations.rs</c>).</summary>
    internal static unsafe partial class NativeAnimations
    {
        private static readonly Dictionary<long, Action?> s_runs = new();
        private static long s_number;

        static NativeAnimations()
        {
            var calls = new AnimationCalls { Prepare = &PrepareCalled, Step = &StepCalled, Ease = &EaseCalled, Ended = &EndedCalled };
            FerroImports.AnimationCalls(&calls);
        }

        internal static void Start() { }

        /// <summary>Gives FerroUI what the animation is now, for an object it starts on: the handle of the animation.</summary>
        internal static ulong Prepare(Animation animation, AvaloniaObject target)
        {
            var (handle, count) = (animation.FerroHandle, animation.IterationCount);
            FerroSharedRing.FlushIfPending();
            FerroCalls.AnimationSet(handle, animation.Duration.Ticks, animation.Delay.Ticks, animation.DelayBetweenIterations.Ticks, count.IsInfinite ? -1 : (long)count.Value,
                (int)animation.PlaybackDirection, (int)animation.PlaybackBehavior, (int)animation.FillMode, animation.SpeedRatio, animation.Easing?.FerroName);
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
            object? animator = Animation.AnimatorOf(setter, property);
            string? text = null;
            var form = new SetterForm { Kind = property.IsDirect ? 0 : property.Slot.Kind };
            if (form.Kind != 0) form.Property = property.Slot.Address;
            if (form.Kind != 0 && (animator != null || !property.NeedsSync && form.Kind != FerroSlots.Object && (form.Kind != 12 || !property.PropertyType.IsEnum)))
            {
                if (setter.Value is BindingBase) { NativeBindings.Start(); form.What = 1; *(FerroObjectForm*)&form.Value = animation.KeepValue(setter.Value); }
                else property.WriteGiven(animation, setter.Value, &form.Value);
            }
            else
            {
                if (property.FerroPropertyId <= 0)
                    throw new InvalidOperationException($"No animator registered for the property {property}. Add an animator to the Animation.Animators collection that matches this property to animate it.");
                var value = setter.Value is BindingBase binding ? ValueOf(binding, target, property) : setter.Value;
                (form.Second, form.Value) = ((ulong)property.FerroPropertyId, Media.NativeMedia.HandleOf(value));
                if (form.Value == 0 && value is not null) text = AvaloniaObject.TextOf(value) ?? throw new InvalidOperationException($"{value} is no value {property} is animated to.");
                form.What = text is null ? 5u : 6u;
                // The value of .NET is that of FerroUI while it animates it.
                if (form.Kind == FerroSlots.Object && property.NeedsSync) animator = Media.ValueInFerro.Instance;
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

        private static bool Step(IAnimator animator, int property, double progress, nint old, nint next, nint result)
        {
            animator.Step(AvaloniaProperty.OfNumber(property), progress, old, next, result);
            return true;
        }

        private static double Ease(Easings.Easing easing, double progress) => easing.Ease(progress);
        private static void Ended(long number) { if (s_runs.Remove(number, out var ended)) ended?.Invoke(); }
    }

    /// <summary>The transition of FerroUI of the same kind as lines of text. One an application writes runs here when FerroUI starts it.</summary>
    internal static class PageTransitions
    {
        internal static byte[] Of(IPageTransition? transition) => transition is null ? [] : Encoding.UTF8.GetBytes(TextOf(transition));

        internal static string TextOf(IPageTransition transition)
            => OwnAssemblies.Contains(transition.GetType()) ? KindOf(transition) : $"{(transition is IProgressPageTransition ? "progress" : "own")} {OwnTransitions.NumberOf(transition)}\n";

        /// <summary>What a transition is without what a class of an application adds to it, which calls it.</summary>
        private static string KindOf(IPageTransition transition) => transition switch
        {
            CompositePageTransition all => string.Concat(all.PageTransitions.Select(TextOf)),
            PageSlide slide => FormattableString.Invariant($"{(slide is Rotate3DTransition ? "rotate" : "slide")} {slide.Duration.TotalMilliseconds} {(int)slide.Orientation} {slide.SlideInEasing.FerroName} {slide.SlideOutEasing.FerroName} {(int)slide.FillMode} {(slide as Rotate3DTransition)?.Depth}\n"),
            CrossFade fade => FormattableString.Invariant($"fade {fade.Duration.TotalMilliseconds} 0 {fade.FadeInEasing.FerroName} {fade.FadeOutEasing.FerroName} {(int)fade.FillMode}\n"),
            _ => "",
        };

        /// <summary>The same for a call now: what was written to the elements is there first.</summary>
        private static byte[] Sent(IPageTransition transition) { FerroSharedRing.FlushIfPending(); return Encoding.UTF8.GetBytes(KindOf(transition)); }

        // The members of the transitions of these packages: a call each, for who calls them without a control that has the transition.
        internal static Task Start(IPageTransition transition, Visual? from, Visual? to, CancellationToken cancellationToken, bool forward = true)
        {
            if (cancellationToken.IsCancellationRequested) return Task.CompletedTask;
            var over = new TaskCompletionSource();
            try
            {
                var run = NativeAnimations.Run(number => FerroCalls.TransitionRun(Sent(transition), from?.FerroHandle ?? 0, to?.FerroHandle ?? 0, forward, number), () => over.TrySetResult());
                var cancellation = cancellationToken.Register(run.Dispose);
                over.Task.ContinueWith(_ => cancellation.Dispose(), TaskContinuationOptions.ExecuteSynchronously);
                return over.Task;
            }
            catch (Exception refused) { return Task.FromException(refused); }
        }

        internal static void Reset(IPageTransition transition, Visual visual) => Update(transition, 0, visual, null, false, 0, null);

        internal static unsafe void Update(IPageTransition transition, double progress, Visual? from, Visual? to, bool forward, double pageLength, IReadOnlyList<PageTransitionItem>? visibleItems)
        {
            var items = visibleItems?.Select(static item => new FerroPageItem { Page = (void*)item.Visual.FerroHandle, Offset = item.ViewportCenterOffset, Index = item.Index }).ToArray();
            fixed (FerroPageItem* first = items)
            {
                var step = new FerroPageProgress { Progress = progress, PageLength = pageLength, From = (void*)(from?.FerroHandle ?? 0), To = (void*)(to?.FerroHandle ?? 0), Forward = forward ? 1 : 0, Count = items?.Length ?? -1, Items = first };
                FerroCalls.TransitionUpdate(Sent(transition), &step);
            }
        }
    }

    /// <summary>The transitions applications write. FerroUI says when one starts, and waits for its end.</summary>
    internal static unsafe partial class OwnTransitions
    {
        private sealed class Handle(object own)
        {
            private readonly GCHandle _weak = GCHandle.Alloc(own, GCHandleType.Weak);
            public nint Number => GCHandle.ToIntPtr(_weak);
            ~Handle() => _weak.Free();
        }

        private static readonly ConditionalWeakTable<object, Handle> s_handles = new();
        private static readonly Dictionary<long, CancellationTokenSource> s_running = new();

        static OwnTransitions() => FerroImports.Transitions(&StartCalled, &CancelCalled, &UpdateCalled);

        /// <summary>The weak handle of a transition or an easing of an application.</summary>
        public static nint NumberOf(object own)
        {
            NativeAnimations.Start();
            return s_handles.GetValue(own, static own => new Handle(own)).Number;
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

namespace Avalonia.Animation.Easings
{
    public abstract partial class Easing
    {
        /// <summary>The curve of FerroUI, by its name or its numbers. One an application writes is asked for each step.</summary>
        internal string FerroName => this switch
        {
            _ when !OwnAssemblies.Contains(GetType()) => $"own:{OwnTransitions.NumberOf(this)}",
            SplineEasing curve => FormattableString.Invariant($"{curve.X1},{curve.Y1},{curve.X2},{curve.Y2}"),
            SpringEasing spring => FormattableString.Invariant($"spring:{spring.Mass},{spring.Stiffness},{spring.Damping},{spring.InitialVelocity}"),
            _ => GetType().Name,
        };
    }
}

namespace Avalonia.Animation.Animators
{
    /// <summary>What the animators of the original are here: FerroUI has the key frames and the time, and asks for each step.</summary>
    internal abstract unsafe class Animator<T> : IAnimator
    {
        public abstract T Interpolate(double progress, T oldValue, T newValue);

        void IAnimator.Step(AvaloniaProperty property, double progress, nint old, nint next, nint result)
        {
            var (values, of) = (NativeStyles.Values, (StyledProperty<T>)property);
            of.WriteGiven(values, Interpolate(progress, values.FromForm(of, (void*)old), values.FromForm(of, (void*)next)), (void*)result);
        }
    }
}
