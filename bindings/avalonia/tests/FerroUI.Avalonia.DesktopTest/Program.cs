// What only a window on a desktop shows: nobody runs the jobs there but the loop of the platform. The program opens a window,
// works through the steps below in an asynchronous handler and ends with 0, or says what was missing and ends with 1. It needs a
// desktop, so it is run by hand: dotnet run -c Release
using System;
using System.Collections.Generic;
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
