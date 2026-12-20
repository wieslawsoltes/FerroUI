#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;

namespace Avalonia.Media
{

}

namespace Avalonia.Animation
{
    public partial class PageSlide
    {
        public PageSlide(TimeSpan duration, SlideAxis orientation = SlideAxis.Horizontal)
        {
            Duration = duration;
            Orientation = orientation;
        }
    }

    internal static class PageTransitions
    {
        /// <summary>Gives a property of FerroUI the transition it has of the same kind. One an application makes itself runs in .NET only.</summary>
        internal static unsafe void Send(ulong handle, long property, IPageTransition transition)
        {
            var text = new System.Text.StringBuilder();
            Describe(transition, text);
            var bytes = System.Text.Encoding.UTF8.GetBytes(text.ToString());
            fixed (byte* first = bytes) FerroUI.Avalonia.Interop.FerroImports.SetTransition(handle, property, first, bytes.Length);
        }

        private static void Describe(IPageTransition transition, System.Text.StringBuilder text)
        {
            switch (transition)
            {
                case CompositePageTransition all:
                    foreach (var one in all.PageTransitions) Describe(one, text);
                    break;
                case PageSlide slide:
                    text.Append(FormattableString.Invariant($"slide {slide.Duration.TotalMilliseconds} {(int)slide.Orientation} {slide.SlideInEasing.FerroName} {slide.SlideOutEasing.FerroName}\n"));
                    break;
                case CrossFade fade:
                    text.Append(FormattableString.Invariant($"fade {fade.Duration.TotalMilliseconds} 0 {fade.FadeInEasing.FerroName} {fade.FadeOutEasing.FerroName}\n"));
                    break;
            }
        }
    }
}

namespace Avalonia.Data
{
    public partial class IndexerDescriptor
    {
        public string Description => Property?.Name ?? string.Empty;

        public IDisposable Subscribe(IObserver<object> observer)
        {
            if (SourceObservable != null)
                return SourceObservable.Subscribe(observer);
            if (Source != null && Property != null)
                return Source.GetObservable(Property).Subscribe(observer!);
            return new EmptyDisposable();
        }

        private sealed class EmptyDisposable : IDisposable { public void Dispose() { } }

        public IndexerDescriptor WithMode(BindingMode mode)
            => new()
            {
                Mode = mode,
                Priority = Priority,
                Property = Property,
                Source = Source,
                SourceObservable = SourceObservable,
            };

        public IndexerDescriptor WithPriority(BindingPriority priority)
            => new()
            {
                Mode = Mode,
                Priority = priority,
                Property = Property,
                Source = Source,
                SourceObservable = SourceObservable,
            };

        public static IndexerDescriptor operator !(IndexerDescriptor binding)
            => binding.WithMode(BindingMode.TwoWay);

        public static IndexerDescriptor operator ~(IndexerDescriptor binding)
            => binding.WithMode(BindingMode.TwoWay);
    }
}
