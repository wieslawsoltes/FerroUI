#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Animation
{
    internal static class PageTransitions
    {
        /// <summary>The transition of FerroUI of the same kind as lines of text. One an application makes itself runs here when FerroUI starts it.</summary>
        internal static string TextOf(IPageTransition transition)
        {
            var text = new System.Text.StringBuilder();
            Describe(transition, text);
            return text.ToString();
        }

        internal static byte[] Of(IPageTransition? transition) => transition is null ? [] : System.Text.Encoding.UTF8.GetBytes(TextOf(transition));

        private static void Describe(IPageTransition transition, System.Text.StringBuilder text)
        {
            switch (transition)
            {
                case CompositePageTransition all:
                    foreach (var one in all.PageTransitions) Describe(one, text);
                    break;
                case PageSlide slide:
                    text.Append(FormattableString.Invariant($"{(slide is Rotate3DTransition ? "rotate" : "slide")} {slide.Duration.TotalMilliseconds} {(int)slide.Orientation} {slide.SlideInEasing.FerroName} {slide.SlideOutEasing.FerroName} {(int)slide.FillMode} {(slide as Rotate3DTransition)?.Depth}\n"));
                    break;
                case CrossFade fade:
                    text.Append(FormattableString.Invariant($"fade {fade.Duration.TotalMilliseconds} 0 {fade.FadeInEasing.FerroName} {fade.FadeOutEasing.FerroName} {(int)fade.FillMode}\n"));
                    break;
                default:
                    text.Append(transition is IProgressPageTransition ? "progress " : "own ").Append(OwnTransitions.NumberOf(transition)).Append('\n');
                    break;
            }
        }
    }

    /// <summary>The transitions applications write. FerroUI says when one starts, and waits for its end.</summary>
    internal static unsafe class OwnTransitions
    {
        private sealed class Handle(object own)
        {
            private readonly GCHandle _weak = GCHandle.Alloc(own, GCHandleType.Weak);
            public nint Number => GCHandle.ToIntPtr(_weak);
            ~Handle() => _weak.Free();
        }

        private static readonly ConditionalWeakTable<object, Handle> s_handles = new();
        private static readonly Dictionary<long, CancellationTokenSource> s_running = new();

        static OwnTransitions() => FerroImports.Transitions(&Start, &Cancel, &Update);

        /// <summary>The weak handle of a transition or an easing of an application.</summary>
        public static nint NumberOf(object own)
        {
            NativeAnimations.Start();
            return s_handles.GetValue(own, static own => new Handle(own)).Number;
        }

        private static object? At(void* handle) => handle == null ? null : GCHandle.FromIntPtr((nint)handle).Target;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Start(void* transition, void* from, void* to, int forward, long question)
        {
            try
            {
                if (At(transition) is not IPageTransition own) return 0;
                var source = new CancellationTokenSource();
                var task = own.Start(At(from) as Visual, At(to) as Visual, forward != 0, source.Token);
                if (task.IsCompletedSuccessfully) return 0;
                s_running[question] = source;
                End(task, question);
                return 2;
            }
            catch (Exception e)
            {
                FerroElementBridge.Failed(e);
                return 0;
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Update(void* transition, FerroPageProgress* e)
        {
            try
            {
                if (At(transition) is not IProgressPageTransition own) return;
                if (e->Count < 0)
                {
                    if (At(e->From) is Visual visual) own.Reset(visual);
                    return;
                }
                var items = new List<PageTransitionItem>(e->Count);
                for (int i = 0; i < e->Count; i++) if (At(e->Items[i].Page) is Visual page) items.Add(new PageTransitionItem((int)e->Items[i].Index, page, e->Items[i].Offset));
                own.Update(e->Progress, At(e->From) as Visual, At(e->To) as Visual, e->Forward != 0, e->PageLength, items);
            }
            catch (Exception error) { FerroElementBridge.Failed(error); }
        }

        private static void End(Task task, long question) => task.ContinueWith(static (task, question) =>
        {
            s_running.Remove((long)question!);
            FerroImports.PageAnswer((long)question!, true);
            if (task.Exception is { } e) FerroElementBridge.Failed(e.InnerException ?? e);
        }, question, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.FromCurrentSynchronizationContext());

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Cancel(long question)
        {
            try { if (s_running.TryGetValue(question, out var source)) source.Cancel(); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }
    }
}
