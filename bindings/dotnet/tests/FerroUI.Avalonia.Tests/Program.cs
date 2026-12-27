using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Windows.Input;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Logging;
using Avalonia.Markup.Xaml;
using Avalonia.Markup.Xaml.MarkupExtensions;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Immutable;
using Avalonia.Platform;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.Themes.Fluent;
using Avalonia.Themes.Simple;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Crates;
using FerroUI.Avalonia.Interop;
using FerroUI.Avalonia.Themes;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    private static int _passed;
    private static int _failed;

    private static int Main()
    {
        if (Environment.GetEnvironmentVariable("FIRST") is { } first) return FirstUse(first);
        // The first of all: the tests themselves use a part of it.
        long compiled = CompiledBeforeAProgram();
        Console.WriteLine($"FerroUI.DotNet Integration & Runtime Test Suite (.NET {Environment.Version})");
        Console.WriteLine("========================================================================");

        Run("00. What .NET Compiles before a Program Begins", () => Assert(compiled <= 4, $"{compiled} methods are compiled before a program begins, two of them its own"));
        Run("01. Native C ABI & Capabilities", TestNativeCapabilities);
        Run("02. Shared-Memory Signal Table (Zero-P/Invoke Writes)", TestSharedSignals);
        Run("03. Shared-Memory Command Ring Batching", TestSharedRing);
        Run("04. Shared-Memory Frame Commit Buffer", TestSharedFrameBuffer);
        Run("05. Single-Trampoline FerroDispatcher Events", TestSingleDispatcher);
        Run("06. Avalonia Primitives, Colors & Brushes", TestPrimitivesAndBrushes);
        Run("07. AvaloniaProperty Precedence, Inheritance & Coercion", TestPropertySystem);
        Run("08. Data Binding, INotifyPropertyChanged, TwoWay & MultiBinding", TestDataBinding);
        Run("09. ResourceDictionary, ThemeDictionaries & Light/Dark", TestResourcesAndThemes);
        Run("10. Controls, Panels, Grid, Classes & Native Handle Sync", TestControlsAndLayout);
        Run("11. Custom Foreign Control (MeasureOverride/ArrangeOverride/Render)", TestForeignControl);
        Run("12. AvaloniaRuntimeXamlLoader (Bindings, Attached Props, Styles)", TestXamlLoader);
        Run("13. Headless AppBuilder + Zero-Copy Shared-Memory Frame Capture", TestHeadlessCaptureAndInput);
        Run("14. All Windowing, Rendering Backends & All 5 FerroUI Themes", TestBackendsAndThemes);
        Run("15. All FerroUI Workspace Crates & Batch/Dynamic Creation", TestAllCrates);
        Run("16. Authentic Defaults, Property Inheritance & Null Brush Clearing", TestAuthenticDefaultsAndInheritance);
        Run("17. Visual Tree Lifecycle, Panel Move/Insert/Clear & Single LoadedEvent", TestVisualTreeAndPanelOps);
        Run("18. Transforms, LinearGradient, BoxShadow, StreamGeometry & Bitmap", TestMediaTransformsAndBitmaps);
        Run("19. Virtualizing ItemsControl, Container Recycling & ScrollViewer", TestVirtualizingItemsControl);
        Run("20. TextBlock Inlines, Run, TextElement & MultiBinding Live INPC", TestInlinesAndMultiBindingInpc);
        Run("21. Round 3: BatchRelease, Focus, Popup, Themes, Crates, EventRoute & XAML Inlines", TestRound3Regressions);
        Run("22. Round 4: Zero-Override Inheritance, Ring Opcodes 33-34 & Control Parity", TestRound4Regressions);
        Run("23. Frames: Sizes, Fonts, Gradients, Nested Templates & List Positions", TestFramesShowWhatIsDescribed);
        Run("24. Input: Pointers, Keys, Focus, Overrides, Key Bindings & Two-Way Values", TestInputReachesElements);
        Run("25. Popups: Flyouts, Drop-Downs, Menus, Tool Tips & Attachment", TestPopupsOpen);
        Run("26. Services: Clipboard, Files, Pickers & Drag and Drop", TestPlatformServices);
        Run("27. Converters of the Styles", TestConverters);
        Run("28. Layers over the Content, and Popups Below the Window", TestLayers);
        Run("29. Spans, and Columns of One Width", TestSpans);
        Run("30. Threads: Awaits, Yields, Limits, Loops & Unhandled Exceptions", TestThreading);
        Run("31. Notifications & Selections in One Batch", TestNotifications);
        Run("32. Events of Controls: Texts, Expanders & Panes, and Stopping Them", TestEventsOfControls);
        Run("33. Values a Property Refuses, Set, Bound & Styled", TestRefusedValues);
        Run("34. Carousels of Controls with Every Transition", TestCarousels);
        Run("35. One Queue of Jobs, Loops, Exceptions & the Lifetime of an Application", TestOneQueue);
        Run("36. What .NET Builds for FerroUI Lives While It Is Shown", TestBuiltPartsLive);
        Run("37. Many Children Take Their Share of the Time, No More", TestManyChildren);
        Run("38. Elements That Left the Tree Do Not Wait for Long", TestElementsThatLeft);
        Run("39. Bindings From One Element to Another", TestBindingsBetweenElements);
        Run("40. Elements With Bindings Are Gone After One Collection", TestBoundElementsAreGone);
        Run("40. Values Written Without a Call: Effects, Listeners & Refusals", TestQuietWrites);
        Run("41. Texts Nobody Has Are Released Without Another One", TestTextsAreReleased);
        Run("42. Texts Added to the Inlines of a Block", TestTextOfInlines);
        Run("43. Selecting One of Many Items Costs No More Than One of Few", TestSelectingOfMany);
        Run("44. Transforms, Geometries, Drawings & Events Are FerroUI's Too", TestMediaInFerro);
        Run("45. What Is at a Place: Points, Shapes, Filters & the Source of a Window", TestWhatIsAtAPlace);
        Run("46. Styles: Order, Shared Values, Classes, Current Values & Objects", TestStyles);
        Run("47. Styles That Fail, Change or Are Made Anew", TestStylesThatChange);
        Run("48. Gestures, Requests to Show an Element, Fonts & Parts of FerroUI's Objects", TestGesturesAndFonts);
        Run("49. Animations, with the Animators & Easings of an Application", TestAnimations);
        Run("50. A Child Is One Value on Both Sides", TestAChildIsOneValue);
        Run("51. Resources: Keys, Variants, Owners & What Follows Them", TestResources);
        Run("53. Inherited Values Are Those of the Parents, or the Default of the Class", TestInheritedValues);
        Run("54. Who Gives a Value Is the Same on Both Sides", TestWhoGivesAValue);
        Run("55. What Is Shown Stays Without Holders", TestShownStaysWithoutHolders);
        Run("56. Lengths, Weights, Points and States Are One Value on Both Sides", TestSmallValues);
        Run("57. Keys, Gestures, Their Names & Points", TestKeysAndPoints);
        Run("58. OpenGL Functions & Control", TestOpenGl);
        Run("59. Members FerroUI Asks, and the Points of a Move", TestAskedMembersAndPoints);
        Run("60. Key Bindings Before the Key, Handlers That Go, and a Captured Pointer", TestKeyBindingsAndCaptures);
        Run("61. Pointers and the Focus Are FerroUI's", TestPointersAndFocus);
        Run("62. The Devices of the Input", TestInputDevices);
        Run("63. The Clients of Text Controls for the Input Method", TestTextInputClients);
        Run("70. What FerroUI Gave an Element Is Found Beside All Other Values", TestWhatFerroGaveIsFound);
        Run("71. What Properties of an Application Affect", TestWhatPropertiesAffect);
        Run("72. Automation Peers of an Application, and Trees That Change While They Are Read", TestPeersAndWalks);
        Run("73. The Color Picker: Palettes, Overrides, Events, Converters & XAML", TestColorPicker);
        Run("74. Handlers of a Write See the Same Values in the Same Order", TestHandlersOfWrites);
        Run("75. Direct Properties of FerroUI Are Told to Those Who Hear Them", TestHeardDirectProperties);
        Run("76. The Page of the Previewer Between Two Connections", TestPreviewer);
        Run("77. The Walks Through the Trees Are Those Over the Lists of the Children", TestWalksWhileTheTreeChanges);
        Run("78. An Exception Below a Call, and What FerroUI Refuses", TestExceptionsBelowCalls);
        Run("79. The Containers of Items Show Their Items, and Are Told to Those Who Hear Them", TestContainersOfItems);
        Run("80. Another Data Context Changes the Items and the Selection at Once", TestSelectionAcrossDataContexts);
        Run("81. Items That Are Marked as Selected", TestMarkedItems);
        Run("82. Events Are Told from Their First Handler On", TestEventsFromTheirFirstHandler);
        Run("83. A Measure That Holds Is None", TestAMeasureThatHolds);
        Run("84. Text That Is Shaped Has Its Glyphs", TestShapedText);
        Run("85. A Line Is Cut as the Application Says", TestShortenedLines);
        Run("86. What a Drawing Names Waits with It", TestDrawingsWait);
        Run("87. What an Operation of an Application Draws", TestOperations);
        Run("88. Members With Values That an Application Overrides", TestMembersWithValues);
        Run("89. Handles of Native Controls That an Application Makes", TestHandlesOfNativeControls);
        Run("90. Members That Take an Event", TestMembersWithEvents);
        Run("91. Members That Take Texts, Elements and Changes", TestMembersWithElements);
        Run("92. Sources of Commands Ask Them Again", TestCommandSources);
        Run("93. Dates of Calendars and Their Pickers", TestDatesOfCalendars);
        Run("94. A Function of the Application Places a Popup", TestPlacementByApplication);
        Run("95. Cursors by Their Names, Numbers and Pictures", TestCursors);
        Run("96. Values Whose Object Is FerroUI's", TestValuesFerroOwns);
        Run("97. What Classes Say as Long as Nothing Is Set, and Classes That Are Bound", TestAnswersOfClasses);
        Run("98. A Cache of Shaped Runs, and Glyphs That Are Released", TestCacheOfRuns);
        Run("99. What Gives an Element Its Values", TestFramesOfValues);
        Run("100. Members That Did Nothing Before", TestMembersThatAnswer);
        Run("101. The Outline of a Glyph Is a Geometry", TestOutlines);
        Run("102. The Typefaces of the Platform", TestPlatformTypefaces);
        Run("103. Access Keys Come to an Override", TestAccessKeys);
        Run("104. Documents Without a Compiled Form", TestDocuments);
        Run("105. A Class Measures and Places Itself", TestLayoutCores);
        Run("106. A Class Steers the Focus", TestTabStops);
        Run("107. Visuals of the Composition Are FerroUI's", TestVisualsOfComposition);
        Run("108. Lists and Animations of the Composition", TestListsOfComposition);
        Run("109. A Paragraph of a Class, and a Line It Spreads", TestParagraphsOfClasses);
        Run("110. Collections of Fonts of an Application", TestCollectionsOfClasses);
        Run("111. A Class Makes and Draws the Layout of Its Text", TestLayoutsOfTexts);
        Run("112. Handlers and Gradients of the Composition", TestHandlersOfComposition);
        Run("113. Key Gestures and Settings of an Application", TestSettingsOfAnApplication);
        Run("114. The Platform of an Application Is Told and Asked", TestPlatformOfAnApplication);
        Run("115. FerroUI Shows and Hides What an Application Has a Class For", TestShownByFerro);
        Run("116. Handlers of the Input of Menus", TestHandlersOfMenus);
        Run("117. What a Property Refuses, and What It Does with a Value", TestValuesOfProperties);
        Run("118. Templates of a Style for What FerroUI Made", TestTemplatesForFerro);
        Run("119. Dates and Times", TestDatesAndTimes);
        Run("120. Callbacks for a Window of Windows", TestCallbacksOfWindows);
        Run("121. The Arguments of an Event Go with Its Route", TestRoutesThatEnd);
        Run("122. What Is Above an Element or a Row", TestAncestors);
        Run("123. A Panel of an Application Hears Its Children", TestChildrenAreHeard);
        Run("124. The Platform of an Application Says Where Its Window Is", TestPlaceOfAnApplication);
        Run("125. The Pages an Application Gives a Page", TestPagesOfAPage);
        Run("126. Events of the Parts of a Picker and a Calendar", TestEventsOfParts);
        Run("127. Members a Class Has Through an Interface Only", TestMembersOfInterfaces);
        Run("128. FerroUI Routes the Events of an Application", TestRoutesOfAnApplication);
        Run("129. Direct Properties FerroUI Gives Their Values", TestDirectPropertiesOfFerro);
        Run("130. A Display and Contexts of EGL", TestEgl);
        Run("131. The Mask of a Text Box, and the Old Name of a Property", TestMaskOfABox);
        Run("132. What an Application Observes", TestWhatIsObserved);
        Run("133. The Events of a Drop-Down, a Menu and a Tree", TestEventsOfDropDowns);
        Run("134. What a Theme Gives Is Told Once, and Made When It Is Read", TestThemesAreHeard);
        Run("135. The View Models of the File Dialog", TestDialogModels);
        Run("136. An Image of an Application Draws Itself", TestImagesOfAnApplication);
        Run("137. A Timer of an Application Runs a Render Loop", TestLoopsOfTimers);
        Run("138. The Platform of a Window Makes Its Popups", TestPopupsOfAPlatform);
        Run("139. Who Listens to a Property Is Told After FerroUI Did What It Does", TestHeardAfterFerro);
        Run("140. The Focus, the Selection and a Press That Is Held", TestFocusAndSelection);
        Run("141. A Run of Glyphs That Is Only Described", TestDescribedGlyphs);
        Run("142. What Paints With a Brush Shows What It Becomes", TestBrushesAreSeen);
        Run("143. The Selection of a Tree Whose Items Go", TestSelectionOfATree);
        Run("144. A Command That Is Not There, a Converter of Dates and a Text That Is None", TestWhatIsNotThere);
        Run("145. The Errors of a Control Are Shown Below It", TestErrorsShown);
        Run("146. The Content of a Tab Has the Data Context of the Tab", TestDataOfTabs);
        Run("151. The First Use of FerroUI, from Several Threads and by an Application", TestFirstUse);
        Run("148. What the Properties of a New Object of Each Class Are", static () => TestInProcesses("fresh"));
        Run("149. What a Finalizer Brings Back Keeps Its Handle", TestWhatAFinalizerBringsBack);
        Run("150. Nobody Follows a Source Whose Values Are Hidden", TestHiddenSourcesRest);
        Run("151. Who Hears a Weak Event", TestWhoHearsAWeakEvent);
        Run("152. What Was Made Ahead on a Way Down Follows the Tree", TestMadeAheadFollowsTheTree);
        Run("153. Values at a Priority Come and Go in Any Order", TestValuesAtAPriorityComeAndGo);
        Run("154. The Items a Theme Gives Are Those of FerroUI", TestItemsOfATheme);
        Run("157. None Hides What a Theme Gives", static () => Assert(GivenNone.Say() == GivenNone.Expected, $"The buttons say {GivenNone.Say()}"));
        Run("158. A Handler Gives Another Value While Those Below Are Told", static () => Assert(GivenWhileTold.Say() == GivenWhileTold.Expected, $"They hear {GivenWhileTold.Say()}"));
        Run("159. What the Elements of Many Trees Hear", static () => { var differs = GivenAtRandom.Differs(); Assert(differs is null, $"In the tree {differs}"); });
        Run("160. A Style Ends a Current Value", static () => Assert(GivenThenStyled.Say() == GivenThenStyled.Expected, $"The elements say {GivenThenStyled.Say()}"));
        Run("161. What .NET Computes in Place of a Call Is What the Library Gives", TestComputed);
        Run("162. Elements Are Measured in the Order in Which They Changed", static () => Assert(GivenHeights.Say() == GivenHeights.Expected, $"The panels say {GivenHeights.Say()}"));
        Run("163. Values Nobody Hears", static () =>
        {
            GivenUnheard.Drawn = OfFerro;
            var differs = GivenUnheard.Differs();
            Assert(differs is null, $"In the steps {differs}");
            Assert(GivenUnheard.SayCases() == GivenUnheard.ExpectedCases, $"The elements say {GivenUnheard.SayCases()}");
        });
        Run("164. A Value an Element Has from Above Already", TestSameAsAbove);
        Run("165. The Data Context Reaches What FerroUI Shows", static () =>
        {
            Assert(GivenData.Say() == GivenData.Expected, $"The elements say {GivenData.Say()}");
            TestDataOfATemplate();
        });
        Run("166. What a Class Gives over the Value of an Application", static () =>
        {
            Assert(GivenOver.ByItem() == GivenOver.ExpectedByItem, $"The item says {GivenOver.ByItem()}");
            Assert(GivenOver.ByButton() == GivenOver.ExpectedByButton, $"The button says {GivenOver.ByButton()}");
        });
        Run("167. A Culture That Is Set in the Middle of a Job", TestCulture);
        Run("168. An Equal Data Context Is No Update", static () => Assert(GivenEqual.Say() == GivenEqual.Expected, $"The elements say {GivenEqual.Say()}"));
        Run("169. What Is in an Item When the List Gets a Data Context", static () => Assert(GivenAboveItems.Say() == GivenAboveItems.Expected, $"The elements say {GivenAboveItems.Say()}"));
        Run("170. The Pixels of a Bitmap Belong to One Thread at a Time", TestPixelsOfOneThread);
        Run("171. The First Values of a Brush Are Seen by Who Paints With It Later", TestFirstValuesAreSeen);
        Run("172. What a Brush of a Drawing or an Element Draws", TestContentOfABrush);
        Run("173. What a Job Finds That Follows at Once", TestWhatAJobFinds);
        Run("174. The Known Colors", TestKnownColors);
        Run("175. What an Object Owns Is Given Back Once, on Any Thread", TestOwnedOnce);
        Run("176. The Collector Knows the Pixels of Bitmaps", TestPixelsAreTold);
        Run("177. The Dialog about the Package", static () => TestInProcesses("dialog"));
        Run("178. The Variants of a Theme Are Told", static () => Assert(GivenVariants.Say() == GivenVariants.Expected, $"The elements say {GivenVariants.Say()}"));
        Run("179. What a Control Has by Another Property Stays", static () => Assert(GivenKept.Say() == GivenKept.Expected, $"The controls say {GivenKept.Say()}"));
        Run("180. A Comparison That Moves Other Values", TestAComparisonMovesOtherValues);
        Run("181. A Part of a Template Tells What It Inherits", static () => Assert(GivenParts.Say() == GivenParts.Expected, $"The part says {GivenParts.Say()}"));
        Run("182. What Nobody Has Goes While More Is Made", TestNewestGo);
        Run("183. A Transition Goes on With Frames Played by Hand", static () => Assert(GivenFrames.Say() is var said && said == GivenFrames.Expected, $"The frames say {said}"));

        Console.WriteLine("========================================================================");
        Console.WriteLine($"RESULT: {_passed} passed, {_failed} failed");
        return _failed == 0 ? 0 : 1;
    }

    /// <summary>The tests to run, by the start of their names (<c>ONLY=31,37</c>); all without it.</summary>
    private static readonly string[]? s_only = Environment.GetEnvironmentVariable("ONLY")?.Split(',');

    /// <summary>What is logged as a warning or worse while a test runs, by FerroUI on any thread or by .NET: a test that fails prints it.</summary>
    private sealed class Logged : ILogSink
    {
        public readonly List<string> Lines = [];
        public bool IsEnabled(LogEventLevel level, string area) => level >= LogEventLevel.Warning;
        public void Log(LogEventLevel level, string area, object? source, string messageTemplate) => Log(level, area, source, messageTemplate, []);
        public void Log(LogEventLevel level, string area, object? source, string messageTemplate, params object?[] propertyValues)
        {
            if (!IsEnabled(level, area)) return;
            lock (Lines) if (Lines.Count < 20) Lines.Add($"{level} {area}: {messageTemplate} [{string.Join(", ", propertyValues)}]");
        }
    }
    private static readonly Logged s_logged = new();

    private static void Run(string name, Action test)
    {
        if (s_only != null && !s_only.Any(only => name.StartsWith(only + ".", StringComparison.Ordinal))) return;
        lock (s_logged.Lines) s_logged.Lines.Clear();
        Logger.Sink = s_logged;
        try
        {
            test();
            _passed++;
            Console.WriteLine($"  [PASS] {name}");
        }
        catch (Exception ex)
        {
            _failed++;
            Console.WriteLine($"  [FAIL] {name}: {ex.GetType().Name}: {ex.Message}");
            lock (s_logged.Lines) foreach (string line in s_logged.Lines) Console.WriteLine($"         logged {line}");
            if (Environment.GetEnvironmentVariable("STACK") is not null) Console.WriteLine(ex.ToString());
        }
    }

    private static void TestBoundElementsAreGone()
    {
        const int Count = 1000;
        var (model, shared) = (new BoundModel { Width = 5 }, new Border { Width = 3 });
        [MethodImpl(MethodImplOptions.NoInlining)]
        List<WeakReference> Make()
        {
            var made = new List<WeakReference>(Count * 2);
            for (int i = 0; i < Count; i++)
            {
                var (panel, child) = (new StackPanel { DataContext = model }, new Border());
                panel.Children.Add(child);
                child.Bind(Layoutable.WidthProperty, new Binding(nameof(BoundModel.Width)) { Mode = BindingMode.TwoWay });
                child.Bind(Layoutable.HeightProperty, new Binding("Width") { Source = shared });
                child.Bind(Control.TagProperty, new Binding("Tag") { Source = panel });
                Assert(child is { Width: 5, Height: 3 }, $"The bindings give {child.Width} and {child.Height}");
                made.Add(new WeakReference(panel));
                made.Add(new WeakReference(child));
            }
            return made;
        }
        var all = Make();
        GC.Collect();
        int alive = all.Count(static one => one.IsAlive);
        Assert(alive == 0, $"{alive} of {all.Count} elements live after one collection");
        // The sources live on, and nobody is told any more.
        GC.WaitForPendingFinalizers();
        Dispatcher.UIThread.RunJobs();
        model.Width = 6;
        shared.Width = 4;
        Assert(!model.IsHeard, "Nobody listens to the model");
    }

    private sealed class BoundModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler? PropertyChanged;
        public bool IsHeard => PropertyChanged != null;
        public double Width { get; set { field = value; PropertyChanged?.Invoke(this, new(nameof(Width))); } }
    }

    private static void TestBindingsBetweenElements()
    {
        var (source, target) = (new Border { Width = 10 }, new Border());
        var binding = target.Bind(Layoutable.WidthProperty, new Binding(nameof(Border.Width)) { Source = source });
        Assert(target.Width == 10, $"The first value: {target.Width}");
        source.Width = 20;
        Assert(target.Width == 20, $"The next value: {target.Width}");
        binding.Dispose();
        source.Width = 30;
        Assert(target.Width != 30, "A binding that ended gives nothing");

        target = new Border();
        target.Bind(Layoutable.MarginProperty, new Binding(nameof(Border.Margin)) { Source = source, Mode = BindingMode.TwoWay });
        target.SetCurrentValue(Layoutable.MarginProperty, new Thickness(1, 2, 3, 4));
        Assert(source.Margin == new Thickness(1, 2, 3, 4), $"The way back: {source.Margin}");
        source.Margin = new Thickness(5);
        Assert(target.Margin == new Thickness(5), $"And there again: {target.Margin}");

        // The source is found by the data, and can become another kind of object.
        target = new Border { DataContext = source };
        target.Bind(Layoutable.WidthProperty, new Binding("Width"));
        Assert(target.Width == 30, $"The data is an element: {target.Width}");
        target.DataContext = new { Width = 7.0 };
        Assert(target.Width == 7, $"The data is an object of .NET: {target.Width}");
        target.DataContext = source;
        source.Width = 40;
        Assert(target.Width == 40, $"The data is an element again: {target.Width}");

        // For an update nothing is made but the box its value goes through the expression in, and what any change of the two values makes.
        long Cost(bool isBound)
        {
            var (from, to) = (new Border { Width = 1 }, new Border { Width = 1 });
            if (isBound) to.Bind(Layoutable.WidthProperty, new Binding("Width") { Source = from });
            void Turn(int count) { for (int i = 1; i <= count; i++) { from.Width = i + 1; if (!isBound) to.Width = i + 1; } }
            Turn(50);
            long before = GC.GetAllocatedBytesForCurrentThread();
            Turn(1000);
            return GC.GetAllocatedBytesForCurrentThread() - before;
        }
        long plain = Cost(isBound: false), bound = Cost(isBound: true);
        Assert(bound <= plain + 1000 * 24, $"1000 updates make {bound} bytes, and two values set by hand {plain}");
    }

    private static void Assert(bool condition, string message)
    {
        if (!condition) throw new Exception($"Assertion failed: {message}");
    }

    private static void TestNativeCapabilities()
    {
        Assert(FerroNative.IsAvailable, "libferroui_avalonia must load cleanly");
        // An assembly that was generated for another library: the message has the version and the number of both.
        string said = "";
        try { TableOf(1); }
        catch (InvalidOperationException e) { said = e.Message; }
        Assert(said.Contains($"{FerroBound.Version} (0000000000000001)") && said.Split($"{FerroBound.Version} (").Length == 3, $"The message names both, got \"{said}\"");
        static unsafe void TableOf(ulong fingerprint) => _ = FerroBound.Table(fingerprint);
        FerroBackendHost.Initialize(FerroWindowingBackend.Headless, FerroRenderingBackend.VelloCpu, FerroThemeKind.Fluent);
        var caps = FerroBackendHost.Capabilities;
        Assert(caps.HasFlag(FerroCapabilities.SharedSignals), "SharedSignals capability");
        Assert(caps.HasFlag(FerroCapabilities.SharedRing), "SharedRing capability");
        Assert(caps.HasFlag(FerroCapabilities.SharedFrames), "SharedFrames capability");
        Assert(caps.HasFlag(FerroCapabilities.Headless), "Headless capability");
        Assert(caps.HasFlag(FerroCapabilities.Vello), "Vello capability");
        Assert(caps.HasFlag(FerroCapabilities.ThemeFluent), "Fluent theme capability");
        Assert(FerroBackendHost.RegisteredTypeCount > 100, $"Expected >100 native registered types, got {FerroBackendHost.RegisteredTypeCount}");
    }

    private static unsafe void TestSharedSignals()
    {
        var slider = new Slider { Minimum = 0, Maximum = 100, Value = 10 };
        Assert(slider.FerroHandle != 0, "Slider must have native FerroHandle");
        using var sig = FerroSharedSignals.Bind<double>(slider.FerroHandle, FerroIds.Properties.Value);

        long allocBefore = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 100; i++)
            sig.Write(42.5 + i * 0.1);
        long allocDelta = GC.GetAllocatedBytesForCurrentThread() - allocBefore;
        Assert(allocDelta == 0, $"Shared signal writes must be 0 B alloc, got {allocDelta}");

        long applied = sig.Apply();
        Assert(applied >= 1, $"Expected >=1 signal applied, got {applied}");
        double readBack = FerroNative.Api->GetF64Or(slider.FerroHandle, FerroIds.Properties.Value, -1);
        Assert(Math.Abs(readBack - 52.4) < 0.01, $"Expected native Value ~52.4, got {readBack}");
    }

    /// <summary>What an element draws goes to FerroUI through the ring: many records with one call, those that name an object at once.</summary>
    private static void TestSharedRing()
    {
        var ring = FerroSharedRing.GetOrInit();
        (ulong before, ulong errors) = (ring.AppliedCount, ring.ErrorCount);
        var drawn = new DrawsMuch { Width = 60, Height = 60 };
        var window = new Window { Width = 80, Height = 80, Content = drawn };
        window.Show();
        using (window.CaptureRenderedFrame()) { }
        Assert(drawn.Times > 0, "the element draws nothing");
        ulong applied = ring.AppliedCount - before;
        // Each rectangle, and the transform around it that is pushed and popped.
        Assert(applied >= (ulong)(drawn.Times * DrawsMuch.Count * 3), $"{applied} records are drawn for {drawn.Times} drawings");
        Assert(ring.ErrorCount == errors, $"{ring.ErrorCount - errors} records are wrong");
        // A change in a frame is there at once, as one outside of it.
        double width = 0;
        string? text = null;
        var label = new TextBlock();
        window.RequestAnimationFrame(_ =>
        {
            (label.Width, label.Text) = (31, "in a frame");
            (width, text) = (WidthThere(label), FerroNative.GetString(label.FerroHandle, FerroIds.Properties.Text));
        });
        using (window.CaptureRenderedFrame()) { }
        Assert(width == 31 && text == "in a frame", $"FerroUI has {width} and '{text}' in the frame");
        window.Close();
    }

    private static unsafe double WidthThere(Control element) => FerroNative.Api->GetF64Or(element.FerroHandle, FerroIds.Properties.Width, -1);

    private sealed class DrawsMuch : Control
    {
        internal const int Count = 200;
        internal int Times;

        public override void Render(DrawingContext context)
        {
            Times++;
            for (int i = 0; i < Count; i++)
                using (context.PushTransform(Matrix.CreateTranslation(i % 20, i / 20)))
                    context.FillRectangle(Brushes.Red, new Rect(0, 0, 4, 4));
        }
    }

    private static void TestSharedFrameBuffer()
    {
        var host = new Border();
        var frame = new FerroSharedFrameBuffer(8192);
        frame.Open(FerroIds.Types.StackPanel, key: 1);
        frame.Number(FerroIds.Properties.Spacing, 8.0);
        for (int i = 0; i < 10; i++)
        {
            frame.Open(FerroIds.Types.TextBlock, key: 100 + i);
            frame.Text16(FerroIds.Properties.Text, $"Frame Item #{i}");
            frame.Close();
        }
        frame.Close();
        Assert(frame.ByteLength > 200, "Frame buffer encoded bytes");
        frame.Commit(host.FerroHandle);
        Assert(frame.ByteLength == 0, "Frame buffer reset after commit");
    }

    private static unsafe void TestSingleDispatcher()
    {
        var btn = new Button { Content = "Dispatch Me" };
        int clicks = 0;
        btn.Click += (_, _) => clicks++;
        // Raise Click natively from Rust -> crosses [UnmanagedCallersOnly] -> C# Click handler
        FerroNative.Check(FerroNative.Api->Raise(btn.FerroHandle, FerroIds.Events.Click));
        Assert(clicks == 1, $"Expected 1 click from native dispatch, got {clicks}");
        // The same event by its number, until the subscription ends.
        ulong sender = 0;
        var subscription = FerroDispatcher.Subscribe(btn.FerroHandle, FerroIds.Events.Click, (from, _) => sender = from);
        FerroNative.Check(FerroNative.Api->Raise(btn.FerroHandle, FerroIds.Events.Click));
        Assert(sender != 0 && clicks == 2, $"The event by its number has a sender, got {sender} and {clicks} clicks");
        sender = 0;
        subscription.Dispose();
        subscription.Dispose();
        FerroNative.Check(FerroNative.Api->Raise(btn.FerroHandle, FerroIds.Events.Click));
        Assert(sender == 0 && clicks == 3, "A subscription that ended hears nothing");
    }

    private static void TestPrimitivesAndBrushes()
    {
        var p = Point.Parse("12.5, 24.5");
        Assert(p.X == 12.5 && p.Y == 24.5, "Point.Parse");
        var r = new Rect(10, 20, 100, 50).Inflate(new Thickness(5));
        Assert(r == new Rect(5, 15, 110, 60), "Rect.Inflate");
        var cr = CornerRadius.Parse("4,8,12,16");
        Assert(cr.TopLeft == 4 && cr.BottomLeft == 16, "CornerRadius.Parse");
        var c = Color.Parse("#FF336699");
        Assert(c.A == 255 && c.R == 0x33 && c.G == 0x66 && c.B == 0x99, "Color.Parse hex");
        Assert(Colors.CornflowerBlue.ToUInt32() == 0xFF6495ED, "Colors.CornflowerBlue");
        Assert(Brushes.Crimson.Color == Colors.Crimson, "Brushes.Crimson");
        var hsl = Colors.DodgerBlue.ToHsl().ToRgb();
        Assert(Math.Abs(hsl.R - Colors.DodgerBlue.R) <= 2 && Math.Abs(hsl.B - Colors.DodgerBlue.B) <= 2, "HSL roundtrip");
    }

    private static void TestPropertySystem()
    {
        // What a class registers is the object it has, with what that takes over from the property it is made of.
        Assert(ReferenceEquals(AvaloniaPropertyRegistry.Instance.FindRegistered(typeof(TreeView), "SelectedItem"), TreeView.SelectedItemProperty), "The registry has the property of the class");
        Assert(TreeView.SelectedItemProperty.GetMetadata(typeof(TreeView)).DefaultBindingMode == BindingMode.TwoWay, "A property of another class keeps its binding mode");

        var tb = new TextBlock();
        using var styleLease = tb.SetValue(TextBlock.TextProperty, "FromStyle", BindingPriority.Style);
        Assert(tb.Text == "FromStyle", "Style priority value");
        tb.SetValue(TextBlock.TextProperty, "FromLocal", BindingPriority.LocalValue);
        Assert(tb.Text == "FromLocal", "Local beats Style");
        using var animLease = tb.SetValue(TextBlock.TextProperty, "FromAnim", BindingPriority.Animation);
        Assert(tb.Text == "FromAnim", "Animation beats Local");
        animLease!.Dispose();
        Assert(tb.Text == "FromLocal", "Disposing Animation restores Local");
        tb.ClearValue(TextBlock.TextProperty);
        Assert(tb.Text == "FromStyle", "Clearing Local falls back to Style");
        styleLease!.Dispose();
        Assert(tb.Text == null, "Disposing Style restores default");
    }

    private sealed class TestVm : INotifyPropertyChanged
    {
        private string _title = "Initial";
        private int _count = 3;
        public string Title { get => _title; set { _title = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Title))); } }
        public int Count { get => _count; set { _count = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Count))); } }
        public event PropertyChangedEventHandler? PropertyChanged;
    }

    private static void TestDataBinding()
    {
        var vm = new TestVm();
        var tb = new TextBlock { DataContext = vm };
        tb.Bind(TextBlock.TextProperty, new Binding(nameof(TestVm.Title)));
        Assert(tb.Text == "Initial", $"Expected 'Initial', got '{tb.Text}'");

        vm.Title = "Updated Live";
        Assert(tb.Text == "Updated Live", $"Expected 'Updated Live', got '{tb.Text}'");

        // TwoWay binding
        var input = new TextBox { DataContext = vm };
        input.Bind(TextBox.TextProperty, new Binding(nameof(TestVm.Title)) { Mode = BindingMode.TwoWay });
        input.Text = "Edited Back";
        Assert(vm.Title == "Edited Back", $"TwoWay binding failed, vm.Title='{vm.Title}'");

        // MultiBinding + Converter
        var multiTb = new TextBlock { DataContext = vm };
        var mb = new MultiBinding
        {
            Converter = new FuncMultiValueConverter<object, string>(vals => string.Join(":", vals)),
            Bindings = { new Binding(nameof(TestVm.Title)), new Binding(nameof(TestVm.Count)) }
        };
        multiTb.Bind(TextBlock.TextProperty, mb);
        Assert(multiTb.Text == "Edited Back:3", $"MultiBinding failed: '{multiTb.Text}'");

        // Both hear that their element comes into a tree: the one the other ends then gives nothing any more.
        var child = new TextBlock();
        child.Bind(TextBlock.TextProperty, new Binding("$parent.Name"));
        var ended = child.Bind(Control.TagProperty, new Binding("$parent.Name"));
        child.PropertyChanged += (_, e) => { if (e.Property == TextBlock.TextProperty) ended.Dispose(); };
        _ = new Window { Content = new Border { Name = "around", Child = child } };
        Assert(child.Text == "around" && child.Tag == null, $"The parent is '{child.Text}', and the binding that ended gave '{child.Tag}'");
    }

    private static void TestResourcesAndThemes()
    {
        var root = new Border();
        var lightDict = new ResourceDictionary { ["AccentBrush"] = Brushes.DodgerBlue };
        var darkDict = new ResourceDictionary { ["AccentBrush"] = Brushes.DeepSkyBlue };
        root.Resources.ThemeDictionaries[ThemeVariant.Light] = lightDict;
        root.Resources.ThemeDictionaries[ThemeVariant.Dark] = darkDict;

        Assert(root.TryFindResource("AccentBrush", ThemeVariant.Light, out var lv) && ReferenceEquals(lv, Brushes.DodgerBlue), "Light theme dictionary");
        Assert(root.TryFindResource("AccentBrush", ThemeVariant.Dark, out var dv) && ReferenceEquals(dv, Brushes.DeepSkyBlue), "Dark theme dictionary");

        // Variants with one key are equal, and each looks where it inherits from, whichever was there first. An element looks for a resource when it comes into a window.
        _ = new Window { Content = root };
        foreach (var name in new[] { "First", "Second" })
        {
            ThemeVariant light = new(name, ThemeVariant.Light), dark = new(name, ThemeVariant.Dark);
            foreach (var variant in name == "First" ? new[] { light, dark } : [dark, light])
            {
                var expected = variant.InheritVariant == ThemeVariant.Light ? Brushes.DodgerBlue : Brushes.DeepSkyBlue;
                Assert(root.TryFindResource("AccentBrush", variant, out var found) && ReferenceEquals(found, expected), $"{name}, which inherits from {variant.InheritVariant}: {found}");
                var below = new Border { [!Border.BackgroundProperty] = new DynamicResourceExtension("AccentBrush") };
                root.Child = new ThemeVariantScope { RequestedThemeVariant = variant, Child = below };
                Assert(below.Background is ISolidColorBrush { Color: var color } && color == expected.Color, $"An element in a scope with {name}, which inherits from {variant.InheritVariant}: {below.Background}");
            }
        }

        // So are those with an object as their key, a value of an enumeration for one, which is another object each time: FerroUI has .NET compare them, and not while .NET waits for a leaf.
        var scopes = new[] { ThemeVariant.Light, ThemeVariant.Light, ThemeVariant.Dark, ThemeVariant.Dark, ThemeVariant.Light }
            .Select(static parent => new ThemeVariantScope { RequestedThemeVariant = new ThemeVariant(DayOfWeek.Friday, parent), Child = new Border { [!Border.BackgroundProperty] = new DynamicResourceExtension("AccentBrush") } }).ToArray();
        var both = new StackPanel();
        both.Children.AddRange(scopes);
        root.Child = both;
        foreach (var scope in scopes)
        {
            var (below, parent) = ((Border)scope.Child!, scope.RequestedThemeVariant!.InheritVariant);
            var expected = parent == ThemeVariant.Light ? Brushes.DodgerBlue : Brushes.DeepSkyBlue;
            Assert(below.ActualThemeVariant is { Key: DayOfWeek.Friday } actual && actual.InheritVariant == parent, $"The variant below {scope.RequestedThemeVariant}, which inherits from {parent}: {below.ActualThemeVariant}");
            Assert(below.TryFindResource("AccentBrush", below.ActualThemeVariant, out var found) && ReferenceEquals(found, expected), $"What an element finds with an object as the key of its variant, which inherits from {parent}: {found}");
            Assert(below.Background is ISolidColorBrush { Color: var color } && color == expected.Color, $"The background with an object as the key of the variant, which inherits from {parent}: {below.Background}");
        }
        // One FerroUI has not met yet is compared too, while an application makes another variant to say whether they are equal.
        scopes[0].RequestedThemeVariant = new ThemeVariant(new Named("Rose"), ThemeVariant.Light);
        scopes[1].RequestedThemeVariant = new ThemeVariant(new Named("Rose"), ThemeVariant.Dark);
        Assert(scopes.Take(2).Select(static scope => scope.Child!.ActualThemeVariant.InheritVariant).SequenceEqual([ThemeVariant.Light, ThemeVariant.Dark]), "Two variants with equal keys of a class of an application");
    }

    /// <summary>A key of an application, which asks for a variant to say whether it is equal to another one.</summary>
    private sealed class Named(string name)
    {
        private readonly string _name = name;
        public override int GetHashCode() => 7;
        public override bool Equals(object? other) => new ThemeVariantScope { RequestedThemeVariant = new ThemeVariant(_name, ThemeVariant.Dark) }.ActualThemeVariant.Key.Equals((other as Named)?._name);
    }

    private static void TestControlsAndLayout()
    {
        var grid = new Grid
        {
            ColumnDefinitions = ColumnDefinitions.Parse("Auto,*,2*"),
            RowDefinitions = RowDefinitions.Parse("40,*")
        };
        Assert(grid.ColumnDefinitions.Count == 3 && grid.ColumnDefinitions[2].Width == new GridLength(2, GridUnitType.Star), "GridLength parsing");

        var title = new TextBlock { Text = "Grid Cell" };
        Grid.SetRow(title, 0);
        Grid.SetColumn(title, 1);
        grid.Children.Add(title);
        Assert(Grid.GetColumn(title) == 1 && grid.Children.Count == 1, "Grid attached properties & Children");
    }

    private sealed class CustomGaugeControl : Control
    {
        public bool MeasureCalled { get; private set; }
        public bool RenderCalled { get; private set; }

        protected override Size MeasureOverride(Size availableSize)
        {
            MeasureCalled = true;
            return new Size(160, 80);
        }

        public override void Render(DrawingContext context)
        {
            RenderCalled = true;
            context.DrawRectangle(Brushes.RoyalBlue, new Pen(Brushes.White, 2), new Rect(4, 4, 152, 72), 8, 8);
            context.DrawEllipse(Brushes.Gold, null, new Rect(56, 16, 48, 48));
            context.DrawLine(new Pen(Brushes.LimeGreen, 3), new Point(10, 70), new Point(150, 10));
        }
    }

    private static void TestForeignControl()
    {
        var gauge = new CustomGaugeControl { Width = 160, Height = 80 };
        Assert(gauge.FerroHandle != 0, "Custom foreign control must receive a native FerroHandle");
        var win = new Window { Width = 320, Height = 200, Content = gauge };
        win.Show();
        using var bmp = win.CaptureRenderedFrame();
        Assert(bmp != null && bmp.PixelSize.Width > 0, "Custom foreign control window must render");
        Assert(gauge.MeasureCalled || gauge.RenderCalled, "Foreign control native measure/render callback must fire");
    }

    private static void TestXamlLoader()
    {
        const string xaml = """
            <StackPanel xmlns="https://github.com/avaloniaui"
                        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
                        Spacing="12" Margin="16">
              <TextBlock x:Name="Header" Text="{Binding Title}" FontSize="22" Classes="h1 primary" />
              <Grid ColumnDefinitions="Auto,*" RowDefinitions="Auto,Auto">
                <Button x:Name="ActionBtn" Grid.Row="0" Grid.Column="0" Content="Run" Width="120" Height="36" />
                <TextBox x:Name="InputBox" Grid.Row="0" Grid.Column="1" Text="{Binding Title, Mode=TwoWay}" />
              </Grid>
            </StackPanel>
            """;

        var panel = AvaloniaRuntimeXamlLoader.Parse<StackPanel>(xaml);
        var vm = new TestVm { Title = "XAML Works!" };
        panel.DataContext = vm;

        var scope = NameScope.GetNameScope(panel);
        Assert(scope != null, "XAML NameScope attached");
        var header = scope!.Find("Header") as TextBlock;
        Assert(header != null && header.Text == "XAML Works!", $"XAML binding failed: '{header?.Text}'");
        Assert(header!.Classes.Contains("h1") && header.Classes.Contains("primary"), "XAML Classes parsed");
        var btn = scope.Find("ActionBtn") as Button;
        Assert(btn != null && btn.Width == 120 && btn.FerroHandle != 0, "XAML child Button created natively");
    }

    private static unsafe void TestHeadlessCaptureAndInput()
    {
        var win = new Window
        {
            Title = "FerroUI.DotNet Headless Render Test",
            Width = 640,
            Height = 400,
            Background = Brushes.SlateBlue,
            Content = new Border
            {
                Margin = new Thickness(24),
                Padding = new Thickness(20),
                CornerRadius = new CornerRadius(12),
                Background = Brushes.White,
                Child = new StackPanel
                {
                    Spacing = 12,
                    Children =
                    {
                        new TextBlock { Text = "FerroUI.DotNet .NET 11", FontSize = 24, Foreground = Brushes.Navy },
                        new Button { Content = "Interactive Button", Width = 200, Height = 40 },
                        new ProgressBar { Value = 65, Maximum = 100, Height = 12 },
                        new CheckBox { Content = "Zero-Copy Shared Memory", IsChecked = true },
                    }
                }
            }
        };

        win.Show();
        win.MouseMove(new Point(100, 100));
        win.MouseDown(new Point(100, 100), global::Avalonia.Input.MouseButton.Left);
        win.MouseUp(new Point(100, 100), global::Avalonia.Input.MouseButton.Left);
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(1);

        using var bmp = win.CaptureRenderedFrame();
        Assert(bmp != null, "CaptureRenderedFrame returned null");
        Assert(bmp!.PixelSize.Width == 640 && bmp.PixelSize.Height == 400, $"Expected 640x400, got {bmp.PixelSize}");

        using var fb = bmp.Lock();
        Assert(fb.Address != 0 && fb.RowBytes >= 640 * 4, "Locked framebuffer must point to valid shared pixels");
        var span = new ReadOnlySpan<byte>((void*)fb.Address, fb.RowBytes * fb.Size.Height);
        int nonZero = 0;
        for (int i = 0; i < span.Length; i += 4)
        {
            if (span[i] != 0 || span[i + 1] != 0 || span[i + 2] != 0) nonZero++;
        }
        Assert(nonZero > 1000, $"Expected non-blank Vello render (>1000 lit pixels), got {nonZero}");
    }

    private sealed class TestApp : Application
    {
        public override void Initialize()
        {
            Styles.Add(new FluentTheme());
            RequestedThemeVariant = ThemeVariant.Dark;
        }
    }

    private static void TestBackendsAndThemes()
    {
        var builder = AppBuilder.Configure<TestApp>()
            .UseFerroUI(o =>
            {
                o.Windowing = FerroWindowingBackend.Headless;
                o.Renderer = FerroRenderingBackend.VelloCpu;
                o.Theme = FerroThemeKind.Fluent;
            })
            .WithInterFont()
            // What an application says of the parts of FerroUI is taken by each, also where the platform is another.
            .With(new FontManagerOptions
            {
                DefaultFamilyName = "fonts:Inter#Inter",
                FontFallbacks = [new FontFallback { FontFamily = "Inter", UnicodeRange = new UnicodeRange(0x370, 0x3FF) }],
                FontFamilyMappings = new Dictionary<string, FontFamily> { ["Known"] = "Inter", ["Other"] = FontFamily.Default },
            })
            .With(new global::Avalonia.Rendering.Composition.CompositionOptions { MaxDirtyRects = 8 })
            .With(static () => new DispatcherOptions { InputStarvationTimeout = TimeSpan.FromMilliseconds(500) })
            .With(new SkiaOptions { UseStencilBuffers = false })
            .With(new global::Avalonia.Vulkan.VulkanOptions { VulkanInstanceCreationOptions = { ApplicationName = "Test", EnabledLayers = { "one", "two" } } })
            .With(new Win32PlatformOptions { RenderingMode = [Win32RenderingMode.Wgl], WinUICompositionBackdropCornerRadius = 8 })
            .With(new X11PlatformOptions { GlxRendererBlacklist = { "one" }, EnableIme = null, EnableSessionManagement = false })
            .With(new MacOSPlatformOptions { ShowInDock = false })
            .With(new AvaloniaNativePlatformOptions { RenderingMode = [AvaloniaNativeRenderingMode.Metal] })
            .SetupWithoutStarting();

        Assert(builder.Instance is TestApp, "AppBuilder created Application instance");
        var (x11, dock) = (new X11PlatformOptions(), new MacOSPlatformOptions().ShowInDock);
        Assert(dock && x11 is { EnableIme: true, UseDBusMenu: true, GlProfiles.Count: 6, WmClass: "FerroUI.Avalonia.Tests" }, $"Options begin with the values of the original, got {dock}, {x11.EnableIme}, {x11.WmClass}");
        Assert(FerroBackendAppBuilderExtensions.ActiveWindowing == FerroWindowingBackend.Headless, "Active windowing backend");
        Assert(FerroBackendAppBuilderExtensions.ActiveRenderer == FerroRenderingBackend.VelloCpu, "Active rendering backend");

        // Exercise all 5 themes
        _ = new FluentTheme();
        _ = new SimpleTheme();
        _ = new WinUITheme();
        _ = new MaterialTheme();
        _ = new MacOSTheme();
        _ = new FluentTheme();

        // FerroUI has the density of a theme and the colors of a palette, and tells their changes.
        var (dense, palette, told) = (new FluentTheme(), new ColorPaletteResources(), new List<string>());
        dense.PropertyChanged += (_, e) => told.Add($"{e.Property.Name} {e.OldValue} {e.NewValue}");
        palette.PropertyChanged += (_, e) => told.Add($"{e.Property.Name} {e.OldValue} {e.NewValue}");
        (dense.DensityStyle, dense.DensityStyle, palette.Accent, palette.BaseHigh) = (DensityStyle.Compact, DensityStyle.Compact, Colors.Red, Colors.Lime);
        dense.Palettes[ThemeVariant.Dark] = palette;
        Assert(dense.DensityStyle == DensityStyle.Compact && palette.Accent == Colors.Red && palette.BaseHigh == Colors.Lime && palette.AltLow == default, "The theme and its palette have what they were given");
        Assert(told.SequenceEqual(["DensityStyle Normal Compact", $"Accent {default(Color)} {Colors.Red}"]), $"A change is told once, with the value before: {string.Join(", ", told)}");
        Assert(dense.TryGetResource("SystemBaseHighColor", ThemeVariant.Dark, out var high) && high is Color color && color == Colors.Lime, "The theme has the colors of its palette");
        palette.BaseHigh = default;
        Assert(!palette.TryGetResource("SystemBaseHighColor", null, out _) && palette.TryGetResource("SystemAccentColorDark1", null, out _), "A color that is none is taken out, and the shades of the accent are there");

        // Exercise ColorPicker assembly
        var cp = new ColorView { Color = Colors.MediumPurple };
        Assert(cp.Color == Colors.MediumPurple, "ColorPicker ColorView works");
    }

    private static void TestAllCrates()
    {
        Assert(FerroWorkspace.TotalCrates > 150, $"The catalog has the crates of the workspace: {FerroWorkspace.TotalCrates}");
        Assert(FerroWorkspace.TotalPublicTypes > 10000, $"Expected >10,000 crate public types, got {FerroWorkspace.TotalPublicTypes}");
        Assert(FerroWorkspace.AllCrates.Count == FerroWorkspace.TotalCrates, "AllCrates has a descriptor for each");
        Assert(FerroWorkspace.FindCrate("ferroui-controls-treedatagrid") != null, "ferroui-controls-treedatagrid cataloged");
        Assert(FerroWorkspace.TreeDataGridCrates.Count >= 2, $"Expected >=2 TreeDataGrid crates, got {FerroWorkspace.TreeDataGridCrates.Count}");
        Assert(FerroWorkspace.DockCrates.Count >= 5, $"Expected >=5 FerroDock crates, got {FerroWorkspace.DockCrates.Count}");
        Assert(FerroWorkspace.ThemeCrates.Count >= 5, $"Expected >=5 theme crates, got {FerroWorkspace.ThemeCrates.Count}");
        Assert(FerroWorkspace.RenderingCrates.Count >= 4, $"Expected >=4 rendering crates, got {FerroWorkspace.RenderingCrates.Count}");

        // Dynamic native object creation by name + batch creation
        using var nativeBtn = FerroWorkspace.CreateNativeObject("Button");
        Assert(nativeBtn.IsValid, "CreateNativeObject(\"Button\") succeeded");
        nativeBtn.SetString("Content", "Crate Bridge");
        Assert(nativeBtn.GetString("Content") == "Crate Bridge", "FerroCrateObjectHandle string roundtrip");

        var batch = FerroWorkspace.BatchCreate(new[] { FerroIds.Types.Border, FerroIds.Types.Button, FerroIds.Types.TextBlock });
        Assert(batch.Length == 3 && batch.All(h => h != 0), "BatchCreate allocated 3 handles in 1 C ABI call");
        foreach (var h in batch) FerroHandleRegistry.ScheduleRelease(h);
    }

    private static void TestAuthenticDefaultsAndInheritance()
    {
        var border = new Border();
        Assert(border.IsVisible, "IsVisible must default to true");
        Assert(Math.Abs(border.Opacity - 1.0) < 1e-9, "Opacity must default to 1.0");
        Assert(double.IsNaN(border.Width), "Width must default to NaN");
        Assert(double.IsNaN(border.Height), "Height must default to NaN");
        Assert(double.IsPositiveInfinity(border.MaxWidth), "MaxWidth must default to +Infinity");
        border.IsVisible = false;
        Assert(!border.IsVisible, "Setting IsVisible=false must transition from true -> false");
        border.Background = Brushes.Red;
        border.Background = null;
        Assert(border.Background is null, "Null brush assignment must clear Background");

        var parent = new StackPanel();
        Assert(parent.Orientation == Orientation.Vertical, "StackPanel.Orientation must default to Vertical");
        parent.Orientation = Orientation.Horizontal;
        Assert(parent.Orientation == Orientation.Horizontal, "StackPanel.Orientation must update to Horizontal");
        TextElement.SetFontFamily(parent, new FontFamily("Roboto"));
        TextElement.SetFontSize(parent, 18.0);
        var child = new TextBlock();
        parent.Children.Add(child);
        Assert(child.FontSize == 18.0 || TextElement.GetFontSize(parent) == 18.0, "Inherited font size");
        Assert(TextElement.GetFontFamily(parent).Name == "Roboto", "TextElement.GetFontFamily roundtrip");
    }

    private static void TestVisualTreeAndPanelOps()
    {
        int attached = 0, detached = 0, loaded = 0;
        var sp = new StackPanel();
        var b1 = new Border { Width = 40, Height = 20, Background = Brushes.Blue };
        var b2 = new Border { Width = 40, Height = 20, Background = Brushes.Green };
        b1.AttachedToVisualTree += (_, _) => attached++;
        b1.DetachedFromVisualTree += (_, _) => detached++;
        sp.Children.Add(b1);
        sp.Children.Add(b2);

        var win = new Window { Width = 200, Height = 120, Content = sp };
        win.AddHandler(Control.LoadedEvent, new EventHandler<RoutedEventArgs>((_, _) => loaded++));
        win.Show();
        Assert(attached == 1, $"Expected 1 AttachedToVisualTree, got {attached}");
        Assert(loaded == 1, $"Expected single LoadedEvent (not double-fired), got {loaded}");
        Assert(win.RenderScaling >= 1.0, $"RenderScaling must be >= 1.0, got {win.RenderScaling}");

        // Panel Move must NOT detach/re-attach!
        sp.Children.Move(0, 1);
        Assert(detached == 0, $"Panel.Children.Move must not detach children, got {detached}");
        Assert(ReferenceEquals(sp.Children[1], b1), "Panel.Children.Move order");

        // Panel Insert & Clear
        var b3 = new Border { Width = 40, Height = 20, Background = Brushes.Yellow };
        sp.Children.Insert(0, b3);
        Assert(ReferenceEquals(sp.Children[0], b3), "Panel.Children.Insert order");
        sp.Children.Clear();
        Assert(detached == 1, $"Panel.Children.Clear must detach removed child, got {detached}");

        Assert(RoutedEventRegistry.Instance.GetRegistered<Control>().Contains(Control.LoadedEvent), "The registry has the event of the class");

        // FerroUI loads the elements from its queue: the member of a class first, then who listens to the element.
        var log = new List<string>();
        var own = new LoadsItself(log);
        own.Loaded += (_, e) => log.Add($"event {own.IsLoaded} {ReferenceEquals(e.Source, own)}");
        own.Unloaded += (_, _) => log.Add("gone");
        Assert(!own.IsLoaded, "An element in no window is not loaded");
        sp.Children.Add(own);
        global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert(string.Join(", ", log) == "loaded True, event True True", $"An override of OnLoaded is called once, got {string.Join(", ", log)}");
        log.Clear();
        sp.Children.Remove(own);
        global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        Assert(string.Join(", ", log) == "unloaded False, gone", $"An override of OnUnloaded is called once, got {string.Join(", ", log)}");
        Assert(b1.IsLoaded == false && win.IsLoaded, "A window is loaded as long as it is shown");
    }

    /// <summary>A class of an application that waits until it is loaded.</summary>
    private sealed class LoadsItself(List<string> log) : Border
    {
        protected override void OnLoaded(RoutedEventArgs e)
        {
            log.Add($"loaded {IsLoaded}");
            base.OnLoaded(e);
        }

        protected override void OnUnloaded(RoutedEventArgs e)
        {
            log.Add($"unloaded {IsLoaded}");
            base.OnUnloaded(e);
        }
    }

    private static void TestMediaTransformsAndBitmaps()
    {
        var rr = new RoundedRect(new Rect(2, 4, 80, 40), 6, 8);
        Assert(rr.Rect == new Rect(2, 4, 80, 40) && rr.RadiiTopLeft == new Vector(6, 8), "RoundedRect preserves Rect & Radii");

        var rot = new RotateTransform(15);
        var tr = new TranslateTransform(10, 20);
        var grp = new TransformGroup { Children = { rot, tr } };
        var box = new Border
        {
            Width = 50,
            Height = 50,
            Background = Brushes.Coral,
            RenderTransform = grp,
            BoxShadow = new BoxShadows(new BoxShadow { OffsetY = 2, Blur = 6, Color = Color.FromArgb(0x40, 0, 0, 0) }),
        };
        rot.Angle = 30;
        tr.X = 25;
        tr.Y = 35;

        var grad = new LinearGradientBrush
        {
            SpreadMethod = GradientSpreadMethod.Repeat,
            StartPoint = new RelativePoint(0, 0, RelativeUnit.Absolute),
            EndPoint = new RelativePoint(100, 0, RelativeUnit.Absolute),
            GradientStops = { new GradientStop(Colors.White, 0), new GradientStop(Colors.Blue, 1) }
        };
        var tb = new TextBlock { Text = "Gradient", Foreground = grad, TextTrimming = TextTrimming.CharacterEllipsis };
        grad.StartPoint = new RelativePoint(20, 0, RelativeUnit.Absolute);

        var sg = new StreamGeometry();
        using (var ctx = sg.Open())
        {
            ctx.BeginFigure(new Point(0, 10), isFilled: true);
            ctx.LineTo(new Point(20, 0));
            ctx.LineTo(new Point(40, 10));
            ctx.EndFigure(isClosed: true);
        }
        Assert(sg.Clone() is StreamGeometry, "StreamGeometry builds & clones path cleanly");

        var wb = new WriteableBitmap(new PixelSize(16, 16), new Vector(96, 96), PixelFormat.Rgba8888, AlphaFormat.Opaque);
        using (var fb = wb.Lock())
        {
            var pixels = new byte[16 * 16 * 4];
            Array.Fill<byte>(pixels, 0xCC);
            Marshal.Copy(pixels, 0, fb.Address, pixels.Length);
        }
        var img = new Image { Width = 16, Height = 16, Source = wb };
        Assert(wb.Format == PixelFormats.Rgba8888, "WriteableBitmap format");

        var win = new Window { Width = 128, Height = 128, Content = new StackPanel { Children = { box, tb, img } } };
        win.Show();
        using var frame = win.CaptureRenderedFrame();
        Assert(frame != null && frame.Format == PixelFormats.Rgba8888, $"Headless capture must report Rgba8888, the format of its pixels, got {frame?.Format}");
    }

    private sealed class VirtualTestItems : ItemsControl
    {
        // As in Avalonia: a class has the theme of its base class only when it says so.
        protected override Type StyleKeyOverride => typeof(ItemsControl);
        public int CreatedCount { get; private set; }
        public int PreparedCount { get; private set; }

        protected override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = "row";
            return true;
        }

        protected override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
        {
            CreatedCount++;
            return new Border { Height = 20, Child = new TextBlock() };
        }

        protected override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            PreparedCount++;
            var tb = (TextBlock)((Border)container).Child!;
            tb.Text = $"Row #{index}";
        }
    }

    private static void TestVirtualizingItemsControl()
    {
        var obs = new ObservableCollection<int>(Enumerable.Range(0, 500));
        var list = new VirtualTestItems
        {
            ItemsSource = obs,
            ItemsPanel = new FuncTemplate<Panel?>(() => new VirtualizingStackPanel()),
        };
        int extentChanges = 0;
        var sv = new ScrollViewer { Width = 300, Height = 200, Content = list };

        var win = new Window { Width = 300, Height = 200, Content = sv };
        win.Show();
        Assert(list.CreatedCount > 0 && list.CreatedCount < 100, $"Expected virtualized container count (1..99) for 500 items, got {list.CreatedCount}");
        Assert(list.ContainerFromIndex(0) != null, "ContainerFromIndex(0) must be realized");
        // Showing the window is the first change of the extent, so this is added after it.
        sv.ScrollChanged += (_, e) => { if (e.ExtentDelta.Y != 0) { extentChanges++; sv.ScrollToEnd(); } };

        int beforeScrollCreated = list.CreatedCount;
        sv.Offset = new Vector(0, 400);
        win.UpdateLayout();
        Assert(list.CreatedCount <= beforeScrollCreated + 8, $"Scrolling must recycle containers, created grew {beforeScrollCreated} -> {list.CreatedCount}");

        for (int k = 500; k < 560; k++) obs.Add(k);
        win.UpdateLayout();
        Assert(extentChanges >= 1, $"Adding to ObservableCollection must raise ScrollChanged ExtentDelta, got {extentChanges}");
        sv.ScrollToEnd();
        win.UpdateLayout();
        Assert(list.ContainerFromIndex(559) != null, "ScrollToEnd must realize tail container");
    }

    private static void TestInlinesAndMultiBindingInpc()
    {
        var author = new Run("Ada");
        var tag = new Run("#ferroui") { Foreground = Brushes.DodgerBlue };
        var tb = new TextBlock();
        Assert(tb.Inlines != null, "TextBlock.Inlines must initialize non-null");
        tb.Inlines!.Add(new Run("by "));
        tb.Inlines.Add(author);
        tb.Inlines.Add(new Run(" "));
        tb.Inlines.Add(tag);
        author.Text = "Grace";
        Assert(tb.Inlines.Count == 4 && author.Text == "Grace", "TextBlock.Inlines & Run live updates");

        // MultiBinding live INPC + clean dispose
        var vm = new TestVm { Title = "A", Count = 1 };
        var target = new TextBlock { DataContext = vm };
        var mb = new MultiBinding
        {
            Converter = new FuncMultiValueConverter<object, string>(vs => string.Join("-", vs)),
            Bindings = { new Binding(nameof(TestVm.Title)), new Binding(nameof(TestVm.Count)) }
        };
        var expr = target.Bind(TextBlock.TextProperty, mb);
        Assert(target.Text == "A-1", $"MultiBinding initial: '{target.Text}'");
        vm.Count = 42;
        Assert(target.Text == "A-42", $"MultiBinding INPC live update failed: '{target.Text}'");
        expr.Dispose();
        vm.Count = 99;
        // As upstream, a property without its binding has its default value.
        Assert(string.IsNullOrEmpty(target.Text), $"Disposed MultiBinding must stop updating: '{target.Text}'");
    }

    private sealed class ActionObserver<T>(Action<T> onNext) : IObserver<T>
    {
        public void OnCompleted() { }
        public void OnError(Exception error) { }
        public void OnNext(T value) => onNext(value);
    }

    private static unsafe void TestRound3Regressions()
    {
        // 1. BatchRelease ABI signature (<ulong*, long, long>)
        ulong* handles = stackalloc ulong[4];
        for (int i = 0; i < 4; i++)
            handles[i] = FerroNative.Create(FerroIds.Types.Button);
        Assert(handles[0] != 0 && handles[3] != 0, "BatchRelease test object creation");
        long released = FerroNative.Api->BatchRelease(handles, null, 4);
        Assert(released == 4, $"BatchRelease expected 4, got {released}");

        // 2. Control.Focus() returns bool (no void shadow!), integrates with FocusManager & GotFocus
        var btn = new Button { Content = "Focusable", Focusable = true };
        var focusWin = new Window { Width = 200, Height = 120, Content = btn };
        focusWin.Show();
        bool gotFocusFired = false;
        btn.GotFocus += (_, _) => gotFocusFired = true;
        bool focused = btn.Focus();
        Assert(focused && btn.IsFocused && gotFocusFired, $"Control.Focus() failed: focused={focused} isFocused={btn.IsFocused} gotFocus={gotFocusFired}");
        Assert(ReferenceEquals(focusWin.FocusManager?.GetFocusedElement(), btn), "FocusManager must report focused button");

        // 3. Popup.SetValue(IsOpenProperty, true/false) opens and closes without re-entrancy failure
        var popup = new global::Avalonia.Controls.Primitives.Popup { Child = new TextBlock { Text = "Pop" } };
        popup.SetValue(global::Avalonia.Controls.Primitives.Popup.IsOpenProperty, true);
        Assert(popup.IsOpen, "Popup.SetValue(IsOpenProperty, true) must open popup");
        popup.SetValue(global::Avalonia.Controls.Primitives.Popup.IsOpenProperty, false);
        Assert(!popup.IsOpen, "Popup.SetValue(IsOpenProperty, false) must close popup");

        // 4. RotateTransform honors CenterX / CenterY
        var rot = new RotateTransform(90, 10, 20);
        var pCenter = rot.Value.Transform(new Point(10, 20));
        var pArm = rot.Value.Transform(new Point(20, 20));
        Assert(Math.Abs(pCenter.X - 10) < 1e-6 && Math.Abs(pCenter.Y - 20) < 1e-6, $"RotateTransform center drift: {pCenter}");
        Assert(Math.Abs(pArm.X - 10) < 1e-6 && Math.Abs(pArm.Y - 30) < 1e-6, $"RotateTransform 90deg arm: {pArm}");

        // 5. FerroWorkspace crate category accessors populated cleanly
        Assert(FerroWorkspace.EditorCrates.Count > 0, $"EditorCrates empty: {FerroWorkspace.EditorCrates.Count}");
        Assert(FerroWorkspace.DiagnosticsCrates.Count > 0, $"DiagnosticsCrates empty: {FerroWorkspace.DiagnosticsCrates.Count}");
        Assert(FerroWorkspace.DockCrates.Count > 0, $"DockCrates empty: {FerroWorkspace.DockCrates.Count}");

        // 6. EventRoute Direct-only handler must NOT catch Bubble events; Direct event invokes Direct handler
        var bubbleEv = RoutedEvent.Register<Button, RoutedEventArgs>("Round3BubbleTest", RoutingStrategies.Bubble);
        var directEv = RoutedEvent.Register<Button, RoutedEventArgs>("Round3DirectTest", RoutingStrategies.Direct);
        bool directHitOnBubble = false, bubbleHit = false, directHitOnDirect = false;
        btn.AddHandler(bubbleEv, (_, _) => directHitOnBubble = true, RoutingStrategies.Direct);
        btn.AddHandler(bubbleEv, (_, _) => bubbleHit = true, RoutingStrategies.Bubble);
        btn.AddHandler(directEv, (_, _) => directHitOnDirect = true, RoutingStrategies.Direct);
        btn.RaiseEvent(new RoutedEventArgs(bubbleEv, btn));
        btn.RaiseEvent(new RoutedEventArgs(directEv, btn));
        Assert(!directHitOnBubble && bubbleHit && directHitOnDirect, $"EventRoute Direct/Bubble isolation failed: directOnBubble={directHitOnBubble} bubble={bubbleHit} directOnDirect={directHitOnDirect}");

        // 7. Typed AvaloniaProperty<T>.Changed fires when untyped SetValue(AvaloniaProperty, object) is used
        string? typedObserved = null;
        using var sub = TextBlock.TextProperty.Changed.Subscribe(
            new ActionObserver<AvaloniaPropertyChangedEventArgs<string?>>(e => typedObserved = e.NewValue.Value));
        var tbTyped = new TextBlock();
        tbTyped.SetValue((AvaloniaProperty)TextBlock.TextProperty, "TypedFromUntyped");
        Assert(typedObserved == "TypedFromUntyped", $"Typed Changed did not fire from untyped SetValue: '{typedObserved}'");

        // 8. Bitmap(PixelFormat, AlphaFormat, nint, ...) copies pixels safely (no dangling pointer!)
        byte[] srcBuf = [11, 22, 33, 255, 44, 55, 66, 255, 77, 88, 99, 255, 100, 110, 120, 255];
        WriteableBitmap copiedWb;
        fixed (byte* pSrc = srcBuf)
        {
            copiedWb = new WriteableBitmap(PixelFormats.Rgba8888, AlphaFormat.Unpremul, (nint)pSrc, new PixelSize(2, 2), new Vector(96, 96), 8);
        }
        Array.Clear(srcBuf);
        using (var lk = copiedWb.Lock())
        {
            byte* pDst = (byte*)lk.Address;
            Assert(pDst[0] == 11 && pDst[1] == 22 && pDst[2] == 33 && pDst[12] == 100, $"Bitmap did not copy source buffer: {pDst[0]},{pDst[1]},{pDst[2]},{pDst[12]}");
        }

        // 9. XAML TextBlock with <Run> children populates Inlines instead of Run.ToString()
        var xamlTb = (TextBlock)AvaloniaRuntimeXamlLoader.Load(
            "<TextBlock xmlns=\"https://github.com/avaloniaui\"><Run Text=\"Hello \"/><Run Text=\"FerroUI\"/></TextBlock>");
        Assert(xamlTb.Inlines != null && xamlTb.Inlines.Count == 2, $"Expected 2 Inlines, got {xamlTb.Inlines?.Count}");
        Assert((xamlTb.Inlines![0] as Run)?.Text == "Hello " && (xamlTb.Inlines[1] as Run)?.Text == "FerroUI", "XAML Run texts");

        // 10. All 5 themes compiled with all-linux return FERRO_OK!
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeWinUI), "ThemeWinUI capability required in all-linux build");
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeMaterial), "ThemeMaterial capability required in all-linux build");
        Assert(FerroBackendHost.Capabilities.HasFlag(FerroCapabilities.ThemeMacOS), "ThemeMacOS capability required in all-linux build");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.WinUI) == 0, "WinUI theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Material) == 0, "Material theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.MacOS) == 0, "MacOS theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Simple) == 0, "Simple theme SetTheme FERRO_OK");
        Assert(FerroNative.Api->SetTheme((int)FerroThemeKind.Fluent) == 0, "Fluent theme SetTheme FERRO_OK");
        FerroBackendHost.SetThemeVariant(dark: false);
    }

    private sealed class Round4NonNativeObj : AvaloniaObject { }

    private sealed class Round4FallbackConverter : IValueConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture)
            => value is string s && s == "skip" ? BindingOperations.DoNothing : AvaloniaProperty.UnsetValue;
        public object? ConvertBack(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture)
            => BindingOperations.DoNothing;
    }

    private sealed class Round4Command(bool canExec) : ICommand
    {
        private bool _canExec = canExec;
        public int ExecutedCount { get; private set; }
        public event EventHandler? CanExecuteChanged;
        public bool CanExecute(object? parameter) => _canExec;
        public void Execute(object? parameter) => ExecutedCount++;
        public void SetCanExecute(bool v) { _canExec = v; CanExecuteChanged?.Invoke(this, EventArgs.Empty); }
    }

    private sealed class Round4PopupHost : global::Avalonia.Controls.Primitives.PopupPositioning.IManagedPopupPositionerPopup
    {
        public IReadOnlyList<global::Avalonia.Controls.Primitives.PopupPositioning.ManagedPopupPositionerScreenInfo> Screens { get; } =
            [new(new Rect(0, 0, 1000, 1000), new Rect(0, 0, 1000, 1000)),
             new(new Rect(1000, 0, 1000, 1000), new Rect(1000, 0, 1000, 1000))];
        public Rect ParentClientAreaScreenGeometry => new(0, 0, 1000, 1000);
        public double Scaling => 1.0;
        public Point LastPos { get; private set; }
        public void MoveAndResize(Point devicePoint, Size virtualSize) => LastPos = devicePoint;
    }

    /// <summary>Draws itself as one filled path and remembers the size it was told it has.</summary>
    private sealed class SelfDrawn(IBrush fill) : Control
    {
        public Size Seen { get; private set; }

        public override void Render(DrawingContext context)
        {
            Seen = Bounds.Size;
            var shape = new StreamGeometry();
            using (var path = shape.Open())
            {
                path.BeginFigure(new Point(0, 0), isFilled: true);
                path.LineTo(new Point(Seen.Width, 0));
                path.LineTo(new Point(Seen.Width, Seen.Height));
                path.LineTo(new Point(0, Seen.Height));
                path.EndFigure(isClosed: true);
            }
            context.DrawGeometry(fill, null, shape);
        }
    }

    /// <summary>The colors of one column of the window's last frame, as 0xRRGGBB.</summary>
    private static unsafe int[] Column(Window window, int x)
    {
        using var bitmap = window.CaptureRenderedFrame() ?? throw new Exception("no frame");
        using var buffer = bitmap.Lock();
        bool bgra = buffer.Format == PixelFormat.Bgra8888;
        var colors = new int[buffer.Size.Height];
        for (int y = 0; y < colors.Length; y++)
        {
            byte* pixel = (byte*)buffer.Address + y * buffer.RowBytes + x * 4;
            colors[y] = bgra ? pixel[2] << 16 | pixel[1] << 8 | pixel[0] : pixel[0] << 16 | pixel[1] << 8 | pixel[2];
        }
        return colors;
    }

    private static bool Near(int a, int b) =>
        Math.Abs((a >> 16) - (b >> 16)) < 12 && Math.Abs((a >> 8 & 255) - (b >> 8 & 255)) < 12 && Math.Abs((a & 255) - (b & 255)) < 12;

    private static void TestFramesShowWhatIsDescribed()
    {
        // The numbers of the properties are those of the loaded library.
        Assert(FerroNative.ResolvePropertyId("Width") == FerroIds.Properties.Width, "the number of Width is stale");
        Assert(FerroNative.ResolvePropertyId("Text") == FerroIds.Properties.Text, "the number of Text is stale");

        // A family has its own name and that of the collection it is in.
        var family = new FontFamily("fonts:App#Some Sans");
        Assert(family.Name == "Some Sans" && new FontFamily("fonts:App#Some Sans, Arial").FamilyNames.Count == 2 && family.Key?.Source.OriginalString.StartsWith("fonts:App", StringComparison.OrdinalIgnoreCase) == true, $"The family is '{family.Name}' of {family.Key?.Source}");

        // A control sees the size it is drawn with, beside a text whose width only the native layout knows.
        var fade = new ImmutableLinearGradientBrush(
            [new ImmutableGradientStop(0, Colors.Blue), new ImmutableGradientStop(1, Colors.White)],
            startPoint: new RelativePoint(0, 0, RelativeUnit.Relative), endPoint: new RelativePoint(0, 1, RelativeUnit.Relative));
        var drawn = new SelfDrawn(fade) { Height = 100 };
        var beside = new TextBlock { Text = "iiiiiiiiiiiiiiii", FontSize = 20, VerticalAlignment = VerticalAlignment.Top };
        var row = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto"), VerticalAlignment = VerticalAlignment.Top };
        Grid.SetColumn(beside, 1);
        row.Children.Add(drawn);
        row.Children.Add(beside);
        var window = new Window { Width = 400, Height = 200, Background = Brushes.White, Content = row };
        window.Show();
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
        var (_, _, width, height) = FerroBackendHost.GetElementBounds(drawn.FerroHandle);
        Assert(width is > 100 and < 390 && height == 100, $"the native layout gave {width} x {height}");
        Assert(drawn.Bounds.Size == new Size(width, height), $"Bounds are {drawn.Bounds.Size}, the layout gave {width} x {height}");
        Assert(drawn.Seen == new Size(width, height), $"drawn with {drawn.Seen}, the layout gave {width} x {height}");

        // The gradient fades over the whole shape.
        var column = Column(window, 10);
        Assert(Near(column[1], 0x0202FF) && Near(column[50], 0x8080FF) && Near(column[98], 0xFDFDFF),
            $"the gradient is {column[1]:X6}, {column[50]:X6}, {column[98]:X6}");
        window.Close();

        // Forty levels below a template cost forty visits, not two to the fortieth.
        Control nested = new Border { Width = 10, Height = 10 };
        for (int level = 0; level < 40; level++) nested = new Border { Child = nested };
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var deep = new Window { Width = 100, Height = 100, Content = new ContentControl { Content = nested } };
        deep.Show();
        Assert(clock.Elapsed < TimeSpan.FromSeconds(5), $"forty levels took {clock.Elapsed}");
        deep.Close();

        // A scrolled list of rows of two heights shows every row at its place, in every frame.
        IBrush[] fills = [Brushes.Red, Brushes.Lime, Brushes.Blue];
        int[] colors = [0xFF0000, 0x00FF00, 0x0000FF];
        static int RowHeight(int index) => index % 4 == 1 ? 90 : 30;
        var list = new RowList(fills, RowHeight)
        {
            ItemsSource = Enumerable.Range(0, 2000).ToArray(),
            ItemsPanel = new FuncTemplate<Panel?>(() => new VirtualizingStackPanel()),
        };
        var scroller = new ScrollViewer
        {
            Content = list, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };
        var listWindow = new Window { Width = 100, Height = 200, Background = Brushes.White, Content = scroller };
        listWindow.Show();
        AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
        for (int step = 0; step <= 60; step++)
        {
            int offset = step <= 40 ? step * 17 : (80 - step) * 17; // down, then up again
            scroller.Offset = new Vector(0, offset);
            global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
            var shown = Column(listWindow, 50);
            int index = 0, top = 0;
            while (top + RowHeight(index) <= offset) top += RowHeight(index++);
            for (int y = 0; y < shown.Length; y++)
            {
                while (top + RowHeight(index) <= offset + y) top += RowHeight(index++);
                if (y + offset == top) continue; // the edge between two rows
                Assert(Near(shown[y], colors[index % 3]), $"scrolled to {offset}, line {y} is {shown[y]:X6}, not row {index}");
            }
        }
        listWindow.Close();
    }

    /// <summary>Rows of given heights and colors.</summary>
    private sealed class RowList(IBrush[] fills, Func<int, int> height) : ItemsControl
    {
        protected override Type StyleKeyOverride => typeof(ItemsControl);

        protected override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = DefaultRecycleKey;
            return true;
        }

        protected override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey) => new Border();

        protected override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            base.PrepareContainerForItemOverride(container, item, index);
            var border = (Border)container;
            border.Height = height(index);
            border.Background = fills[index % fills.Length];
        }
    }

    private static void TestRound4Regressions()
    {
        // 1. Inherited property bitmask propagation does NOT stamp redundant local native overrides onto descendants!
        var root = new StackPanel();
        TextElement.SetFontSize(root, 22.0);
        TextElement.SetFontFamily(root, new FontFamily("Inter"));
        var children = new List<TextBlock>(64);
        for (int i = 0; i < 64; i++)
        {
            var tb = new TextBlock { Text = $"Cell {i}" };
            root.Children.Add(tb);
            children.Add(tb);
        }
        Assert(Math.Abs(children[0].FontSize - 22.0) < 0.001, "Inherited FontSize propagated");
        Assert(!children[0].IsSet(TextElement.FontSizeProperty), "Inherited FontSize must not become a local value");
        TextElement.SetFontSize(root, 28.0);
        Assert(Math.Abs(children[63].FontSize - 28.0) < 0.001, "Updated inherited FontSize propagated via bitmask");

        // 2. Non-native AvaloniaObject negative-cache + GC.SuppressFinalize
        for (int i = 0; i < 16; i++)
        {
            var obj = new Round4NonNativeObj();
            Assert(obj.FerroHandle != 0, "An object of a class FerroUI does not have keeps its values there too");
        }

        // 3. Margins, radii and a value that is cleared
        var b = new Border
        {
            Margin = new Thickness(4, 6, 8, 10),
            Padding = new Thickness(2, 3, 4, 5),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(3, 5, 7, 9),
            Width = 120,
        };
        b.ClearValue(Layoutable.WidthProperty);
        Assert(double.IsNaN(b.Width), "ClearValue cleared Width");
        Assert(b.CornerRadius.TopLeft == 3 && b.CornerRadius.BottomLeft == 9, "CornerRadius preserved");

        // 4. RadioButton group mutual exclusion
        var radioHost = new StackPanel();
        var r1 = new RadioButton { GroupName = "r4g", IsChecked = true };
        var r2 = new RadioButton { GroupName = "r4g" };
        radioHost.Children.Add(r1);
        radioHost.Children.Add(r2);
        var radioWindow = new Window { Width = 100, Height = 100, Content = radioHost };
        radioWindow.Show();
        r2.IsChecked = true;
        Assert(r1.IsChecked == false && r2.IsChecked == true, "RadioButton group unchecks sibling");
        radioWindow.Close();

        // 5. ReversibleStackPanel reverses arrange order
        var rsp = new ReversibleStackPanel { ReverseOrder = true };
        var c1 = new Border { Width = 40, Height = 20 };
        var c2 = new Border { Width = 40, Height = 30 };
        rsp.Children.Add(c1);
        rsp.Children.Add(c2);
        rsp.Measure(new Size(100, 100));
        rsp.Arrange(new Rect(0, 0, 100, 100));
        Assert(Math.Abs(c2.Bounds.Y - 0) < 0.01 && Math.Abs(c1.Bounds.Y - 30) < 0.01, "ReversibleStackPanel reverses layout");

        // 6. NativeMenuItem Command.CanExecute drives IsEnabled
        var cmd = new Round4Command(false);
        var mi = new NativeMenuItem("Action") { Command = cmd };
        Assert(!mi.IsEnabled, "NativeMenuItem disabled when CanExecute is false");
        cmd.SetCanExecute(true);
        Assert(mi.IsEnabled, "NativeMenuItem re-enabled when CanExecuteChanged fires");

        // 7. ManagedPopupPositioner picks anchor screen and slides into bounds
        var popupHost = new Round4PopupHost();
        var positioner = new global::Avalonia.Controls.Primitives.PopupPositioning.ManagedPopupPositioner(popupHost);
        positioner.Update(new global::Avalonia.Controls.Primitives.PopupPositioning.PopupPositionerParameters
        {
            Size = new Size(400, 400),
            AnchorRectangle = new Rect(900, 900, 200, 200),
            Anchor = global::Avalonia.Controls.Primitives.PopupPositioning.PopupAnchor.TopRight,
            Gravity = global::Avalonia.Controls.Primitives.PopupPositioning.PopupGravity.None,
            ConstraintAdjustment = global::Avalonia.Controls.Primitives.PopupPositioning.PopupPositionerConstraintAdjustment.All,
        });
        Assert(Math.Abs(popupHost.LastPos.X - 1000) < 0.01 && Math.Abs(popupHost.LastPos.Y - 600) < 0.01, $"ManagedPopupPositioner slides onto right screen, got {popupHost.LastPos}");

        // 8. TreeView selection + Control.DataTemplates + Binding FallbackValue/DoNothing
        var tv = new TreeView();
        var n1 = new TreeViewItem { Header = "Root" };
        tv.Items.Add(n1);
        tv.SelectedItem = n1;
        Assert(ReferenceEquals(tv.SelectedItem, n1) && !n1.IsSelected, "TreeView SelectedItem marks no row before there is one");
        var treeWindow = new Window { Width = 200, Height = 200, Content = tv };
        treeWindow.Show();
        Assert(ReferenceEquals(tv.SelectedItem, n1) && n1.IsSelected, "TreeView SelectedItem sets TreeViewItem.IsSelected");
        treeWindow.Close();

        var hostCtrl = new Border();
        hostCtrl.DataTemplates.Add(new FuncDataTemplate<int>((x, _) => new TextBlock { Text = $"#{x}" }));
        Assert(hostCtrl.DataTemplates.Count == 1, "Control.DataTemplates non-null and writable");

        var dst = new TextBlock { Text = "initial", DataContext = "fallback-trigger" };
        dst.Bind(TextBlock.TextProperty, new Binding(".") { Converter = new Round4FallbackConverter(), FallbackValue = "FB" });
        Assert(dst.Text == "FB", "UnsetValue falls back to FallbackValue");
        dst.DataContext = "skip";
        Assert(dst.Text == "FB", "DoNothing preserves existing target value");
    }

    private sealed class InputButton : Button
    {
        public readonly List<string> Log = new();
        public bool CallsBase = true;
        protected override Type StyleKeyOverride => typeof(Button);
        protected override void OnPointerPressed(PointerPressedEventArgs e) { Log.Add($"press {e.ClickCount}"); if (CallsBase) base.OnPointerPressed(e); }
        protected override void OnPointerReleased(PointerReleasedEventArgs e) { Log.Add($"release {e.InitialPressMouseButton}"); base.OnPointerReleased(e); }
        protected override void OnKeyDown(KeyEventArgs e) { Log.Add($"key {e.Key}"); base.OnKeyDown(e); }
    }

    private sealed class InputModel : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler? PropertyChanged;
        private string _name = "a"; private bool? _isOn; private double _level; private int _index;
        public string Name { get => _name; set { _name = value; PropertyChanged?.Invoke(this, new(nameof(Name))); } }
        public bool? IsOn { get => _isOn; set { _isOn = value; PropertyChanged?.Invoke(this, new(nameof(IsOn))); } }
        public double Level { get => _level; set { _level = value; PropertyChanged?.Invoke(this, new(nameof(Level))); } }
        public int Index { get => _index; set { _index = value; PropertyChanged?.Invoke(this, new(nameof(Index))); } }
    }

    private static void TestInputReachesElements()
    {
        var model = new InputModel { IsOn = false };
        var button = new InputButton { Content = "Press", Width = 120, Height = 30 };
        var box = new TextBox { Width = 120, Height = 30 };
        box.Bind(TextBox.TextProperty, new Binding(nameof(InputModel.Name)) { Mode = BindingMode.TwoWay });
        var check = new CheckBox { Content = "On", Width = 120, Height = 30 };
        check.Bind(ToggleButton.IsCheckedProperty, new Binding(nameof(InputModel.IsOn)) { Mode = BindingMode.TwoWay });
        var slider = new Slider { Width = 120, Height = 30, Maximum = 10, SmallChange = 1 };
        slider.Bind(RangeBase.ValueProperty, new Binding(nameof(InputModel.Level)) { Mode = BindingMode.TwoWay });
        var list = new ListBox { Width = 120, Height = 90, ItemsSource = new[] { "one", "two", "three" } };
        list.Bind(SelectingItemsControl.SelectedIndexProperty, new Binding(nameof(InputModel.Index)) { Mode = BindingMode.TwoWay });
        var panel = new StackPanel { Width = 200, Children = { button, box, check, slider, list } };
        var window = new Window { Width = 200, Height = 300, Content = panel, DataContext = model };
        window.Show();
        Point At(Control control) => control.TranslatePoint(new Point(control.Bounds.Width / 2, control.Bounds.Height / 2), window)!.Value;
        void Click(Point point) { window.MouseMove(point); window.MouseDown(point, MouseButton.Left); window.MouseUp(point, MouseButton.Left); }

        // The override runs before the class, the handlers of the elements around it after it, with one set of arguments.
        int clicks = 0; object? source = null; PointerPressedEventArgs? tunnelled = null; bool same = false, handled = false; Point inButton = default;
        button.Click += (_, _) => clicks++;
        panel.AddHandler(InputElement.PointerPressedEvent, (_, e) => tunnelled = e, RoutingStrategies.Tunnel);
        panel.AddHandler(InputElement.PointerPressedEvent, (_, e) => { same = ReferenceEquals(e, tunnelled); handled = e.Handled; source = e.Source; inButton = e.GetPosition(button); }, RoutingStrategies.Bubble, handledEventsToo: true);
        Click(At(button));
        Assert(button.Log.SequenceEqual(["press 1", "release Left"]), $"The overrides of the button run: {string.Join(", ", button.Log)}");
        Assert(clicks == 1, $"base.OnPointerPressed makes the button click, got {clicks}");
        Assert(same && handled, $"A route has one set of arguments, and the button handles it, got {tunnelled?.Source}, {same}, {handled}");
        Assert(source is Visual within && (ReferenceEquals(within, button) || within.GetVisualAncestors().Contains(button)), $"The source is in the button, got {source}");
        Assert(Math.Abs(inButton.X - 60) < 1 && Math.Abs(inButton.Y - 15) < 1, $"The position is in the button, got {inButton}");
        Assert(button.IsPointerOver && button.IsFocused && window.FocusManager.GetFocusedElement() == button, "The button is under the pointer and has the focus");
        button.CallsBase = false;
        Click(At(button));
        Assert(clicks == 1, "Without base.OnPointerPressed there is no click");
        button.CallsBase = true;
        button.Log.Clear();
        window.KeyPressQwerty(PhysicalKey.Enter, RawInputModifiers.None);
        window.KeyReleaseQwerty(PhysicalKey.Enter, RawInputModifiers.None);
        Assert(button.Log.SequenceEqual(["key Return"]) && clicks == 2, $"Enter clicks the button, got {clicks}: {string.Join(", ", button.Log)}");

        // What the user changes reaches the bindings.
        Click(At(box));
        box.CaretIndex = 1;
        window.KeyTextInput("bc");
        Assert(box.Text == "abc" && model.Name == "abc" && box.CaretIndex == 3, $"Typed text reaches the model, got {box.Text}, {model.Name}, {box.CaretIndex}");
        Click(At(check));
        Assert(check.IsChecked == true && model.IsOn == true, $"A check reaches the model, got {check.IsChecked}, {model.IsOn}");
        slider.Focus();
        window.KeyPressQwerty(PhysicalKey.ArrowRight, RawInputModifiers.None);
        Assert(slider.Value == 1 && model.Level == 1, $"A slider reaches the model, got {slider.Value}, {model.Level}");
        int selections = 0;
        list.SelectionChanged += (_, _) => selections++;
        var row = list.ContainerFromIndex(1)!;
        string seen = "nothing";
        list.AddHandler(InputElement.PointerPressedEvent, (_, e) => seen = $"{(e.Source as Visual)?.GetVisualAncestors().OfType<ListBoxItem>().FirstOrDefault()?.Content} of {e.Source}, handled {e.Handled}", handledEventsToo: true);
        Click(At(row));
        Assert(seen.StartsWith("two") && seen.EndsWith("handled True"), $"The second row handles a press at {At(row)}, got {seen}; rows at {string.Join(", ", list.GetRealizedContainers().Select(At))}");
        Assert(list.SelectedIndex == 1 && model.Index == 1 && (string?)list.SelectedItem == "two" && selections == 1, $"A selection reaches the model, got {list.SelectedIndex}, {model.Index}, {list.SelectedItem}, {selections}");
        model.Name = "z"; model.Level = 4; model.Index = 2;
        Assert(box.Text == "z" && slider.Value == 4 && list.SelectedIndex == 2, "The model reaches the elements");

        // A value FerroUI does not take comes back as the one it has.
        var pager = new PipsPager { NumberOfPages = 5, SelectedPageIndex = 3 };
        pager.SelectedPageIndex = -1;
        Assert(pager.SelectedPageIndex == 0, $"A page before the first is the first, got {pager.SelectedPageIndex}");
        pager.SelectedPageIndex = 9;
        Assert(pager.SelectedPageIndex == 4, $"A page after the last is the last, got {pager.SelectedPageIndex}");
        pager.NumberOfPages = 2;
        Assert(pager.SelectedPageIndex == 1, $"Fewer pages move the selected one, got {pager.SelectedPageIndex}");

        // A key binding runs.
        int run = 0;
        window.KeyBindings.Add(new KeyBinding { Gesture = new KeyGesture(Key.F5), Command = new InputCommand(() => run++) });
        window.KeyPress(Key.F5, RawInputModifiers.None, PhysicalKey.F5, null);
        Assert(run == 1, $"The key binding of the window runs once, got {run}");

        // An event .NET raises takes the same route.
        button.Log.Clear();
        button.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Enter });
        Assert(button.Log.SequenceEqual(["key Return"]) && clicks == 3, $"A raised key clicks the button, got {clicks}: {string.Join(", ", button.Log)}");

        // A class handler, a capture and a wheel.
        int wheels = 0;
        using (InputElement.PointerWheelChangedEvent.AddClassHandler<StackPanel>((_, e) => wheels += (int)e.Delta.Y, handledEventsToo: true))
            window.MouseWheel(At(button), new Vector(0, 2));
        Assert(wheels == 2, $"The class handler gets the wheel, got {wheels}");
        IPointer? captured = null; int lost = 0;
        var drag = new Border { Width = 50, Height = 20, Background = Brushes.Red };
        drag.PointerPressed += (_, e) => { captured = e.Pointer; e.Pointer.Capture(drag); };
        drag.PointerCaptureLost += (_, _) => lost++;
        panel.Children.Insert(0, drag);
        window.UpdateLayout();
        window.MouseDown(At(drag), MouseButton.Left);
        Assert(captured != null && ReferenceEquals(captured.Captured, drag), $"The border has the pointer, got {captured?.Captured}");
        window.MouseUp(At(drag), MouseButton.Left);
        Assert(captured!.Captured is null && lost == 1, $"The release gives the pointer back, got {captured.Captured}, {lost}");
        window.Close();
    }

    private sealed class InputCommand(Action run, Func<bool>? can = null) : System.Windows.Input.ICommand
    {
        public event EventHandler? CanExecuteChanged;
        public void Changed() => CanExecuteChanged?.Invoke(this, EventArgs.Empty);
        public bool CanExecute(object? parameter) => can?.Invoke() ?? true;
        public void Execute(object? parameter) => run();
    }

    private static void TestPopupsOpen()
    {
        var log = new List<string>();
        Border Box(string name)
        {
            var box = new Border { Width = 40, Height = 20, Background = Brushes.Red };
            box.AttachedToVisualTree += (_, _) => log.Add("+" + name);
            box.DetachedFromVisualTree += (_, _) => log.Add("-" + name);
            return box;
        }
        var flyout = new Flyout { Content = Box("flyout") };
        flyout.Opened += (_, _) => log.Add("opened"); flyout.Closed += (_, _) => log.Add("closed");
        var button = new Button { Content = "Open", Flyout = flyout };
        var combo = new ComboBox { ItemsSource = new[] { "a", "b", "c" }, SelectedIndex = 0 };
        int cuts = 0;
        var cut = new MenuItem { Header = "Cut", Command = new InputCommand(() => cuts++) };
        var area = new Border { Width = 200, Height = 40, Background = Brushes.Yellow, ContextMenu = new ContextMenu { Items = { cut } } };
        ToolTip.SetTip(area, Box("tip"));
        var popup = new Popup { Child = Box("popup"), PlacementTarget = area };
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { button, combo, area, popup } } };
        window.Show();
        void Click(Control control, MouseButton which = MouseButton.Left)
        {
            var point = control.TranslatePoint(new Point(control.Bounds.Width / 2, control.Bounds.Height / 2), window)!.Value;
            window.MouseMove(point); window.MouseDown(point, which); window.MouseUp(point, which);
            global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        }
        void Key(PhysicalKey key) { window.KeyPressQwerty(key, RawInputModifiers.None); global::Avalonia.Threading.Dispatcher.UIThread.RunJobs(); }

        Click(button);
        Assert(flyout.IsOpen && log.SequenceEqual(["+flyout", "opened"]), $"A click opens the flyout, got {flyout.IsOpen}: {string.Join(", ", log)}");
        Assert(TopLevel.GetTopLevel((Control)flyout.Content!) == window, "The content of the flyout is in the window");
        Key(PhysicalKey.Escape);
        Assert(!flyout.IsOpen && log.Contains("closed") && log.Contains("-flyout"), $"Escape closes the flyout, got {flyout.IsOpen}: {string.Join(", ", log)}");
        Click(combo);
        Assert(combo.IsDropDownOpen && combo.ContainerFromIndex(1) is ComboBoxItem, $"The drop-down has items, got {combo.IsDropDownOpen}, {combo.ContainerFromIndex(1)}");
        Key(PhysicalKey.ArrowDown); Key(PhysicalKey.Enter);
        Assert(combo.SelectedIndex == 1 && !combo.IsDropDownOpen, $"The keys select an item, got {combo.SelectedIndex}, {combo.IsDropDownOpen}");
        Click(area, MouseButton.Right);
        Assert(area.ContextMenu!.IsOpen && cut.IsAttachedToVisualTree(), $"The right button opens the menu, got {area.ContextMenu.IsOpen}");
        Key(PhysicalKey.ArrowDown); Key(PhysicalKey.Enter);
        Assert(cuts == 1 && !area.ContextMenu.IsOpen, $"The menu runs the command once and closes, got {cuts}, {area.ContextMenu.IsOpen}");
        log.Clear();
        ToolTip.SetIsOpen(area, true);
        Assert(log.Contains("+tip"), $"The tool tip shows its element, got {string.Join(", ", log)}");
        ToolTip.SetIsOpen(area, false);
        popup.IsOpen = true;
        Assert(popup.IsOpen && log.Contains("+popup"), $"The popup shows its child, got {string.Join(", ", log)}");
        popup.IsOpen = false;
        Assert(log.Contains("-popup"), $"The popup lets its child go, got {string.Join(", ", log)}");
        window.Close();
    }
}
