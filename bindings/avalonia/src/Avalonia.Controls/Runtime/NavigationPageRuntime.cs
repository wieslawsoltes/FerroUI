#nullable enable
// Pages: FerroUI navigates and says what happens to each of them.
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Avalonia.Animation;
using Avalonia.LogicalTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public abstract partial class Page
    {
        static Page() => PageNavigationSystemBackButtonPressedEvent.AddClassHandler<Page>(static (page, e) => e.Handled = e.Handled || page.OnSystemBackButtonPressed());

        protected virtual bool OnSystemBackButtonPressed() => false;

        protected override unsafe void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            FerroImports.PageWatch(handle, (void*)GCHandle.ToIntPtr(Weak), &OnEvent);
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe int OnEvent(void* data, FerroPageEvent* e)
        {
            try { return GCHandle.FromIntPtr((nint)data).Target is Page page ? page.OnEvent(in *e) : 0; }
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
                case 0:
                    var to = new NavigatedToEventArgs(other, kind, ParameterOf(in e));
                    OnNavigatedTo(to);
                    NavigatedTo?.Invoke(this, to);
                    break;
                case 1:
                    var leaving = new NavigatingFromEventArgs(other, kind, ParameterOf(in e));
                    var asked = AskAsync(leaving);
                    if (asked.IsCompletedSuccessfully) return leaving.Cancel ? 1 : 0;
                    Answer(asked, leaving, e.Question);
                    return 2;
                case 2:
                    var from = new NavigatedFromEventArgs(other, kind, ParameterOf(in e));
                    OnNavigatedFrom(from);
                    NavigatedFrom?.Invoke(this, from);
                    break;
                case 3:
                    Navigation = e.Kind == 0 ? null : _host;
                    break;
                case 11:
                    using (Adopting(CurrentPageProperty)) SetCurrentValue(CurrentPageProperty, other);
                    break;
                case 12 or 13 when GCHandle.FromIntPtr((nint)e.Page).Target is StyledElement child:
                    if (e.What == 13) ReleaseLogicalChild(child);
                    else if (child.Parent != this) AdoptLogicalChild(child);
                    break;
            }
            return 0;
        }

        /// <summary>The page that was last asked to show this one.</summary>
        private protected NavigationPage? _host;

        private async Task AskAsync(NavigatingFromEventArgs e)
        {
            OnNavigatingFrom(e);
            foreach (var handler in Delegate.EnumerateInvocationList(Navigating))
            {
                if (e.Cancel) return;
                await handler(e);
            }
        }

        private static async void Answer(Task asked, NavigatingFromEventArgs e, long question)
        {
            try { await asked; }
            catch
            {
                // A handler that fails keeps the page.
                FerroImports.PageAnswer(question, true);
                throw;
            }
            FerroImports.PageAnswer(question, e.Cancel);
        }

        private protected object? ParameterOf(in FerroPageEvent e) => Held.Read(new FerroObjectForm(e.ParameterNumber, e.ParameterSerial), GCHandle.ToIntPtr(Weak));
        private ref FerroHeld Held => ref ((IFerroHolder)this).Held;
        private protected FerroObjectForm Keep(object? parameter) => parameter is null ? default : Held.Keep(parameter, GCHandle.ToIntPtr(Weak));
    }

    public partial class NavigationPage
    {
        public IReadOnlyList<Page> NavigationStack => StackOf(isOver: false);
        public IReadOnlyList<Page> ModalStack => StackOf(isOver: true);

        private unsafe Page[] StackOf(bool isOver)
        {
            var pages = new Page[FerroImports.PageStack(FerroHandle, isOver, null, 0)];
            var data = stackalloc void*[pages.Length];
            FerroImports.PageStack(FerroHandle, isOver, data, pages.Length);
            for (int i = 0; i < pages.Length; i++) pages[i] = Of(data[i])!;
            return pages;
        }

        private protected override unsafe int OnEvent(in FerroPageEvent e)
        {
            if (e.What is < 4 or > 10) return base.OnEvent(in e);
            var page = Of(e.Page)!;
            switch (e.What)
            {
                case 4: Pushed?.Invoke(this, new NavigationEventArgs(page, (NavigationType)e.Kind, ParameterOf(in e))); break;
                case 5: Popped?.Invoke(this, new NavigationEventArgs(page, (NavigationType)e.Kind, ParameterOf(in e))); break;
                case 6: PoppedToRoot?.Invoke(this, new NavigationEventArgs(page, (NavigationType)e.Kind, ParameterOf(in e))); break;
                case 7: PageInserted?.Invoke(this, new PageInsertedEventArgs(page, Of(e.Before)!)); break;
                case 8: PageRemoved?.Invoke(this, new PageRemovedEventArgs(page)); break;
                case 9: ModalPushed?.Invoke(this, new ModalPushedEventArgs(page)); break;
                case 10: ModalPopped?.Invoke(this, new ModalPoppedEventArgs(page)); break;
            }
            return 0;
        }

        /// <summary>What <c>ferro_avalonia_page_go</c> does.</summary>
        private enum Way { Push, Pop, PopToRoot, PopToPage, PushModal, PopModal, PopAllModals, Replace, Insert, Remove }

        /// <summary>Has FerroUI navigate. Without <paramref name="animates"/> it does so by the transition of this control.</summary>
        private unsafe Task<Page?> Go(Way way, Page? page = null, Page? before = null, bool animates = false, IPageTransition? transition = null, object? parameter = null)
        {
            FerroSharedRing.FlushIfPending();
            if (page != null)
            {
                _pages.Add(page);
                if (way is not (Way.PopToPage or Way.Remove)) page._host = this;
            }
            var result = new TaskCompletionSource<Page?>();
            var (text, form) = (animates ? PageTransitions.Of(transition) : [], Keep(parameter));
            // A transition an application wrote is known to FerroUI by a weak handle only.
            var state = GCHandle.Alloc((this, result, transition));
            fixed (byte* first = text)
                FerroNative.Check(FerroImports.PageGo(FerroHandle, (int)way, page?.EnsureElement() ?? 0, before?.EnsureElement() ?? 0, animates, first, text.Length, form.Number, form.Serial, (void*)GCHandle.ToIntPtr(state), &OnDone));
            page?.WatchAttachment();
            return result.Task;
        }

        /// <summary>The pages of both stacks, and one that comes: FerroUI knows them, and here somebody has them.</summary>
        private readonly HashSet<Page> _pages = [];

        private void Keep()
        {
            _pages.Clear();
            _pages.UnionWith(NavigationStack);
            _pages.UnionWith(ModalStack);
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe void OnDone(void* state, void* popped, int failed, byte* error, long length)
        {
            var handle = GCHandle.FromIntPtr((nint)state);
            var (owner, result, _) = ((NavigationPage, TaskCompletionSource<Page?>, IPageTransition?))handle.Target!;
            handle.Free();
            var page = Of(popped);
            owner.Keep();
            if (failed == 0) result.TrySetResult(page);
            else
            {
                var text = Encoding.UTF8.GetString(error, (int)length);
                result.TrySetException(failed == 2 ? new ArgumentException(text) : new InvalidOperationException(text));
            }
        }

        private bool _isRestoring;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != PagesProperty || _isRestoring) return;
            _isRestoring = true;
            try { SetCurrentValue(PagesProperty, change.OldValue); }
            finally { _isRestoring = false; }
            throw new InvalidOperationException("Direct assignment to NavigationPage.Pages is not supported. Use PushAsync, PopAsync, InsertPage, RemovePage, or ReplaceAsync to modify the navigation stack.");
        }

        private static Page Given(Page page, [CallerArgumentExpression(nameof(page))] string? name = null) => page ?? throw new ArgumentNullException(name);

        public Task PushAsync(Page page) => Go(Way.Push, Given(page));
        public Task PushAsync(Page page, IPageTransition? transition) => Go(Way.Push, Given(page), animates: true, transition: transition);
        public Task PushAsync(Page page, IPageTransition? transition, object? parameter) => Go(Way.Push, Given(page), animates: true, transition: transition, parameter: parameter);
        public Task<Page?> PopAsync() => Go(Way.Pop);
        public Task<Page?> PopAsync(IPageTransition? transition) => Go(Way.Pop, animates: true, transition: transition);
        public Task PopToRootAsync() => Go(Way.PopToRoot);
        public Task PopToRootAsync(IPageTransition? transition) => Go(Way.PopToRoot, animates: true, transition: transition);
        public Task PopToPageAsync(Page page) => Go(Way.PopToPage, Given(page));
        public Task PopToPageAsync(Page page, IPageTransition? transition) => Go(Way.PopToPage, Given(page), animates: true, transition: transition);
        public Task PushModalAsync(Page page) => Go(Way.PushModal, Given(page));
        public Task PushModalAsync(Page page, IPageTransition? transition) => Go(Way.PushModal, Given(page), animates: true, transition: transition);
        public Task PushModalAsync(Page page, IPageTransition? transition, object? parameter) => Go(Way.PushModal, Given(page), animates: true, transition: transition, parameter: parameter);
        public Task<Page?> PopModalAsync() => Go(Way.PopModal);
        public Task<Page?> PopModalAsync(IPageTransition? transition) => Go(Way.PopModal, animates: true, transition: transition);
        public Task PopAllModalsAsync() => Go(Way.PopAllModals);
        public Task PopAllModalsAsync(IPageTransition? transition) => Go(Way.PopAllModals, animates: true, transition: transition);
        public Task ReplaceAsync(Page page) => Go(Way.Replace, Given(page));
        public Task ReplaceAsync(Page page, IPageTransition? transition) => Go(Way.Replace, Given(page), animates: true, transition: transition);
        public Task ReplaceAsync(Page page, IPageTransition? transition, object? parameter) => Go(Way.Replace, Given(page), animates: true, transition: transition, parameter: parameter);
        public void InsertPage(Page page, Page before) => Go(Way.Insert, Given(page), Given(before)).GetAwaiter().GetResult();
        public void RemovePage(Page page) => Go(Way.Remove, Given(page)).GetAwaiter().GetResult();

        public static object? GetHeader(Page page) => page.Header;
        public static void SetHeader(Page page, object? header) => page.Header = header;
    }
}
