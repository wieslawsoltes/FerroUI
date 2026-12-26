using System;
using Avalonia;
using Avalonia.Headless;
using Avalonia.Themes.Fluent;
using FerroUI.Avalonia.Budgets;

// compiled <folder> | types: what .NET compiles and loads until the first window of ../Program.cs start was shown. It is heard from the first line on.
using var compiled = args is ["compiled", _] ? new Compiled() : null;
using var loaded = args is ["types"] ? new Loaded() : null;
if (compiled is null && loaded is null)
{
    Console.WriteLine("compiled <folder> | types");
    return 2;
}
AppBuilder.Configure<App>().WithInterFont().UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = true }).SetupWithoutStarting();
return compiled?.Write(args[1], static () => Start.Show(false)) ?? loaded!.Report(static () => Start.Show(false));

internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());
}
