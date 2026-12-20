#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;

namespace Avalonia.Animation
{
    internal static class PageTransitions
    {
        /// <summary>The transition of FerroUI of the same kind as lines of text. One an application makes itself runs in .NET only.</summary>
        internal static string TextOf(IPageTransition transition)
        {
            var text = new System.Text.StringBuilder();
            Describe(transition, text);
            return text.ToString();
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

