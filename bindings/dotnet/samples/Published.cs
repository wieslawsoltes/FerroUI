using System;
using System.IO;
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

    /// <summary>For a check without anybody at the screen: a file for what the window showed after a second and a half, when it closes. A console would be a part of
    /// the program that an application with windows does not have.</summary>
    public static void CloseAfter(Window window, Func<string> shown)
    {
        if (Environment.GetEnvironmentVariable("SAMPLE_SHOWN") is { Length: > 0 } file)
            window.Opened += (_, _) => DispatcherTimer.RunOnce(() => { File.WriteAllText(file, $"shown {window.Bounds.Width:0}x{window.Bounds.Height:0}, {shown()}"); window.Close(); }, TimeSpan.FromSeconds(1.5));
    }
}

internal static class Program
{
    [STAThread]
    public static int Main(string[] args) => AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
}
