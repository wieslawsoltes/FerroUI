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

        private static readonly Dictionary<long, (TaskCompletionSource Task, CancellationTokenRegistration Stop)> s_running = new();
        private static long s_last;

        /// <summary>FerroUI runs a transition of its own for who asks .NET to.</summary>
        internal static unsafe Task Start(IPageTransition transition, Visual? from, Visual? to, bool forward, CancellationToken token)
        {
            if (token.IsCancellationRequested) return Task.CompletedTask;
            var (number, text, task) = (++s_last, Of(transition), new TaskCompletionSource());
            if (text.Length == 0) return Task.CompletedTask;
            FerroSharedRing.FlushIfPending();
            fixed (byte* start = text) FerroNative.Check(FerroImports.TransitionRun(start, text.Length, from?.FerroHandle ?? 0, to?.FerroHandle ?? 0, forward, number, &Done));
            s_running.Add(number, (task, token.Register(static number => FerroImports.TransitionStop((long)number!), number)));
            return task.Task;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Done(long number)
        {
            if (!s_running.Remove(number, out var running)) return;
            running.Stop.Dispose();
            running.Task.SetResult();
        }

        internal static unsafe void Update(IPageTransition transition, double progress, Visual? from, Visual? to, bool forward, double length, IReadOnlyList<PageTransitionItem> visible)
        {
            var items = new FerroPageItem[visible.Count];
            for (int i = 0; i < items.Length; i++) items[i] = new() { Page = (void*)visible[i].Visual.FerroHandle, Offset = visible[i].ViewportCenterOffset, Index = visible[i].Index };
            fixed (FerroPageItem* all = items)
                Follow(transition, new() { Progress = progress, PageLength = length, From = (void*)(from?.FerroHandle ?? 0), To = (void*)(to?.FerroHandle ?? 0), Forward = forward ? 1 : 0, Count = items.Length, Items = all });
        }

        internal static unsafe void Reset(IPageTransition transition, Visual visual) => Follow(transition, new() { From = (void*)visual.FerroHandle, Count = -1 });

        private static unsafe void Follow(IPageTransition transition, FerroPageProgress progress)
        {
            var text = Of(transition);
            FerroSharedRing.FlushIfPending();
            fixed (byte* start = text) FerroNative.Check(FerroImports.TransitionUpdate(start, text.Length, &progress));
        }
    }

    /// <summary>The transitions applications write. FerroUI says when one starts, and waits for its end.</summary>
    internal static unsafe class OwnTransitions
    {
        private sealed class Handle(IPageTransition transition)
        {
            private readonly GCHandle _weak = GCHandle.Alloc(transition, GCHandleType.Weak);
            public nint Number => GCHandle.ToIntPtr(_weak);
            ~Handle() => _weak.Free();
        }

        private static readonly ConditionalWeakTable<IPageTransition, Handle> s_handles = new();
        private static readonly Dictionary<long, CancellationTokenSource> s_running = new();

        static OwnTransitions() => FerroImports.Transitions(&Start, &Cancel, &Update);

        public static nint NumberOf(IPageTransition transition) => s_handles.GetValue(transition, static transition => new Handle(transition)).Number;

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
