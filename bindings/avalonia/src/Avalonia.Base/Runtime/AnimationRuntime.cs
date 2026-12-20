#nullable enable
using System;
using System.Collections.Generic;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Data;
using Avalonia.Styling;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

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
            => values.Give(property, Interpolate(progress, values.Read<T>(property, 0), values.Read<T>(property, 1)));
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
            return cancellationToken.IsCancellationRequested ? Task.CompletedTask : NativeAnimations.Run(NativeAnimations.Prepare(this, control), control, cancellationToken);
        }

        internal Task RunAsync(Animatable control, IClock? clock, CancellationToken cancellationToken) => RunAsync(control, cancellationToken);

        /// <summary>The animator of an application for a setter, or one of numbers.</summary>
        internal static ICustomAnimator? AnimatorOf(IAnimationSetter setter, AvaloniaProperty property)
            => s_animators.TryGetValue(setter, out var own) ? own : s_registered.GetValueOrDefault(property.PropertyType)?.Invoke();
    }

    /// <summary>The two values of a step and the place of the result, in the form they cross in.</summary>
    internal readonly record struct AnimationStep(nint Old, nint Next, nint Result)
    {
        public T Read<T>(AvaloniaProperty property, int which) => NativeAnimations.Read((StyledProperty<T>)property, which == 0 ? Old : Next);
        public void Give(AvaloniaProperty property, object? value) => NativeAnimations.Give(property, value, Result);
    }

    /// <summary>What FerroUI asks .NET for its animations (<c>managed_animations.rs</c>).</summary>
    internal static unsafe class NativeAnimations
    {
        internal static T Read<T>(StyledProperty<T> property, nint value) => NativeStyles.Values.FromForm(property, (void*)value);
        internal static void Give(AvaloniaProperty property, object? value, nint into) => property.WriteGiven(NativeStyles.Values, value, (void*)into);

        private static readonly Dictionary<long, TaskCompletionSource> s_runs = new();
        private static long s_number;

        static NativeAnimations()
        {
            var calls = new AnimationCalls { Prepare = &Prepare, Step = &Step, Ease = &Ease, Ended = &Ended };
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
                    Cue = frame.Cue.CueValue, Ticks = frame.KeyTime.Ticks, IsTime = frame.TimingMode == KeyFrameTimingMode.TimeSpan ? 1 : 0, HasSpline = spline is null ? 0 : 1,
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
                if (setter.Value is BindingBase) { FerroBindingExpression.Start(); form->What = 1; *(FerroObjectForm*)&form->Value = animation.KeepValue(setter.Value); }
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
            object? last = null;
            using var expression = binding.CreateExpression(target, property, BindingPriority.Animation, value => last = value);
            return last == AvaloniaProperty.UnsetValue ? null : last;
        }

        internal static Task Run(ulong animation, AvaloniaObject target, CancellationToken token)
        {
            var (run, number) = (new TaskCompletionSource(), ++s_number);
            s_runs[number] = run;
            try { NativeStyles.Check(FerroImports.AnimationRun(animation, target.FerroHandle, number)); }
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

        private static T? Of<T>(FerroObjectForm* form) where T : class => default(FerroHeld).Read(in *form, 0) as T;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static ulong Prepare(FerroObjectForm* animation, void* target)
        {
            try { return Of<Animation>(animation) is { } known && GCHandle.FromIntPtr((nint)target).Target is AvaloniaObject element ? Prepare(known, element) : 0; }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Step(FerroObjectForm* animator, int property, double progress, void* old, void* next, void* result)
        {
            try
            {
                if (Of<ICustomAnimator>(animator) is not { } known) return 0;
                known.Step(AvaloniaProperty.OfNumber(property), progress, new AnimationStep((nint)old, (nint)next, (nint)result));
                return 1;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static double Ease(void* easing, double progress)
        {
            try { return (GCHandle.FromIntPtr((nint)easing).Target as Easings.Easing)?.Ease(progress) ?? progress; }
            catch (Exception e) { FerroElementBridge.Failed(e); return progress; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Ended(long number, byte* error, long length)
        {
            try
            {
                if (!s_runs.Remove(number, out var run)) return;
                if (length > 0) run.SetException(new InvalidOperationException(Encoding.UTF8.GetString(error, (int)length)));
                else run.SetResult();
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }
    }
}

/// <summary>The animators are those of FerroUI, which are there from the start. Linked source names them.</summary>
namespace Avalonia.Animation.Animators
{
    internal static class EffectAnimator { internal static void EnsureRegistered() { } }
}
