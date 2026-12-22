// What only a window on a desktop shows: nobody runs the jobs there but the loop of the platform. The program opens a window,
// works through the steps below in an asynchronous handler and ends with 0, or says what was missing and ends with 1. It needs a
// desktop, so it is run by hand: dotnet run -c Release
// With "rest" it opens a window in which nothing happens and counts for ten seconds what the threads of the library do; with "ends" it sets the
// application up and ends without a window, while the threads that make what a first window needs are still at it.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Media;
using Avalonia.Threading;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.DesktopTest;

internal sealed class App : Application
{
    private static readonly string[] s_expected =
    [
        "opened", "after a yield", "posted", "posted in the background", "after a delay", "invoked", "arranged again",
        "another page after the transition", "posted in an inner loop", "inner loop over", "caught: of a job", "shut down",
    ];

    public static List<string> Seen { get; } = [];

    public override void OnFrameworkInitializationCompleted()
    {
        int thread = Environment.CurrentManagedThreadId;
        void See(string what) => Seen.Add(Environment.CurrentManagedThreadId == thread ? what : $"{what} (on another thread)");
        Styles.Add(new global::Avalonia.Themes.Fluent.FluentTheme());
        var pages = new[] { new Border { Background = Brushes.Red }, new Border { Background = Brushes.Blue } };
        var carousel = new Carousel { PageTransition = new CrossFade(TimeSpan.FromMilliseconds(60)), Items = { pages[0], pages[1] } };
        var window = new Window { Width = 240, Height = 160, Title = "FerroUI.Avalonia", Content = carousel };
        var lifetime = (IClassicDesktopStyleApplicationLifetime)ApplicationLifetime!;
        lifetime.MainWindow = window;
        lifetime.Exit += (_, _) => See("shut down");
        Dispatcher.UIThread.UnhandledException += (_, e) =>
        {
            See($"caught: {e.Exception.Message}");
            e.Handled = true;
        };
        window.Opened += async (_, _) =>
        {
            See("opened");
            Dispatcher.UIThread.Post(() => See("posted"));
            var background = Dispatcher.UIThread.InvokeAsync(() => See("posted in the background"), DispatcherPriority.Background);
            // What follows an await has the priority Normal, which is above that of a post without one.
            await Task.Yield();
            See("after a yield");
            await background;
            await Task.Delay(50);
            See("after a delay");
            await Dispatcher.UIThread.InvokeAsync(() => See("invoked"));
            carousel.Margin = new Thickness(10);
            await Task.Delay(100);
            if (carousel.Bounds.Width == 220) See("arranged again");
            carousel.SelectedIndex = 1;
            for (int i = 0; i < 40 && pages[0].GetVisualParent() is not null; i++) await Task.Delay(50);
            if (carousel.GetRealizedContainers().SingleOrDefault() == pages[1]) See("another page after the transition");
            var frame = new DispatcherFrame();
            Dispatcher.UIThread.Post(() => See("posted in an inner loop"));
            DispatcherTimer.RunOnce(() => frame.Continue = false, TimeSpan.FromMilliseconds(30));
            Dispatcher.UIThread.PushFrame(frame);
            See("inner loop over");
            Dispatcher.UIThread.Post(static () => throw new InvalidOperationException("of a job"));
            await Task.Delay(20);
            lifetime.Shutdown(3);
        };
        base.OnFrameworkInitializationCompleted();
    }

    [STAThread]
    private static int Main(string[] args)
    {
        if (args is ["rest" or "ends"]) return args[0] == "rest" ? Resting.Run() : Resting.End();
        new Thread(static () => { Thread.Sleep(15000); Environment.Exit(Report("The program did not end.")); }) { IsBackground = true }.Start();
        int code = AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
        return Report(code == 3 ? null : $"The exit code is {code}, not 3.");
    }

    private static int Report(string? problem)
    {
        foreach (var step in Seen) Console.WriteLine(step);
        if (problem is null && !Seen.SequenceEqual(s_expected)) problem = $"Expected: {string.Join(", ", s_expected)}";
        Console.WriteLine(problem is null ? "PASSED" : $"FAILED: {problem}");
        return problem is null ? 0 : 1;
    }
}

/// <summary>An application in which nothing happens.</summary>
internal sealed class Resting : Application
{
    private const int Seconds = 10;
    private static readonly ManualResetEventSlim s_opened = new();

    public override void OnFrameworkInitializationCompleted()
    {
        Styles.Add(new global::Avalonia.Themes.Fluent.FluentTheme());
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime lifetime)
        {
            var view = new StackPanel { Children = { new TextBlock { Text = "Nothing happens here." }, new Button { Content = "A button" }, new CheckBox { Content = "A box" } } };
            lifetime.MainWindow = new Window { Width = 320, Height = 200, Title = "FerroUI.Avalonia at rest", ShowActivated = false, Content = view };
            lifetime.MainWindow.Opened += static (_, _) => s_opened.Set();
        }
        base.OnFrameworkInitializationCompleted();
    }

    /// <summary>The window rests: no turn of the loop of the UI thread, no timer of it, no tick of the render loop and no frame in ten seconds.</summary>
    public static int Run()
    {
        int problems = 0;
        // Counted on a thread of its own, which wakes neither of the two.
        var counting = new Thread(() =>
        {
            if (!s_opened.Wait(15_000)) Environment.Exit(1);
            // The last frame of the start, and what is done with it.
            Thread.Sleep(6_000);
            var (before, busy) = (Counts(), Process.GetCurrentProcess().TotalProcessorTime);
            Thread.Sleep(Seconds * 1_000);
            var after = Counts();
            Console.WriteLine($"processor time of the process in {Seconds} s: {(Process.GetCurrentProcess().TotalProcessorTime - busy).TotalMilliseconds:F1} ms");
            string[] names = ["turns of the UI thread", "timers of the UI thread", "ticks of the render loop", "frames"];
            for (int i = 0; i < names.Length; i++)
            {
                Console.WriteLine($"{names[i]}: {before[i]} until the window was there, {after[i] - before[i]} in {Seconds} s of rest");
                if (after[i] != before[i]) problems++;
            }
            Dispatcher.UIThread.Post(static () => ((IClassicDesktopStyleApplicationLifetime)Current!.ApplicationLifetime!).Shutdown());
        }) { IsBackground = true };
        counting.Start();
        AppBuilder.Configure<Resting>().UsePlatformDetect().StartWithClassicDesktopLifetime([]);
        Console.WriteLine(problems == 0 ? "PASSED" : "FAILED: something wakes a thread while nothing happens.");
        return problems;
    }

    /// <summary>No window: the program ends at once.</summary>
    public static int End()
    {
        long start = Stopwatch.GetTimestamp();
        AppBuilder.Configure<Resting>().UsePlatformDetect().SetupWithoutStarting();
        Console.WriteLine($"set up in {Stopwatch.GetElapsedTime(start).TotalMilliseconds:F1} ms, without a window");
        return 0;
    }

    /// <summary>What the library counted since its start, read where it counts.</summary>
    private static unsafe ulong[] Counts()
    {
        ulong* counts = FerroImports.Activity();
        return [Volatile.Read(ref counts[0]), Volatile.Read(ref counts[1]), Volatile.Read(ref counts[2]), Volatile.Read(ref counts[3])];
    }
}
