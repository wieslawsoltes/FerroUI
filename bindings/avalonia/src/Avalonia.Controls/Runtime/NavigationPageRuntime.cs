#nullable enable
// Pages: FerroUI navigates and says what happens to each of them (managed_pages.rs).
using System.Runtime.InteropServices;
using Avalonia.Animation;

namespace Avalonia.Controls
{
    public abstract partial class Page
    {
        internal override unsafe int ElementPageEvent(nint what)
        {
            ref readonly var e = ref *(FerroPageEvent*)what;
            if (e.What == 3) Navigation = PageOf(e.Page) as INavigation;
            if (e.What != 1) return Happened(in e);
            var leaving = new NavigatingFromEventArgs(PageOf(e.Page), (NavigationType)e.Kind, ParameterOf(in e));
            var asked = SendNavigatingAsync(leaving);
            if (asked.IsCompletedSuccessfully) return leaving.Cancel ? 1 : 0;
            Answer(asked, leaving, e.Question);
            return 2;
        }

        /// <summary>A handler that fails keeps the page.</summary>
        private static async void Answer(Task asked, NavigatingFromEventArgs e, long question)
        {
            try { await asked; }
            finally { FerroImports.PageAnswer(question, e.Cancel || !asked.IsCompletedSuccessfully); }
        }

        private protected static unsafe Page? PageOf(void* data) => FerroElementBridge.ObjectOf(data) as Page;
        private protected object? ParameterOf(in FerroPageEvent e) => ((IFerroHolder)this).Held.Read(new FerroObjectForm(e.ParameterNumber, e.ParameterSerial), GCHandle.ToIntPtr(Weak));
    }

    public partial class NavigationPage
    {
        /// <summary>The pages of both stacks: FerroUI knows them, and here somebody has them.</summary>
        private Page[] _pages = [];

        /// <summary>Has FerroUI navigate (<c>ferro_avalonia_page_go</c>). Without <paramref name="animates"/> it does so by the transition of this control.</summary>
        private unsafe Task<Page?> Go(int way, Page? page = null, Page? before = null, bool animates = false, IPageTransition? transition = null, object? parameter = null)
        {
            FerroSharedRing.FlushIfPending();
            var result = new TaskCompletionSource<Page?>();
            var (text, form) = (animates ? PageTransitions.Of(transition) : [], parameter is null ? default : ((IFerroHolder)this).Held.Keep(parameter, GCHandle.ToIntPtr(Weak)));
            // The page that comes, and a transition an application wrote, are known to FerroUI by a weak handle only.
            var state = GCHandle.Alloc((this, result, page, transition));
            fixed (byte* first = text)
                FerroNative.Check(FerroImports.PageGo(FerroHandle, way, page?.FerroHandle ?? 0, before?.FerroHandle ?? 0, animates, first, text.Length, form.Number, form.Serial, (void*)GCHandle.ToIntPtr(state), &DoneCalled));
            return result.Task;
        }

        private static void Done(nint state, Page? popped, int failed, string error)
        {
            var handle = GCHandle.FromIntPtr(state);
            var (owner, result, _, _) = ((NavigationPage, TaskCompletionSource<Page?>, Page?, IPageTransition?))handle.Target!;
            handle.Free();
            owner._pages = [.. owner.NavigationStack, .. owner.ModalStack];
            if (failed == 0) result.TrySetResult(popped);
            else result.TrySetException(failed == 2 ? new ArgumentException(error) : new InvalidOperationException(error));
        }
    }
}
