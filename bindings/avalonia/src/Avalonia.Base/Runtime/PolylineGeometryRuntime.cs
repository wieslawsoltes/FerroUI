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
        /// <summary>Gives a property of FerroUI the transition it has of the same kind. One an application makes itself runs here when FerroUI starts it.</summary>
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
                default:
                    text.Append(transition is IProgressPageTransition ? "progress " : "own ").Append(OwnTransitions.NumberOf(transition)).Append('\n');
                    break;
            }
        }
    }

    /// <summary>The transitions applications write. FerroUI says when one starts, and waits for its end.</summary>
    internal static class OwnTransitions
    {
        private sealed class Handle(IPageTransition transition)
        {
            private readonly GCHandle _weak = GCHandle.Alloc(transition, GCHandleType.Weak);
            public nint Number => GCHandle.ToIntPtr(_weak);
            ~Handle() => _weak.Free();
        }

        private static readonly ConditionalWeakTable<IPageTransition, Handle> s_handles = new();
        private static readonly Dictionary<long, CancellationTokenSource> s_running = new();

        static unsafe OwnTransitions() => FerroImports.Transitions(&Start, &Cancel, &Update);

        public static nint NumberOf(IPageTransition transition) => s_handles.GetValue(transition, static transition => new Handle(transition)).Number;

        private static unsafe object? At(void* handle) => handle == null ? null : GCHandle.FromIntPtr((nint)handle).Target;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe int Start(void* transition, void* from, void* to, int forward, long question)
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
        private static unsafe void Update(void* transition, FerroPageProgress* e)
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

        private static async void End(Task task, long question)
        {
            try { await task; }
            catch (OperationCanceledException) { }
            finally
            {
                s_running.Remove(question);
                FerroImports.PageAnswer(question, true);
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Cancel(long question)
        {
            try { if (s_running.TryGetValue(question, out var source)) source.Cancel(); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }
    }
}
