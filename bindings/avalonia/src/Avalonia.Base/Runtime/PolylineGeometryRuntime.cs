#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;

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

