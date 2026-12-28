using System;
using System.Globalization;
using System.Threading;
using Avalonia.Automation.Peers;
using Avalonia.Controls;
using Avalonia.Media;
using Calendar = Avalonia.Controls.Calendar;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    /// <summary>FerroUI writes and reads with the culture its thread has now: one that is set in the middle of a job, with conventions of its own, and the one
    /// before again. A culture of another thread is that thread's alone.</summary>
    private static void TestCulture()
    {
        var before = CultureInfo.CurrentCulture;
        var day = new DateTime(2026, 5, 7);
        var peer = ControlAutomationPeer.CreatePeerForElement(new Calendar { SelectedDate = day }) as CalendarAutomationPeer;
        var own = (CultureInfo)CultureInfo.GetCultureInfo("en-GB").Clone();
        (own.DateTimeFormat.ShortDatePattern, own.DateTimeFormat.DateSeparator, own.NumberFormat.NumberDecimalSeparator) = ("yyyy/dd/MM", "_", ";");
        // A box without conventions of its own follows the culture, and has the text of its number from when it is in a window.
        var box = new NumericUpDown { FormatString = "0.0", NumberFormat = null };
        var window = new Window { Content = box };
        window.Show();
        void Check(CultureInfo culture, string when)
        {
            box.Value = null;
            box.Value = 1.5m;
            string number = box.Text ?? "";
            Assert(peer?.Value == day.ToString(culture) && number == 1.5m.ToString("0.0", culture), $"{when}, {culture.Name}: {peer?.Value} and {number}, not {day.ToString(culture)} and {1.5m.ToString("0.0", culture)}");
        }
        try
        {
            foreach (var culture in new[] { CultureInfo.GetCultureInfo("en-GB"), CultureInfo.GetCultureInfo("en-US"), CultureInfo.GetCultureInfo("de-DE"), own, before, CultureInfo.GetCultureInfo("de-DE") })
            {
                CultureInfo.CurrentCulture = culture;
                Check(culture, "In the middle of a job");
            }
            // What is read has it too.
            box.Text = "2,5";
            Assert(box.Value == 2.5m, $"A number is read as the culture has it: {box.Value}");

            // It tells FerroUI of its culture with this, and has the conventions asked for.
            string there = "";
            var thread = new Thread(() =>
            {
                CultureInfo.CurrentCulture = own;
                there = new HsvColor(1, 120, .5, .5).ToString("V", CultureInfo.CurrentCulture) + day.ToString("d", null);
            });
            thread.Start();
            thread.Join();
            Assert(there.EndsWith("2026_07_05", StringComparison.Ordinal), $"The other thread has its own: {there}");
            Check(CultureInfo.CurrentCulture, "After another thread has set its own");
        }
        finally
        {
            window.Close();
            CultureInfo.CurrentCulture = before;
        }
        Check(before, "At the end");
    }
}
