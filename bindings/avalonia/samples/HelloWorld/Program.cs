using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Layout;
using Avalonia.Themes.Fluent;
using Avalonia.Threading;

namespace HelloWorld;

internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new MainWindow();
        base.OnFrameworkInitializationCompleted();
    }
}

internal sealed class MainWindow : Window
{
    public MainWindow()
    {
        (Title, Width, Height) = ("Hello, World!", 400, 240);
        var text = new TextBlock { Text = "Hello, World!", FontSize = 24, HorizontalAlignment = HorizontalAlignment.Center };
        var button = new Button { Content = "Click me", HorizontalAlignment = HorizontalAlignment.Center };
        int clicks = 0;
        button.Click += (_, _) => text.Text = $"Clicked {++clicks} times";
        Content = new StackPanel { Spacing = 12, VerticalAlignment = VerticalAlignment.Center, Children = { text, button } };
        // For a check without anybody at the screen: how long the window stays.
        if (int.TryParse(Environment.GetEnvironmentVariable("HELLO_EXIT_MS"), out int stays))
            Opened += (_, _) => DispatcherTimer.RunOnce(() => { Console.WriteLine($"shown {Bounds.Width}x{Bounds.Height}, button {button.Bounds.Width:0}x{button.Bounds.Height:0}"); Close(); }, TimeSpan.FromMilliseconds(stays));
    }
}

internal static class Program
{
    [STAThread]
    public static int Main(string[] args) => AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);
}
