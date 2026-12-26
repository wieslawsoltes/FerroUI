using System;
using System.IO;
using System.Linq;
using Avalonia;
using Avalonia.Headless;
using Avalonia.Themes.Fluent;
using FerroUI.Avalonia.Budgets;

// budgets [--write] [--detail] | lives | micro [--seconds N] [--write] [--size N] | sample <file> [--size N] | compare <ours> <official> <counts> | start <file> [--drawn [--inter]] | parts [--drawn [--inter]] | report <files> | compiled <folder> | types     all take --only <part of a name>
#if HEARS
using var heard = args is ["compiled", ..] ? new Compiled() : null;
using var loaded = args is ["types", ..] ? new Loaded() : null;
#endif
string? Option(string name) => Array.IndexOf(args, name) is >= 0 and var at && at + 1 < args.Length ? args[at + 1] : null;
bool Has(string name) => args.Contains(name);
if (Option("--size") is { } size) Times.Size = int.Parse(size);
string folder = Option("--files") ?? AppContext.BaseDirectory;

long main = System.Diagnostics.Stopwatch.GetTimestamp();
if (args is ["report", .. var files]) return Start.Report(files);
var builder = AppBuilder.Configure<App>();
bool isDrawn = false;
#if !OFFICIAL
isDrawn = Has("--drawn");
if (isDrawn) builder = builder.UseSkia();
#endif
// Texts are of one font everywhere; a start says itself whether it has the one of the system.
if (!isDrawn || Has("--inter")) builder = builder.WithInterFont();
builder.UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = !isDrawn }).SetupWithoutStarting();
return (args.Length > 0 ? args[0] : "") switch
{
#if !OFFICIAL
    "budgets" => BudgetTests.Check(Path.Combine(folder, "budgets.json"), Option("--only"), Has("--write"), Has("--detail"), Option("--counts")),
    "lives" => Lives.Check(Option("--only")),
    "micro" => Times.Measure(Path.Combine(folder, "micro.json"), Option("--only"), Seconds(15), Has("--write")),
#endif
#if HEARS
    "compiled" => heard!.Write(args[1], () => Start.Show(isDrawn)),
    "types" => loaded!.Report(() => Start.Show(isDrawn)),
#endif
    "start" => Start.Once(args[1], main, isDrawn),
    "parts" => Start.Parts(isDrawn),
    "sample" => Times.AddSamples(args[1], Option("--only"), Seconds(20)),
    "compare" => Times.Compare(args[1], args[2], args[3]),
    "threads" => Threads.Ask(),
    _ => Help(),
};

double Seconds(double usual) => Option("--seconds") is { } given ? double.Parse(given, System.Globalization.CultureInfo.InvariantCulture) : usual;

static int Help()
{
    Console.WriteLine("budgets [--write] [--detail] | lives | micro [--seconds N] [--write], each with --only <part of a name> and --files <folder of the known numbers>");
    return 2;
}

internal sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());
}
