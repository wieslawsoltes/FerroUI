#nullable enable
using System.Numerics;

namespace Avalonia.Animation
{
    public partial interface ICustomAnimator
    {
        /// <summary>A step between two values of a property.</summary>
        internal void Step(AvaloniaProperty property, double progress, AnimationStep values);
    }

    public abstract partial class InterpolatingAnimator<T>
    {
        void ICustomAnimator.Step(AvaloniaProperty property, double progress, AnimationStep values)
            => values.Give(property, Interpolate(progress, AnimationStep.Read<T>(property, values.Old), AnimationStep.Read<T>(property, values.Next)));
    }

    /// <summary>The numbers FerroUI has no property of.</summary>
    internal sealed class NumberAnimator<T> : InterpolatingAnimator<T> where T : INumber<T>
    {
        public override T Interpolate(double progress, T oldValue, T newValue)
        {
            var (from, to) = (double.CreateChecked(oldValue), double.CreateChecked(newValue));
            var value = from + (to - from) * progress;
            return T.CreateSaturating(T.IsInteger(T.One / (T.One + T.One)) ? Math.Round(value) : value);
        }
    }

    /// <summary>FerroUI runs the animation: it gets the time and the key frames when one starts.</summary>
    public sealed partial class Animation
    {
        private static readonly ConditionalWeakTable<IAnimationSetter, ICustomAnimator> s_animators = new();
        private static readonly Dictionary<Type, Func<ICustomAnimator>> s_registered = new()
        {
            [typeof(float)] = static () => new NumberAnimator<float>(), [typeof(decimal)] = static () => new NumberAnimator<decimal>(),
            [typeof(byte)] = static () => new NumberAnimator<byte>(), [typeof(short)] = static () => new NumberAnimator<short>(),
            [typeof(ushort)] = static () => new NumberAnimator<ushort>(), [typeof(uint)] = static () => new NumberAnimator<uint>(), [typeof(ulong)] = static () => new NumberAnimator<ulong>(),
        };

        public static void SetAnimator(IAnimationSetter setter, ICustomAnimator value) => s_animators.AddOrUpdate(setter, value);
        public static void RegisterCustomAnimator<T, TAnimator>() where TAnimator : InterpolatingAnimator<T>, new() => s_registered[typeof(T)] = static () => new TAnimator();

        public Task RunAsync(Animatable control, CancellationToken cancellationToken = default)
        {
            ArgumentNullException.ThrowIfNull(control);
            return NativeAnimations.Run(number => FerroImports.AnimationRun(NativeAnimations.Prepare(this, control), control.FerroHandle, number), cancellationToken);
        }

        /// <summary>The animator of an application for a setter, or one of numbers.</summary>
        internal static ICustomAnimator? AnimatorOf(IAnimationSetter setter, AvaloniaProperty property)
            => s_animators.TryGetValue(setter, out var own) ? own : s_registered.GetValueOrDefault(property.PropertyType)?.Invoke();
    }

    /// <summary>The two values of a step and the place of the result, in the form they cross in.</summary>
    internal readonly unsafe record struct AnimationStep(nint Old, nint Next, nint Result)
    {
        public static T Read<T>(AvaloniaProperty property, nint value) => NativeStyles.Values.FromForm((StyledProperty<T>)property, (void*)value);
        public void Give(AvaloniaProperty property, object? value) => property.WriteGiven(NativeStyles.Values, value, (void*)Result);
    }

    /// <summary>What FerroUI asks .NET for its animations (<c>managed_animations.rs</c>).</summary>
    internal static unsafe partial class NativeAnimations
    {
        private static readonly Dictionary<long, TaskCompletionSource> s_runs = new();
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
            var time = new AnimationTime
            {
                Duration = animation.Duration.Ticks, Delay = animation.Delay.Ticks, Between = animation.DelayBetweenIterations.Ticks, Iterations = animation.IterationCount.Value, IsEndless = animation.IterationCount.IsInfinite ? 1 : 0,
                Direction = (int)animation.PlaybackDirection, Behavior = (int)animation.PlaybackBehavior, Fill = (int)animation.FillMode, Speed = animation.SpeedRatio,
            };
            var (frames, setters, texts) = (new List<AnimationFrame>(), new List<FrameSetter>(), new List<byte>());
            foreach (var frame in animation.Children)
            {
                var spline = frame.KeySpline;
                frames.Add(new AnimationFrame
                {
                    Cue = frame.Cue.CueValue, Ticks = frame.KeyTime.Ticks, IsTime = frame._chosen == 1 ? 1 : 0, HasSpline = spline is null ? 0 : 1,
                    X1 = spline?.ControlPointX1 ?? 0, Y1 = spline?.ControlPointY1 ?? 0, X2 = spline?.ControlPointX2 ?? 0, Y2 = spline?.ControlPointY2 ?? 0, Count = frame.Setters.Count,
                });
                foreach (var setter in frame.Setters) setters.Add(Write(animation, setter, target, texts));
            }
            var easing = Encoding.UTF8.GetBytes(animation.Easing?.FerroName ?? nameof(Easings.LinearEasing));
            var handle = animation.FerroHandle;
            FerroSharedRing.FlushIfPending();
            fixed (byte* curve = easing, text = CollectionsMarshal.AsSpan(texts))
            fixed (AnimationFrame* first = CollectionsMarshal.AsSpan(frames))
            fixed (FrameSetter* own = CollectionsMarshal.AsSpan(setters))
                NativeStyles.Check(FerroImports.AnimationSet(handle, target.FerroHandle, &time, curve, easing.Length, first, frames.Count, own, setters.Count, text, texts.Count));
            return handle;
        }

        /// <summary>A setter as FerroUI takes it. What both sides have crosses in its form; a property of FerroUI beside one of .NET gets what the value is there.</summary>
        private static FrameSetter Write(Animation animation, IAnimationSetter setter, AvaloniaObject target, List<byte> texts)
        {
            var property = setter.Property ?? throw new InvalidOperationException("No Setter property assigned.");
            var written = new FrameSetter();
            var form = &written.Setter;
            var animator = Animation.AnimatorOf(setter, property);
            uint kind = property.IsDirect ? 0 : property.Slot.Kind;
            if (kind != 0 && (animator != null || !property.NeedsSync && kind != FerroSlots.Object && (kind != 12 || !property.PropertyType.IsEnum)))
            {
                form->Property = (void*)property.Slot.Address;
                form->Kind = kind;
                if (setter.Value is BindingBase) { NativeBindings.Start(); form->What = 1; *(FerroObjectForm*)&form->Value = animation.KeepValue(setter.Value); }
                else property.WriteGiven(animation, setter.Value, &form->Value);
                if (animator != null) (written.Animator, written.HasAnimator) = (animation.KeepValue(animator), 1);
                return written;
            }
            if (property.FerroPropertyId <= 0)
                throw new InvalidOperationException($"No animator registered for the property {property}. Add an animator to the Animation.Animators collection that matches this property to animate it.");
            var value = setter.Value is BindingBase binding ? ValueOf(binding, target, property) : setter.Value;
            form->Second = (ulong)property.FerroPropertyId;
            // The value of .NET is that of FerroUI while it animates it.
            if (kind == FerroSlots.Object && property.NeedsSync)
            {
                form->Property = (void*)property.Slot.Address;
                form->Kind = kind;
                (written.Animator, written.HasAnimator) = (animation.KeepValue(Media.ValueInFerro.Instance), 1);
            }
            if (value is null || Media.NativeMedia.HandleOf(value) is not 0) (form->What, form->Value) = (5, Media.NativeMedia.HandleOf(value));
            else
            {
                var text = Encoding.UTF8.GetBytes(AvaloniaObject.TextOf(value) ?? throw new InvalidOperationException($"{value} is no value {property} is animated to."));
                (form->What, form->Value, form->Third) = (6, (ulong)texts.Count, (ulong)text.Length);
                texts.AddRange(text);
            }
            return written;
        }

        /// <summary>What a binding gives the property of an object now.</summary>
        private static object? ValueOf(BindingBase binding, AvaloniaObject target, AvaloniaProperty property)
        {
            using var expression = binding.CreateInstance(target, property, null);
            expression.Attach(target, null, target, property, BindingPriority.Animation);
            var value = (PropertyStore.IValueEntry)expression;
            return value.HasValue() ? value.GetValue() : null;
        }

        /// <summary>Runs what FerroUI tells the end of by a number.</summary>
        internal static Task Run(Func<long, int> start, CancellationToken token)
        {
            if (token.IsCancellationRequested) return Task.CompletedTask;
            FerroSharedRing.FlushIfPending();
            var (run, number) = (new TaskCompletionSource(), ++s_number);
            s_runs[number] = run;
            try { NativeStyles.Check(start(number)); }
            catch { s_runs.Remove(number); throw; }
            if (token.CanBeCanceled && !run.Task.IsCompleted)
            {
                var registration = token.Register(() =>
                {
                    if (Dispatcher.UIThread.CheckAccess()) FerroImports.AnimationCancel(number);
                    else Dispatcher.UIThread.Post(() => FerroImports.AnimationCancel(number));
                });
                run.Task.ContinueWith(_ => registration.Dispose(), TaskContinuationOptions.ExecuteSynchronously);
            }
            return run.Task;
        }

        private static bool Step(ICustomAnimator animator, int property, double progress, nint old, nint next, nint result)
        {
            animator.Step(AvaloniaProperty.OfNumber(property), progress, new AnimationStep(old, next, result));
            return true;
        }

        private static double Ease(Easings.Easing easing, double progress) => easing.Ease(progress);

        private static void Ended(long number, string error)
        {
            if (!s_runs.Remove(number, out var run)) return;
            if (error.Length > 0) run.SetException(new InvalidOperationException(error));
            else run.SetResult();
        }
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

        // The members of the transitions of these packages: a call each, for who calls them without a control that has the transition.
        internal static Task Start(IPageTransition transition, Visual? from, Visual? to, CancellationToken cancellationToken, bool forward = true)
            => NativeAnimations.Run(number => FerroImports.TransitionRun(Encoding.UTF8.GetBytes(KindOf(transition)), from?.FerroHandle ?? 0, to?.FerroHandle ?? 0, forward, number), cancellationToken);

        internal static void Reset(IPageTransition transition, Visual visual) => Update(transition, 0, visual, null, false, 0, null);

        internal static unsafe void Update(IPageTransition transition, double progress, Visual? from, Visual? to, bool forward, double pageLength, IReadOnlyList<PageTransitionItem>? visibleItems)
        {
            var items = visibleItems?.Select(static item => new FerroPageItem { Page = (void*)item.Visual.FerroHandle, Offset = item.ViewportCenterOffset, Index = item.Index }).ToArray();
            fixed (FerroPageItem* first = items)
            {
                var step = new FerroPageProgress { Progress = progress, PageLength = pageLength, From = (void*)(from?.FerroHandle ?? 0), To = (void*)(to?.FerroHandle ?? 0), Forward = forward ? 1 : 0, Count = items?.Length ?? -1, Items = first };
                FerroSharedRing.FlushIfPending();
                NativeStyles.Check(FerroImports.TransitionUpdate(Encoding.UTF8.GetBytes(KindOf(transition)), &step));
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
