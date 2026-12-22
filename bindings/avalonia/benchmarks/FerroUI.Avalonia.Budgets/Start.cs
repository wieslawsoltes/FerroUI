using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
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

    private static void Show(bool isDrawn)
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
        page.Children.Add(new TextBlock { Text = "Settings", FontSize = 24, FontWeight = FontWeight.Bold });
        page.Children.Add(new TextBox { Text = "A name", Width = 240 });
        page.Children.Add(new CheckBox { Content = "Remember", IsChecked = true });
        page.Children.Add(new Slider { Maximum = 100, Value = 40 });
        page.Children.Add(new ComboBox { ItemsSource = new[] { "One", "Two", "Three" }, SelectedIndex = 1 });
        page.Children.Add(new ProgressBar { Value = 30 });
        page.Children.Add(new TabControl { ItemsSource = new[] { new TabItem { Header = "First", Content = "Text" }, new TabItem { Header = "Second" } } });
        page.Children.Add(new ListBox { ItemsSource = Enumerable.Range(0, 100).Select(static i => $"Item {i}").ToArray(), Height = 160 });
        var buttons = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto,Auto") };
        for (int i = 0; i < 3; i++)
        {
            var button = new Button { Content = "Button " + i };
            Grid.SetColumn(button, i);
            buttons.Children.Add(button);
        }
        page.Children.Add(new Border { BorderBrush = Brushes.Gray, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Child = buttons });
        return page;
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
