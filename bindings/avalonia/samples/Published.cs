using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Themes.Fluent;
using Avalonia.Threading;

/// <summary>What the applications whose published size is measured have in common: the Fluent theme and one window.</summary>
internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new MainWindow();
        base.OnFrameworkInitializationCompleted();
    }

    /// <summary>For a check without anybody at the screen: how many milliseconds the window stays; then it says what it showed and closes.</summary>
    public static void CloseAfter(Window window, Func<string> shown)
    {
        if (int.TryParse(Environment.GetEnvironmentVariable("SAMPLE_EXIT_MS"), out int stays))
            window.Opened += (_, _) => DispatcherTimer.RunOnce(() => { Console.WriteLine($"shown {window.Bounds.Width:0}x{window.Bounds.Height:0}, {shown()}"); window.Close(); }, TimeSpan.FromMilliseconds(stays));
    }
}

internal static class Program
{
    [STAThread]
    public static int Main(string[] args) => AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
}
