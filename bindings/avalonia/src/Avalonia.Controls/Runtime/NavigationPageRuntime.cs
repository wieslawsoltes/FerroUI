#nullable enable
// Pages: FerroUI navigates and says what happens to each of them (managed_pages.rs, `happens` in bridge.json).
using System.Runtime.InteropServices;
using Avalonia.Animation;
using Avalonia.Platform.Storage;

namespace Avalonia.Controls
{
    public abstract partial class Page
    {
        /// <summary>What a task of an application answers: 1 for yes, and 2 where the answer comes later. One that fails says yes, and the page stays.</summary>
        private protected static int Later(Task asked, long question, Func<bool> answer)
        {
            if (asked.IsCompletedSuccessfully) return answer() ? 1 : 0;
            Wait();
            return 2;

            async void Wait()
            {
                try { await asked; }
                finally { FerroImports.PageAnswer(question, !asked.IsCompletedSuccessfully || answer()); }
            }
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
            FerroChanges.TakeIfPending();
            var (text, form) = (animates ? PageTransitions.Of(transition) : [], parameter is null ? default : ((IFerroHolder)this).Held.Keep(parameter, GCHandle.ToIntPtr(Weak)));
            var (answer, token) = FerroAsked.Question(ended =>
            {
                // FerroUI knew the page that came, and a transition an application wrote, by a weak handle only.
                GC.KeepAlive((page, transition));
                _pages = [.. NavigationStack, .. ModalStack];
                return PageOf((void*)ended.Value);
            });
            fixed (byte* first = text)
                FerroNative.Check(FerroImports.PageGo(FerroHandle, way, page?.FerroHandle ?? 0, before?.FerroHandle ?? 0, animates, first, text.Length, form.Number, form.Serial, &FerroAsked.OnEnded, token));
            return answer;
        }
    }
}
