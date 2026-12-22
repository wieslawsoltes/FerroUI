#nullable enable
// Pages: FerroUI navigates and says what happens to each of them.
using System.Runtime.InteropServices;
using Avalonia.Animation;

namespace Avalonia.Controls
{
    public abstract partial class Page
    {
        protected override unsafe void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            FerroImports.PageWatch(handle, (void*)GCHandle.ToIntPtr(Weak), &OnEvent);
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe int OnEvent(void* data, FerroPageEvent* e)
        {
            try { return Of(data)?.OnEvent(in *e) ?? 0; }
            catch (Exception error)
            {
                FerroElementBridge.Failed(error);
                return 0;
            }
        }

        internal static unsafe Page? Of(void* data) => data == null ? null : GCHandle.FromIntPtr((nint)data).Target as Page;

        /// <summary>FerroUI says what happens to the page (<c>FerroPageEvent</c>). The answer is 1 for one that stays, and 2 for one that answers later.</summary>
        private protected virtual unsafe int OnEvent(in FerroPageEvent e)
        {
            var (other, kind) = (Of(e.Page), (NavigationType)e.Kind);
            switch (e.What)
            {
                case 0: SendNavigatedTo(new NavigatedToEventArgs(other, kind, ParameterOf(in e))); break;
                case 1:
                    var leaving = new NavigatingFromEventArgs(other, kind, ParameterOf(in e));
                    var asked = SendNavigatingAsync(leaving);
                    if (asked.IsCompletedSuccessfully) return leaving.Cancel ? 1 : 0;
                    Answer(asked, leaving, e.Question);
                    return 2;
                case 2: SendNavigatedFrom(new NavigatedFromEventArgs(other, kind, ParameterOf(in e))); break;
                case 3: Navigation = e.Kind == 0 ? null : _host; break;
                case 11: using (Adopting(CurrentPageProperty)) SetCurrentValue(CurrentPageProperty, other); break;
            }
            return 0;
        }

        /// <summary>The page that was last asked to show this one.</summary>
        internal NavigationPage? _host;

        /// <summary>A handler that fails keeps the page.</summary>
        private static async void Answer(Task asked, NavigatingFromEventArgs e, long question)
        {
            try { await asked; }
            finally { FerroImports.PageAnswer(question, e.Cancel || !asked.IsCompletedSuccessfully); }
        }

        private protected object? ParameterOf(in FerroPageEvent e) => ((IFerroHolder)this).Held.Read(new FerroObjectForm(e.ParameterNumber, e.ParameterSerial), GCHandle.ToIntPtr(Weak));
    }

    public partial class NavigationPage
    {
        /// <summary>The pages of both stacks, and one that comes: FerroUI knows them, and here somebody has them.</summary>
        private readonly HashSet<Page> _pages = [];
        private bool _isRestoring;

        public IReadOnlyList<Page> NavigationStack => ListOf<Page>(6);
        public IReadOnlyList<Page> ModalStack => ListOf<Page>(7);

        private protected override unsafe int OnEvent(in FerroPageEvent e)
        {
            if (e.What is < 4 or > 10) return base.OnEvent(in e);
            var page = Of(e.Page)!;
            var args = new NavigationEventArgs(page, (NavigationType)e.Kind, ParameterOf(in e));
            switch (e.What)
            {
                case 4: Pushed?.Invoke(this, args); break;
                case 5: Popped?.Invoke(this, args); break;
                case 6: PoppedToRoot?.Invoke(this, args); break;
                case 7: PageInserted?.Invoke(this, new PageInsertedEventArgs(page, Of(e.Before)!)); break;
                case 8: PageRemoved?.Invoke(this, new PageRemovedEventArgs(page)); break;
                case 9: ModalPushed?.Invoke(this, new ModalPushedEventArgs(page)); break;
                case 10: ModalPopped?.Invoke(this, new ModalPoppedEventArgs(page)); break;
            }
            return 0;
        }

        private static Page Given(Page page, [CallerArgumentExpression(nameof(page))] string? name = null) => page ?? throw new ArgumentNullException(name);
        public void InsertPage(Page page, Page before) => Go(8, Given(page), Given(before)).GetAwaiter().GetResult();
        public void RemovePage(Page page) => Go(9, Given(page)).GetAwaiter().GetResult();

        /// <summary>Has FerroUI navigate (<c>ferro_avalonia_page_go</c>). Without <paramref name="animates"/> it does so by the transition of this control.</summary>
        private unsafe Task<Page?> Go(int way, Page? page = null, Page? before = null, bool animates = false, IPageTransition? transition = null, object? parameter = null)
        {
            FerroSharedRing.FlushIfPending();
            if (page != null) _pages.Add(page);
            if (page != null && way is not (3 or 9)) page._host = this;
            var result = new TaskCompletionSource<Page?>();
            var (text, form) = (animates ? PageTransitions.Of(transition) : [], parameter is null ? default : ((IFerroHolder)this).Held.Keep(parameter, GCHandle.ToIntPtr(Weak)));
            // A transition an application wrote is known to FerroUI by a weak handle only.
            var state = GCHandle.Alloc((this, result, transition));
            fixed (byte* first = text)
                FerroNative.Check(FerroImports.PageGo(FerroHandle, way, page?.FerroHandle ?? 0, before?.FerroHandle ?? 0, animates, first, text.Length, form.Number, form.Serial, (void*)GCHandle.ToIntPtr(state), &OnDone));
            return result.Task;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe void OnDone(void* state, void* popped, int failed, byte* error, long length)
        {
            var handle = GCHandle.FromIntPtr((nint)state);
            var (owner, result, _) = ((NavigationPage, TaskCompletionSource<Page?>, IPageTransition?))handle.Target!;
            handle.Free();
            var page = Of(popped);
            owner._pages.Clear();
            owner._pages.UnionWith([.. owner.NavigationStack, .. owner.ModalStack]);
            var text = Encoding.UTF8.GetString(error, (int)length);
            if (failed == 0) result.TrySetResult(page);
            else result.TrySetException(failed == 2 ? new ArgumentException(text) : new InvalidOperationException(text));
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != PagesProperty || _isRestoring) return;
            _isRestoring = true;
            try { SetCurrentValue(PagesProperty, change.OldValue); }
            finally { _isRestoring = false; }
            throw new InvalidOperationException("Direct assignment to NavigationPage.Pages is not supported. Use PushAsync, PopAsync, InsertPage, RemovePage, or ReplaceAsync to modify the navigation stack.");
        }
    }
}
