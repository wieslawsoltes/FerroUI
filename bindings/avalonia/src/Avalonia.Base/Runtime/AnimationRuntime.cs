#nullable enable
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Collections;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Styling;

namespace Avalonia.Platform
{
    public partial struct RuntimePlatformInfo
    {
        public bool IsDesktop { get; set; }
        public bool IsMobile { get; set; }
        public bool IsTV { get; set; }

        public FormFactorType FormFactor =>
            IsDesktop ? FormFactorType.Desktop :
            IsMobile ? FormFactorType.Mobile :
            IsTV ? FormFactorType.TV :
            FormFactorType.Unknown;

        public bool Equals(RuntimePlatformInfo other)
            => IsDesktop == other.IsDesktop && IsMobile == other.IsMobile && IsTV == other.IsTV;

        public override bool Equals(object? obj) => obj is RuntimePlatformInfo other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(IsDesktop, IsMobile, IsTV);
        public override string ToString() => $"RuntimePlatformInfo {{ FormFactor = {FormFactor} }}";
        public static bool operator ==(RuntimePlatformInfo left, RuntimePlatformInfo right) => left.Equals(right);
        public static bool operator !=(RuntimePlatformInfo left, RuntimePlatformInfo right) => !left.Equals(right);
    }
}

namespace Avalonia.Animation
{
    public readonly partial struct Cue
    {
        public Cue(double value)
        {
            if (value < 0.0 || value > 1.0)
                throw new ArgumentOutOfRangeException(nameof(value), "Cue value must be between 0.0 and 1.0.");
            CueValue = value;
        }

        public double CueValue { get; }

        public static Cue Parse(string value, CultureInfo culture)
        {
            if (string.IsNullOrWhiteSpace(value))
                throw new FormatException("Empty Cue value.");
            var s = value.Trim();
            if (s.EndsWith('%'))
            {
                var pct = double.Parse(s[..^1], NumberStyles.Float, culture ?? CultureInfo.InvariantCulture);
                return new Cue(pct / 100.0);
            }
            return new Cue(double.Parse(s, NumberStyles.Float, culture ?? CultureInfo.InvariantCulture));
        }

        public bool Equals(double other) => CueValue.Equals(other);
        public bool Equals(Cue other) => CueValue.Equals(other.CueValue);
        public override bool Equals(object? obj) => obj is Cue c && Equals(c);
        public override int GetHashCode() => CueValue.GetHashCode();
        public override string ToString() => $"{CueValue * 100.0:0.##}%";
        public static bool operator ==(Cue left, Cue right) => left.Equals(right);
        public static bool operator !=(Cue left, Cue right) => !left.Equals(right);
    }

    public partial class CueTypeConverter
    {
        public CueTypeConverter() { }
        public override bool CanConvertFrom(ITypeDescriptorContext? context, Type sourceType)
            => sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);

        public override object? ConvertFrom(ITypeDescriptorContext? context, CultureInfo? culture, object value)
            => value is string s ? Cue.Parse(s, culture ?? CultureInfo.InvariantCulture) : base.ConvertFrom(context, culture, value);
    }

    public sealed partial class KeyFrame
    {
        protected override ulong CreateNativeFerroHandle() => 0;

        public KeyFrame() { }

        public Cue Cue { get; set; }
        public KeySpline? KeySpline { get; set; }
        public TimeSpan KeyTime { get; set; }
        [global::Avalonia.Metadata.Content]
        public AvaloniaList<IAnimationSetter> Setters { get; } = new();
    }

    public sealed partial class Animation
    {
        private TimeSpan _delay;
        private TimeSpan _delayBetweenIterations;
        private TimeSpan _duration;
        private Easings.Easing? _easing;
        private FillMode _fillMode;
        private IterationCount _iterationCount = new(1);
        private PlaybackBehavior _playbackBehavior;
        private PlaybackDirection _playbackDirection;
        private double _speedRatio = 1.0;

        protected override ulong CreateNativeFerroHandle() => 0;

        public Animation() { }

        [global::Avalonia.Metadata.Content]
        public KeyFrames Children { get; } = new();

        public TimeSpan Delay
        {
            get => _delay;
            set => SetAndRaise(DelayProperty, ref _delay, value);
        }

        public TimeSpan DelayBetweenIterations
        {
            get => _delayBetweenIterations;
            set => SetAndRaise(DelayBetweenIterationsProperty, ref _delayBetweenIterations, value);
        }

        public TimeSpan Duration
        {
            get => _duration;
            set => SetAndRaise(DurationProperty, ref _duration, value);
        }

        public Easings.Easing? Easing
        {
            get => _easing;
            set => SetAndRaise(EasingProperty, ref _easing, value);
        }

        public FillMode FillMode
        {
            get => _fillMode;
            set => SetAndRaise(FillModeProperty, ref _fillMode, value);
        }

        public IterationCount IterationCount
        {
            get => _iterationCount;
            set => SetAndRaise(IterationCountProperty, ref _iterationCount, value);
        }

        public PlaybackBehavior PlaybackBehavior
        {
            get => _playbackBehavior;
            set => SetAndRaise(PlaybackBehaviorProperty, ref _playbackBehavior, value);
        }

        public PlaybackDirection PlaybackDirection
        {
            get => _playbackDirection;
            set => SetAndRaise(PlaybackDirectionProperty, ref _playbackDirection, value);
        }

        public double SpeedRatio
        {
            get => _speedRatio;
            set => SetAndRaise(SpeedRatioProperty, ref _speedRatio, value);
        }

        public Task RunAsync(Animatable control, CancellationToken cancellationToken = default)
        {
            if (control is StyledElement se)
                ApplyTo(se);
            return Task.CompletedTask;
        }

        internal IDisposable ApplyTo(StyledElement target)
        {
            var clock = AvaloniaLocator.Current?.GetService<IObservable<TimeSpan>>();
            if (clock == null)
                return EmptyDisposable.Instance;
            return new AnimationRunner(this, target, clock);
        }

        private sealed class EmptyDisposable : IDisposable
        {
            public static readonly EmptyDisposable Instance = new();
            public void Dispose() { }
        }

        private sealed class AnimationRunner : IObserver<TimeSpan>, IDisposable
        {
            private readonly Animation _anim;
            private readonly StyledElement _target;
            private readonly IDisposable _clockSub;
            private readonly List<(AvaloniaProperty Property, List<(double Cue, Func<object?> Getter)> Keys)> _tracks = new();
            private readonly List<IDisposable> _bindingSubs = new();
            private TimeSpan? _startTime;
            private bool _disposed;

            public AnimationRunner(Animation anim, StyledElement target, IObservable<TimeSpan> clock)
            {
                _anim = anim;
                _target = target;

                var byProp = new Dictionary<AvaloniaProperty, List<(double Cue, Func<object?> Getter)>>();
                var totalDuration = anim.Duration;

                for (int i = 0; i < anim.Children.Count; i++)
                {
                    var kf = anim.Children[i];
                    double cue = kf.Cue.CueValue;
                    if (kf.KeyTime != TimeSpan.Zero && totalDuration.TotalSeconds > 0)
                        cue = Math.Clamp(kf.KeyTime.TotalSeconds / totalDuration.TotalSeconds, 0.0, 1.0);
                    else if (kf.KeyTime == TimeSpan.Zero && kf.Cue.CueValue == 0.0)
                        cue = 0.0;

                    for (int s = 0; s < kf.Setters.Count; s++)
                    {
                        if (kf.Setters[s] is Setter setter && setter.Property != null)
                        {
                            var prop = setter.Property;
                            Func<object?> getter;
                            if (setter.Value is BindingBase bb)
                            {
                                object? latest = AvaloniaProperty.UnsetValue;
                                var expr = bb.CreateExpression(target, prop, BindingPriority.Animation, val => latest = val);
                                _bindingSubs.Add(expr);
                                getter = () => latest;
                            }
                            else
                            {
                                var captured = setter.Value;
                                getter = () => captured;
                            }

                            if (!byProp.TryGetValue(prop, out var list))
                            {
                                list = new List<(double, Func<object?>)>();
                                byProp[prop] = list;
                            }
                            list.Add((cue, getter));
                        }
                    }
                }

                foreach (var kv in byProp)
                {
                    kv.Value.Sort((a, b) => a.Cue.CompareTo(b.Cue));
                    _tracks.Add((kv.Key, kv.Value));
                }

                _clockSub = clock.Subscribe(this);
            }

            public void OnNext(TimeSpan time)
            {
                if (_disposed) return;
                _startTime ??= time;
                var elapsed = time - _startTime.Value - _anim.Delay;
                if (elapsed < TimeSpan.Zero)
                {
                    if (_anim.FillMode is FillMode.Backward or FillMode.Both)
                        ApplyAtProgress(0.0);
                    return;
                }

                double durSec = _anim.Duration.TotalSeconds;
                double progress = durSec <= 0 ? 1.0 : Math.Clamp(elapsed.TotalSeconds * (_anim.SpeedRatio == 0 ? 1.0 : _anim.SpeedRatio) / durSec, 0.0, 1.0);
                ApplyAtProgress(progress);
            }

            private void ApplyAtProgress(double p)
            {
                for (int t = 0; t < _tracks.Count; t++)
                {
                    var (prop, keys) = _tracks[t];
                    if (keys.Count == 0) continue;

                    (double Cue, Func<object?> Getter) k0 = keys[0];
                    (double Cue, Func<object?> Getter) k1 = keys[^1];

                    if (p <= k0.Cue)
                    {
                        ApplyValue(prop, k0.Getter());
                        continue;
                    }
                    if (p >= k1.Cue)
                    {
                        ApplyValue(prop, k1.Getter());
                        continue;
                    }

                    for (int i = 0; i < keys.Count - 1; i++)
                    {
                        if (p >= keys[i].Cue && p <= keys[i + 1].Cue)
                        {
                            double span = keys[i + 1].Cue - keys[i].Cue;
                            double localP = span > 0 ? (p - keys[i].Cue) / span : 1.0;
                            var v0 = keys[i].Getter();
                            var v1 = keys[i + 1].Getter();
                            ApplyValue(prop, Interpolate(v0, v1, localP));
                            break;
                        }
                    }
                }
            }

            private void ApplyValue(AvaloniaProperty prop, object? value)
            {
                if (ReferenceEquals(value, AvaloniaProperty.UnsetValue) || ReferenceEquals(value, BindingOperations.DoNothing))
                    return;
                _target.ApplyUntypedBindingValueInternal(prop, value, BindingPriority.Animation);
            }

            private static object? Interpolate(object? a, object? b, double t)
            {
                if (a is double da && b is double db) return da + (db - da) * t;
                if (a is float fa && b is float fb) return (float)(fa + (fb - fa) * t);
                if (a is int ia && b is int ib) return (int)Math.Round(ia + (ib - ia) * t);
                if (a is Color ca && b is Color cb)
                {
                    byte Lerp(byte x, byte y) => (byte)Math.Clamp(Math.Round(x + (y - x) * t), 0, 255);
                    return Color.FromArgb(Lerp(ca.A, cb.A), Lerp(ca.R, cb.R), Lerp(ca.G, cb.G), Lerp(ca.B, cb.B));
                }
                if (a is IConvertible ca2 && b is IConvertible cb2)
                {
                    try
                    {
                        var x = Convert.ToDouble(ca2, CultureInfo.InvariantCulture);
                        var y = Convert.ToDouble(cb2, CultureInfo.InvariantCulture);
                        return x + (y - x) * t;
                    }
                    catch { }
                }
                return t < 0.5 ? a : b;
            }

            public void OnCompleted() { }
            public void OnError(Exception error) { }

            public void Dispose()
            {
                if (_disposed) return;
                _disposed = true;
                _clockSub.Dispose();
                for (int i = 0; i < _bindingSubs.Count; i++)
                    _bindingSubs[i].Dispose();
                _bindingSubs.Clear();
            }
        }
    }
}
