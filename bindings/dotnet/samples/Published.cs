using System;
using System.IO;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Rendering.Composition;
using Avalonia.Themes.Fluent;

/// <summary>What the applications whose published size is measured have in common: the Fluent theme and one window.</summary>
internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new MainWindow();
        base.OnFrameworkInitializationCompleted();
    }

    /// <summary>For a check without anybody at the screen: a file for when the first frame of the open window was drawn, and what the window showed a second and a half
    /// later, when it closes. Without a frame in ten seconds the application ends with an error. A console would be a part of the program that an application with
    /// windows does not have.</summary>
    public static void CloseAfter(Window window, Func<string> shown)
    {
        if (Environment.GetEnvironmentVariable("SAMPLE_SHOWN") is not { Length: > 0 } file) return;
        window.Opened += async (_, _) =>
        {
            var frame = ElementComposition.GetElementVisual(window)!.Compositor.RequestCompositionBatchCommitAsync().Rendered;
            await Task.WhenAny(frame, Task.Delay(TimeSpan.FromSeconds(10)));
            if (!frame.IsCompletedSuccessfully) Environment.Exit(3);
            long drawn = (DateTime.UtcNow - DateTime.UnixEpoch).Ticks / 10;
            await Task.Delay(TimeSpan.FromSeconds(1.5));
            File.WriteAllText(file, $"shown {window.Bounds.Width:0}x{window.Bounds.Height:0}, {shown()}\n{drawn}");
            window.Close();
        };
    }
}

internal static class Program
{
    [STAThread]
    public static int Main(string[] args) => AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
}
