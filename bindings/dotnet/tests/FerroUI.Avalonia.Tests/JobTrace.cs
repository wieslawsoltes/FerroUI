using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>Jobs of two priorities that run one after the other, and what each of them finds. It uses nothing but the public API, so the official packages can say
/// what is expected.</summary>
internal static class JobTrace
{
    private static readonly AsyncLocal<string?> s_flow = new();

    /// <summary>What the jobs of each part saw, in their order: what they were posted with, and the culture of the thread.</summary>
    internal static IEnumerable<string> Parts()
    {
        var ui = Dispatcher.UIThread;
        var log = new List<string>();
        void Say(string what) => log.Add($"{what}{(s_flow.Value is { } flow ? ":" + flow : "")}");
        void Post(string? flow, DispatcherPriority priority, Action job) { var before = s_flow.Value; s_flow.Value = flow; ui.Post(job, priority); s_flow.Value = before; }
        string Run() { ui.RunJobs(); string all = string.Join(" ", log); log.Clear(); return all; }

        var culture = CultureInfo.CurrentCulture;
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-GB");
        Post("one", DispatcherPriority.Normal, () =>
        {
            Say("a");
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("de-DE");
            Post("two", DispatcherPriority.Default, () =>
            {
                Say("b" + CultureInfo.CurrentCulture.Name);
                CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
                Post(null, DispatcherPriority.Normal, () => Say("c" + CultureInfo.CurrentCulture.Name));
            });
        });
        yield return Run() + " " + CultureInfo.CurrentCulture.Name;
        CultureInfo.CurrentCulture = culture;

        DispatcherUnhandledExceptionEventHandler hears = (_, e) => { Say("heard " + e.Exception.Message); e.Handled = e.Exception.Message != "last"; };
        ui.UnhandledException += hears;
        void Fail(string message, DispatcherPriority priority, Action next) => ui.Post(() => { next(); throw new InvalidOperationException(message); }, priority);
        Fail("first", DispatcherPriority.Default, () => Fail("second", DispatcherPriority.Normal, () => ui.Post(() => Say("after"), DispatcherPriority.Default)));
        yield return Run();
        Fail("last", DispatcherPriority.Default, () => { ui.Post(() => Say("normal"), DispatcherPriority.Normal); ui.Post(() => Say("default"), DispatcherPriority.Default); });
        string? thrown = null;
        try { ui.RunJobs(); }
        catch (InvalidOperationException e) { thrown = e.Message; }
        Say("thrown " + thrown);
        yield return Run();
        ui.UnhandledException -= hears;

        async Task Awaits()
        {
            for (int i = 0; i < 3; i++)
            {
                await ui.InvokeAsync(() => Say("job" + i), DispatcherPriority.Default);
                Say("then" + i);
            }
            await Dispatcher.Yield(DispatcherPriority.Background);
            Say("yielded");
            try { await ui.InvokeAsync(() => throw new InvalidOperationException("told"), DispatcherPriority.Default); }
            catch (InvalidOperationException e) { Say(e.Message); }
        }
        Post("flows", DispatcherPriority.Normal, () => _ = Awaits());
        ui.Post(() => Say("beside"), DispatcherPriority.Default);
        ui.Post(() => Say("below"), DispatcherPriority.Background);
        yield return Run();

        ui.Post(() =>
        {
            Say("outer");
            var frame = new DispatcherFrame();
            ui.Post(() => { Say("inner"); ui.Post(() => { Say("ends"); frame.Continue = false; }, DispatcherPriority.Normal); }, DispatcherPriority.Default);
            ui.PushFrame(frame);
            Say("back");
            ui.Post(() => Say("next"), DispatcherPriority.Default);
        }, DispatcherPriority.Normal);
        ui.Post(() => Say("waits"), DispatcherPriority.Default);
        yield return Run();

        var (moved, aborted) = (ui.InvokeAsync(() => Say("moved"), DispatcherPriority.Background), ui.InvokeAsync(() => Say("aborted"), DispatcherPriority.Default));
        ui.Post(() => { Say("first"); ui.Post(() => { Say("second"); moved.Priority = DispatcherPriority.Send; aborted.Abort(); }, DispatcherPriority.Normal); }, DispatcherPriority.Normal);
        ui.Post(() => Say("third"), DispatcherPriority.Default);
        yield return Run() + " " + aborted.Status;

        var timer = new DispatcherTimer(DispatcherPriority.Normal) { Interval = TimeSpan.Zero };
        int ticks = 0, jobs = 0;
        timer.Tick += (_, _) => { if (++ticks == 2) timer.Stop(); };
        void Next(DispatcherPriority priority) { if (++jobs < 2000 && ticks < 2) ui.Post(() => Next(priority == DispatcherPriority.Normal ? DispatcherPriority.Default : DispatcherPriority.Normal), priority); }
        timer.Start();
        Next(DispatcherPriority.Normal);
        ui.RunJobs();
        timer.Stop();
        yield return $"{ticks} ticks {(jobs < 2000 ? "between the jobs" : "too late")}";
    }
}
