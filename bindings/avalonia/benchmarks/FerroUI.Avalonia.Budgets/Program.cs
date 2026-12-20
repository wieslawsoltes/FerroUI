using System;
using System.IO;
using System.Linq;
using Avalonia;
using Avalonia.Headless;
using Avalonia.Themes.Fluent;
using FerroUI.Avalonia.Budgets;

// budgets [--write] [--detail] | lives | micro [--seconds N] [--write]     all take --only <part of a name>
string? Option(string name) => Array.IndexOf(args, name) is >= 0 and var at && at + 1 < args.Length ? args[at + 1] : null;
bool Has(string name) => args.Contains(name);
string folder = Option("--files") ?? AppContext.BaseDirectory;

AppBuilder.Configure<App>().UseHeadless(new AvaloniaHeadlessPlatformOptions()).SetupWithoutStarting();
return (args.Length > 0 ? args[0] : "") switch
{
    "budgets" => BudgetTests.Check(Path.Combine(folder, "budgets.json"), Option("--only"), Has("--write"), Has("--detail")),
    "lives" => Lives.Check(Option("--only")),
    "micro" => Times.Measure(Path.Combine(folder, "micro.json"), Option("--only"), double.Parse(Option("--seconds") ?? "15", System.Globalization.CultureInfo.InvariantCulture), Has("--write")),
    _ => Help(),
};

static int Help()
{
    Console.WriteLine("budgets [--write] [--detail] | lives | micro [--seconds N] [--write], each with --only <part of a name> and --files <folder of the known numbers>");
    return 2;
}

internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());
}
