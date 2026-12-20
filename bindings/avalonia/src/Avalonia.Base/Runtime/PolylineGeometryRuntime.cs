#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;

namespace Avalonia.Animation
{
    internal static class PageTransitions
    {
        /// <summary>Gives a property of FerroUI the transition it has of the same kind. One an application makes itself runs in .NET only.</summary>
        internal static unsafe void Send(ulong handle, long property, IPageTransition transition)
        {
            var bytes = Of(transition);
            fixed (byte* first = bytes) FerroUI.Avalonia.Interop.FerroImports.SetTransition(handle, property, first, bytes.Length);
        }

        /// <summary>A transition as the text FerroUI reads (<c>ferro_avalonia_set_transition</c>).</summary>
        internal static byte[] Of(IPageTransition? transition)
        {
            var text = new System.Text.StringBuilder();
            if (transition != null) Describe(transition, text);
            return System.Text.Encoding.UTF8.GetBytes(text.ToString());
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

