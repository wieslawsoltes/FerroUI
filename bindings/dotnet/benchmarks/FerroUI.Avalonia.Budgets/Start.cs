using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What the first window of a program takes, in a process of its own for each turn (run.sh start, starts).</summary>
internal static class Start
{
    /// <summary>Shows a page of common controls twice and adds the times to a file, in milliseconds. A drawn page has the fonts and the pixels too.</summary>
    public static int Once(string file, long main, bool isDrawn)
    {
        long ready = Stopwatch.GetTimestamp();
        Show(isDrawn);
        long first = Stopwatch.GetTimestamp();
        Show(isDrawn);
        long second = Stopwatch.GetTimestamp();
        using var process = Process.GetCurrentProcess();
        double all = (DateTime.Now - process.StartTime).TotalMilliseconds;
        double Of(long from, long to) => Stopwatch.GetElapsedTime(from, to).TotalMilliseconds;
        File.AppendAllText(file, FormattableString.Invariant($"{all - Of(main, second):0.0} {Of(main, ready):0.0} {Of(ready, first):0.0} {Of(first, second):0.0} {all:0.0} {process.TotalProcessorTime.TotalMilliseconds:0.0}\n"));
        return 0;
    }

    internal static void Show(bool isDrawn)
    {
        var window = new Window { Width = 800, Height = 600, Content = Page() };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        if (isDrawn) using (var frame = window.CaptureRenderedFrame()) if (frame is null) throw new InvalidOperationException("Nothing was drawn.");
        window.Close();
        Dispatcher.UIThread.RunJobs();
    }

    private static Control Page()
    {
        var page = new StackPanel { Spacing = 8, Margin = new Thickness(12) };
        for (int i = 0; i < s_controls.Length; i++) page.Children.Add(Made(i));
        return page;
    }

    private static readonly string[] s_controls = ["a title", "a text box", "a check box", "a slider", "a combo box", "a progress bar", "a tab control", "a list of 100 items", "a border with three buttons"];

    /// <summary>One control of the page, by its place in the names above.</summary>
    private static Control Made(int place)
    {
        switch (place)
        {
            case 0: return new TextBlock { Text = "Settings", FontSize = 24, FontWeight = FontWeight.Bold };
            case 1: return new TextBox { Text = "A name", Width = 240 };
            case 2: return new CheckBox { Content = "Remember", IsChecked = true };
            case 3: return new Slider { Maximum = 100, Value = 40 };
            case 4: return new ComboBox { ItemsSource = new[] { "One", "Two", "Three" }, SelectedIndex = 1 };
            case 5: return new ProgressBar { Value = 30 };
            case 6: return new TabControl { ItemsSource = new[] { new TabItem { Header = "First", Content = "Text" }, new TabItem { Header = "Second" } } };
            case 7: return new ListBox { ItemsSource = Enumerable.Range(0, 100).Select(static i => $"Item {i}").ToArray(), Height = 160 };
        }
        var buttons = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto,Auto") };
        for (int i = 0; i < 3; i++)
        {
            var button = new Button { Content = "Button " + i };
            Grid.SetColumn(button, i);
            buttons.Children.Add(button);
        }
        return new Border { BorderBrush = Brushes.Gray, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Child = buttons };
    }

    /// <summary>What each step of the first window takes, and beside it the same step of a second one: milliseconds, the methods .NET compiled meanwhile and the
    /// milliseconds that took, the bytes it allocated, and the pages of memory the program touched for the first time. The window is there before it gets its content.</summary>
    public static int Parts(bool isDrawn)
    {
        var steps = new List<(string Name, Took First, Took Second)>();
        for (int turn = 0; turn < 2; turn++)
        {
            int at = 0;
            var before = Took.Now();
            void Step(string name)
            {
                var took = Took.Now().Since(before);
                if (turn == 0) steps.Add((name, took, default));
                else steps[at] = steps[at] with { Second = took };
                at++;
                before = Took.Now();
            }
            // What the measuring itself needs is compiled in a step of its own.
            Step("(measuring)");
            var window = new Window { Width = 800, Height = 600 };
            Step("the window");
            window.Show();
            Step("it is shown");
            Dispatcher.UIThread.RunJobs();
            Step("its jobs have run");
            var page = new StackPanel { Spacing = 8, Margin = new Thickness(12) };
            Step("a panel");
            for (int i = 0; i < s_controls.Length; i++)
            {
                page.Children.Add(Made(i));
                Step(s_controls[i]);
            }
            window.Content = page;
            Step("Window.Content = the panel");
            Dispatcher.UIThread.RunJobs();
            Step("it is styled and laid out");
            if (isDrawn) using (var frame = window.CaptureRenderedFrame()) if (frame is null) throw new InvalidOperationException("Nothing was drawn.");
            Step("it is drawn");
            window.Close();
            Dispatcher.UIThread.RunJobs();
            Step("the window is closed");
        }
        Console.WriteLine($"{"",-30}{"ms",8}{"compiled",10}{"its ms",8}{"kB",8}{"pages",8}{"the second",14}{"compiled",10}{"its ms",8}{"kB",8}{"pages",8}");
        steps.Add(("all of it", steps.Aggregate(default(Took), static (sum, s) => sum.And(s.First)), steps.Aggregate(default(Took), static (sum, s) => sum.And(s.Second))));
        foreach (var (name, first, second) in steps)
            Console.WriteLine(FormattableString.Invariant($"{name,-30}{first.Time,8:0.00}{first.Methods,10}{first.Compiling,8:0.00}{first.Bytes / 1000.0,8:0.0}{first.Pages,8}{second.Time,14:0.00}{second.Methods,10}{second.Compiling,8:0.00}{second.Bytes / 1000.0,8:0.0}{second.Pages,8}"));
        return 0;
    }

    /// <summary>Where this thread is: the time, what .NET compiled for it, what it allocated, and the pages of the program.</summary>
    private readonly record struct Took(double Time, long Methods, double Compiling, long Bytes, long Pages)
    {
        public static Took Now() => new(Stopwatch.GetTimestamp() * 1000.0 / Stopwatch.Frequency, JitInfo.GetCompiledMethodCount(true), JitInfo.GetCompilationTime(true).TotalMilliseconds, GC.GetAllocatedBytesForCurrentThread(), Touched());
        public Took Since(Took other) => new(Time - other.Time, Methods - other.Methods, Compiling - other.Compiling, Bytes - other.Bytes, Pages - other.Pages);
        public Took And(Took other) => new(Time + other.Time, Methods + other.Methods, Compiling + other.Compiling, Bytes + other.Bytes, Pages + other.Pages);

        private static long Touched()
        {
            long[] usage = new long[18];
            return !OperatingSystem.IsWindows() && getrusage(0, usage) == 0 ? usage[8] + usage[9] : 0;
        }

        [DllImport("libc")] private static extern int getrusage(int who, [Out] long[] usage);
    }

    /// <summary>The times of several programs beside each other: the first is what the others are compared with.</summary>
    public static int Report(IEnumerable<string> files)
    {
        string[] parts = ["until the program begins", "the application is set up", "the first window", "the second window", "all of it", "time of the processor"];
        var programs = files.Select(static f => (Name: Path.GetFileNameWithoutExtension(f), Turns: File.ReadAllLines(f).Select(static l => l.Split(' ').Select(static n => double.Parse(n, System.Globalization.CultureInfo.InvariantCulture)).ToArray()).ToArray())).ToArray();
        Console.WriteLine($"{"ms, the middle of " + programs[0].Turns.Length + " turns",-30}{string.Concat(programs.Select(static p => $"{p.Name,24}"))}");
        for (int part = 0; part < parts.Length; part++)
        {
            double[] middles = programs.Select(p => p.Turns.Select(t => t[part]).Order().ElementAt(p.Turns.Length / 2)).ToArray();
            Console.WriteLine($"{parts[part],-30}{middles[0],24:0.0}{string.Concat(middles.Skip(1).Select(m => $"{m,14:0.0} {$"({middles[0] / m:0.00}x)",9}"))}");
        }
        return 0;
    }
}
