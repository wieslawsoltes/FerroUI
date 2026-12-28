using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using System.Runtime;
using System.Runtime.CompilerServices;
using System.Threading;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Selection;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Themes.Fluent;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Tests;

/// <summary>An assembly that is loaded does nothing: the library asks for what it needs of it at its first use, wherever that is.</summary>
internal static partial class Program
{
    /// <summary>The classes of an application whose first use is the first use of FerroUI. One has the name of a class of this package.</summary>
    private static class First
    {
        public sealed class Button : Border
        {
            public int Measured;

            protected override Size MeasureOverride(Size availableSize)
            {
                Measured++;
                return new Size(30, 20);
            }
        }

        public sealed class Sign : Control
        {
            public static readonly StyledProperty<GridLength> RoomProperty = AvaloniaProperty.Register<Sign, GridLength>("Room", new GridLength(3, GridUnitType.Star));
            public static readonly RoutedEvent<RoutedEventArgs> SeenEvent = RoutedEvent.Register<Sign, RoutedEventArgs>("Seen", RoutingStrategies.Bubble);

            static Sign() => AffectsMeasure<Sign>(RoomProperty, TagProperty);
        }

        public sealed class Row : Panel
        {
            public static readonly StyledProperty<double> GapProperty = AvaloniaProperty.Register<Row, double>("Gap", 4);

            static Row() => AffectsMeasure<Row>(GapProperty);
        }

        /// <summary>The other ways to begin, each without the class most programs use first: what an assembly gives the one below it has to be there all the same.</summary>
        public static readonly Dictionary<string, Action> Entries = new()
        {
            // The lowest assembly alone, which has no elements: they come later, to a library that has begun.
            ["library"] = static () =>
            {
                Assert(!FerroNative.IsUiThread, "the library has no thread yet");
                FerroNative.EnsureUiInitialized();
                FerroNative.EnsureUiInitialized();
                Assert(FerroNative.IsUiThread && FerroNative.CreateByName("Button") != 0, "an object of the library without one of .NET");
            },
            ["platform"] = static () => FerroBackendHost.Initialize(FerroWindowingBackend.Headless),
            ["crates"] = static () => Assert(Crates.FerroWorkspace.CreateNativeObject("Button").IsValid, "an object by its name"),
            ["markup"] = static () =>
            {
                var panel = AvaloniaRuntimeXamlLoader.Parse<StackPanel>("<StackPanel xmlns='https://github.com/avaloniaui'><Button Content='a'/><TextBlock Text='b'/></StackPanel>");
                Assert(panel.Children is [global::Avalonia.Controls.Button { Content: "a" }, TextBlock { Text: "b" }], $"markup gives objects of their classes, {string.Join(", ", panel.Children)}");
            },
            ["theme"] = static () =>
            {
                bool isFound = new FluentTheme().TryGetResource("DefaultTextBoxContextFlyout", null, out var flyout);
                Assert(isFound && flyout is MenuFlyout, $"a flyout of a theme is one of .NET, {isFound}, {flyout ?? "null"}");
            },
            ["dispatcher"] = static () =>
            {
                int ran = 0;
                var dispatcher = Dispatcher.UIThread;
                var other = new Thread(() => { if (!Dispatcher.UIThread.CheckAccess() && Dispatcher.UIThread == dispatcher) Dispatcher.UIThread.Post(() => ran++); });
                other.Start();
                other.Join();
                dispatcher.RunJobs();
                Assert(ran == 1 && dispatcher.CheckAccess(), $"the job of another thread runs before there is an element, {ran}");
            },
            ["builder"] = static () =>
            {
                AppBuilder.Configure<Application>().UseHeadless(new AvaloniaHeadlessPlatformOptions()).SetupWithoutStarting();
                Assert(Application.Current != null && Dispatcher.UIThread.CheckAccess(), "an application before its first element");
            },
            // .NET gets the class with the property after the first who listens to all of them.
            ["listener"] = static () =>
            {
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.VelloCpu, FerroThemeKind.Fluent);
                var heard = new List<string>();
                var panel = new StackPanel();
                panel.PropertyChanged += (_, e) => { if (e.Property.Name == "Foreground") heard.Add($"{e.OldValue}-{e.NewValue} {e.Priority}"); };
                new Window { Content = panel }.Show();
                Assert(heard is ["Black-Black Inherited"], $"who listens hears what the theme gives, {string.Join(", ", heard)}");
            },
            ["trees"] = static () =>
            {
                FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.VelloCpu, FerroThemeKind.Fluent);
                var differs = GivenAtRandom.Differs();
                Assert(differs is null, $"the first trees of a program hear the same, {differs}");
            },
            // The arguments of these events are of the assembly with the controls.
            ["event"] = static () =>
            {
                int heard = 0;
                using var handler = TextBox.TextChangedEvent.AddClassHandler<TextBox>((_, e) => heard += e is TextChangedEventArgs ? 1 : 100);
                var box = new TextBox { Text = "first" };
                Dispatcher.UIThread.RunJobs();
                Assert(heard == 1, $"the handler of a class hears an event of a control, {heard}");
            },
            ["spin"] = static () =>
            {
                Spinner? sender = null;
                using var handler = Spinner.SpinEvent.AddClassHandler<Spinner>((one, e) => sender = e.Direction == SpinDirection.Increase ? one : null);
                var spinner = new ButtonSpinner();
                spinner.RaiseEvent(new SpinEventArgs(Spinner.SpinEvent, SpinDirection.Increase));
                Assert(sender == spinner, "the handler of a class hears an event with arguments of the controls");
            },
            ["definition"] = static () => Assert(new ColumnDefinition(new GridLength(3, GridUnitType.Star)).Width == new GridLength(3, GridUnitType.Star), "a column before there is a grid"),
            ["flyout"] = static () => Assert(new MenuFlyout { Items = { new MenuItem { Header = "one" } } }.Items.Count == 1, "a flyout before there is a control"),
            ["text"] = static () => Assert(new Run("one") { FontSize = 20 }.FontSize == 20, "a run before there is a text"),
            ["menu"] = static () => Assert(new NativeMenu { Items = { new NativeMenuItem("one") } }.Items.Count == 1, "a menu of the system before there is a window"),
            ["selection"] = static () =>
            {
                var model = new SelectionModel<string> { Source = new[] { "a", "b" } };
                model.Select(1);
                Assert(model.SelectedItem == "b", $"a selection before there is a list, {model.SelectedItem}");
            },
            ["brush"] = static () => Assert(new SolidColorBrush(Colors.Red) { Opacity = 0.5 }.Opacity == 0.5, "a brush before there is a control"),
        };
    }

    /// <summary>An object of a class of a plug-in: it derives from a control, and its assembly comes when the program has long begun.</summary>
    private static void UsePlugIn(string name)
    {
        var type = AssemblyBuilder.DefineDynamicAssembly(new AssemblyName(name), AssemblyBuilderAccess.Run).DefineDynamicModule(name).DefineType(name + ".Dial", TypeAttributes.Public, typeof(Button));
        var measure = type.DefineMethod("MeasureOverride", MethodAttributes.Family | MethodAttributes.Virtual | MethodAttributes.HideBySig, typeof(Size), [typeof(Size)]).GetILGenerator();
        measure.Emit(OpCodes.Ldc_R8, 33.0);
        measure.Emit(OpCodes.Ldc_R8, 21.0);
        measure.Emit(OpCodes.Newobj, typeof(Size).GetConstructor([typeof(double), typeof(double)])!);
        measure.Emit(OpCodes.Ret);
        var dial = (Button)Activator.CreateInstance(type.CreateType())!;
        dial.Measure(new Size(100, 100));
        Assert(dial.DesiredSize == new Size(33, 21), $"the override of a plug-in is called, {dial.DesiredSize}");
        Assert(FerroClasses.ClassOf(FerroClasses.Of(dial.GetType())) == dial.GetType() && FerroClasses.Of(dial.GetType()) != FerroClasses.Of(typeof(Button)), "its class is known by its own");
    }

    /// <summary>What a process does whose first use of FerroUI this is: with other threads that come to it at the same moment, with the classes of an application or of a plug-in before any
    /// other, with the platform of tests, which uses the base assembly before there is a window, or with one of the entries above.</summary>
    private static int FirstUse(string how)
    {
        if (InApplication.TryGetValue(how, out var test))
        {
            AppBuilder.Configure<Application>().UseHeadless(new AvaloniaHeadlessPlatformOptions()).SetupWithoutStarting();
            test();
            return 0;
        }
        Type[] own = [typeof(First.Button), typeof(First.Sign), typeof(First.Row)];
        var failed = new List<Exception>();
        Thread[] others = [];
        if (how == "own")
        {
            foreach (var type in own) RuntimeHelpers.RunClassConstructor(type.TypeHandle);
            Assert(FerroClasses.Of(typeof(First.Button)) != 0, "a class of an application is known");
        }
        else if (how == "plug-in") UsePlugIn("First");
        else if (how == "headless")
        {
            int posted = 0;
            Dispatcher.UIThread.Post(() => posted++);
            AppBuilder.Configure<Application>().UseHeadless(new AvaloniaHeadlessPlatformOptions()).SetupWithoutStarting();
            Dispatcher.UIThread.RunJobs();
            var window = new Window { Width = 200, Height = 100, Content = new First.Button() };
            window.Show();
            Dispatcher.UIThread.RunJobs();
            Assert(posted == 1 && window.Content is First.Button { Measured: > 0 }, $"what was posted before the platform is done, {posted}, and a window has its content");
            window.Close();
        }
        else if (!First.Entries.TryGetValue(how, out var entry))
        {
            var barrier = new Barrier(9);
            others = [.. Enumerable.Range(0, 8).Select(i => new Thread(() =>
            {
                try
                {
                    barrier.SignalAndWait();
                    if (i % 4 == 3) Assert(FerroNative.IsAvailable && !FerroNative.IsUiThread, "the library is there, and this is not its thread");
                    else RuntimeHelpers.RunClassConstructor(own[i % 4].TypeHandle);
                }
                catch (Exception e) { lock (failed) failed.Add(e); }
            }))];
            foreach (var one in others) one.Start();
            barrier.SignalAndWait();
        }
        else entry();
        // This thread is the one that makes the first object, but for an entry that has made one.
        var button = new First.Button();
        foreach (var one in others) one.Join();
        Assert(failed.Count == 0, string.Join("; ", failed));
        button.Measure(new Size(100, 100));
        Assert(button.Measured == 1 && button.DesiredSize == new Size(30, 20), $"the override of an application is called, {button.Measured} times, {button.DesiredSize}");
        unsafe
        {
            Assert(FerroClasses.Of(typeof(Button)) == (nint)FerroImports.Type(FerroIds.Types.Button), "a class of this package is the one of FerroUI");
            Assert(FerroClasses.Of(typeof(First.Button)) != FerroClasses.Of(typeof(Button)), "and that of an application with its name is another one");
        }
        Assert(FerroClasses.ClassOf(FerroClasses.Of(typeof(First.Row))) == typeof(First.Row), "each class of an application is known by its own");

        // What only the assembly with the controls has: the values of a type of it, the arguments of its events and the objects of its classes FerroUI makes.
        var sign = new First.Sign();
        Assert(sign.GetValue(First.Sign.RoomProperty) == new GridLength(3, GridUnitType.Star), "a length of a grid has its default");
        sign.Measure(new Size(100, 100));
        sign.SetValue(First.Sign.RoomProperty, new GridLength(40));
        Assert(sign.GetValue(First.Sign.RoomProperty) == new GridLength(40) && !sign.IsMeasureValid, "and its value, which makes the measure invalid");
        var grid = new Grid { ColumnDefinitions = [new ColumnDefinition(new GridLength(40)), new ColumnDefinition(new GridLength(1, GridUnitType.Star))], Children = { button, sign } };
        Grid.SetColumn(sign, 1);
        grid.Measure(new Size(200, 50));
        grid.Arrange(new Rect(0, 0, 200, 50));
        Assert(button.Bounds.Width == 40 && sign.Bounds.X == 40, $"a grid has the lengths, {button.Bounds}, {sign.Bounds}");
        int seen = 0, changed = 0;
        grid.AddHandler(First.Sign.SeenEvent, (_, _) => seen++);
        sign.RaiseEvent(new RoutedEventArgs(First.Sign.SeenEvent));
        var box = new TextBox();
        box.TextChanged += (_, e) => changed += e.RoutedEvent == TextBox.TextChangedEvent ? 1 : 100;
        box.Text = "typed";
        Dispatcher.UIThread.RunJobs();
        Assert(seen == 1 && changed == 1, $"events come, {seen} and {changed}");
        Assert(Dispatcher.UIThread.CheckAccess(), "the dispatcher has the thread of FerroUI");
        UsePlugIn("Late");
        return 0;
    }

    /// <summary>What is asked of an application on the platform of tests, as the official packages were, and not of what the other tests here begin with.</summary>
    private static readonly Dictionary<string, Action> InApplication = new()
    {
        ["fresh"] = TestFresh,
        ["dialog"] = TestAboutDialog,
        // FerroUI finds it among the assets of .NET, which nobody has asked for yet: an application is read from its own before anything else.
        ["document"] = static () => Assert(new Card().Content != null, "a class with a document before there is another asset"),
    };

    // The race is another one in each process.
    private static void TestFirstUse() => TestInProcesses(["own", "plug-in", "headless", "document", .. First.Entries.Keys, .. Enumerable.Repeat("together", 12)]);

    private static void TestInProcesses(params string[] all)
    {
        var failed = new List<string>();
        foreach (string how in all)
        {
            string program = Environment.ProcessPath!;
            var start = new ProcessStartInfo(program) { RedirectStandardError = true, RedirectStandardOutput = true, Environment = { ["FIRST"] = how } };
            if (System.IO.Path.GetFileNameWithoutExtension(program) == "dotnet") start.ArgumentList.Add(typeof(Program).Assembly.Location);
            using var process = Process.Start(start)!;
            var output = process.StandardOutput.ReadToEndAsync();
            string error = process.StandardError.ReadToEnd();
            bool isDone = process.WaitForExit(30_000);
            if (!isDone) process.Kill();
            if (!isDone || process.ExitCode != 0) failed.Add($"{how}: {(isDone ? process.ExitCode : "it does not end")}, {error}{output.Result}");
        }
        Assert(failed.Count == 0, string.Join("\n", failed));
    }

    /// <summary>The methods .NET compiles until the assemblies a program refers to have begun, at every start: all that are compiled so far. They begin when a method that names them is
    /// compiled, not when it runs, so that a difference of two numbers would miss them.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static long CompiledBeforeAProgram()
    {
        RuntimeHelpers.RunModuleConstructor(typeof(Control).Module.ModuleHandle);
        RuntimeHelpers.RunModuleConstructor(typeof(AvaloniaObject).Module.ModuleHandle);
        return JitInfo.GetCompiledMethodCount();
    }
}
