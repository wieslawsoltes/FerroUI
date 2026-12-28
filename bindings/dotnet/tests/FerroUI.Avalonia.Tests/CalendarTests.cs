using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Interactivity;
using Avalonia.Styling;

namespace FerroUI.Avalonia.Tests;

/// <summary>The dates of a calendar are FerroUI's: the lists of .NET have the same ones, and what is refused is not in them.</summary>
internal static partial class Program
{
    private static void TestDatesOfCalendars()
    {
        var day = new DateTime(2020, 5, 10);
        var changes = new List<string>();
        var calendar = new Calendar { SelectionMode = CalendarSelectionMode.SingleRange, DisplayDate = day };
        Assert(ReferenceEquals(calendar.SelectedDates, calendar.SelectedDates) && calendar.SelectedDates.Count == 0, "a new calendar has dates, or another list each time");
        calendar.SelectedDatesChanged += (sender, e) => changes.Add($"{ReferenceEquals(sender, calendar)} -{e.RemovedItems.Count}+{e.AddedItems.Count} {(e.AddedItems.Count > 0 ? ((DateTime)e.AddedItems[0]!).Day : 0)}");
        var actions = new List<NotifyCollectionChangedAction>();
        calendar.SelectedDates.CollectionChanged += (_, e) => actions.Add(e.Action);

        calendar.SelectedDate = day;
        Assert(calendar.SelectedDates.SequenceEqual([day]) && changes.SequenceEqual(["True -0+1 10"]), $"a selected date gives {calendar.SelectedDates.Count} dates and {string.Join(", ", changes)}");
        changes.Clear();
        calendar.SelectedDates.AddRange(day, day.AddDays(4));
        Assert(calendar.SelectedDates.Count == 5 && calendar.SelectedDates[4] == day.AddDays(4) && changes.Count == 1, $"a range has {calendar.SelectedDates.Count} dates and gave {changes.Count} events");
        // Another date begins another range, whatever the place it was to go to.
        calendar.SelectedDates.Add(day.AddDays(20));
        Assert(calendar.SelectedDates.SequenceEqual([day.AddDays(20)]) && calendar.SelectedDate == day.AddDays(20), $"another range has {calendar.SelectedDates.Count} dates");
        Assert(actions.Contains(NotifyCollectionChangedAction.Reset) && actions[^1] == NotifyCollectionChangedAction.Add, "the list did not say what changed");
        calendar.SelectedDates.Clear();
        Assert(calendar.SelectedDate is null && calendar.SelectedDates.Count == 0, "a list without dates leaves a date selected");

        calendar.SelectionMode = CalendarSelectionMode.MultipleRange;
        foreach (int at in new[] { 1, 2, 2, 3 }) calendar.SelectedDates.Add(day.AddDays(at));
        Assert(calendar.SelectedDates.Count == 3, "a date is there twice");
        calendar.SelectedDates.RemoveAt(0);
        calendar.SelectedDates[1] = day.AddDays(9);
        Assert(calendar.SelectedDates.SequenceEqual([day.AddDays(2), day.AddDays(9)]) && calendar.SelectedDate == day.AddDays(2), $"the dates are {string.Join(", ", calendar.SelectedDates)}");
        calendar.SelectionMode = CalendarSelectionMode.SingleDate;
        calendar.SelectedDates.Add(day);
        Assert(Refuses<InvalidOperationException>(() => calendar.SelectedDates.Add(day.AddDays(1))) && calendar.SelectedDates.SequenceEqual([day]), "a calendar with one date took another");

        TestBlackoutDates(calendar, day);
        TestDatesOfPickers(day);
    }

    private static void TestBlackoutDates(Calendar calendar, DateTime day)
    {
        var range = new CalendarDateRange(day.AddDays(8), day.AddDays(5));
        Assert(range.Start == day.AddDays(8) && range.End == day.AddDays(8), $"a range that ends before it starts is from {range.Start} to {range.End}");
        range = new CalendarDateRange(day.AddDays(5), day.AddDays(8));
        Assert(new CalendarDateRange(day) is { } one && one.Start == day && one.End == day, "a range of a day is another one");

        var blackout = calendar.BlackoutDates;
        blackout.Add(range);
        Assert(ReferenceEquals(blackout, calendar.BlackoutDates) && ReferenceEquals(blackout[0], range), "the range in the list is another object");
        Assert(blackout.Contains(day.AddDays(6)) && !blackout.Contains(day.AddDays(4)) && blackout.Contains(day.AddDays(8), day.AddDays(5)) && !blackout.Contains(day, day.AddDays(5)), "the list has other days");
        Assert(blackout.ContainsAny(new(day, day.AddDays(5))) && !blackout.ContainsAny(new(day, day.AddDays(4))), "the list has days of another range");
        // The property has the value before the calendar refuses it; the dates that are selected stay.
        Assert(Refuses<ArgumentOutOfRangeException>(() => calendar.SelectedDate = day.AddDays(6)) && calendar.SelectedDate == day.AddDays(6) && calendar.SelectedDates.SequenceEqual([day]), "a day that is not to be selected was");
        Assert(Refuses<ArgumentOutOfRangeException>(() => blackout.Add(new(day))) && blackout.Count == 1, "the selected day can not be selected");
        blackout[0] = new(day.AddDays(1));
        Assert(blackout.Count == 1 && !blackout.Contains(day.AddDays(6)), "the range that was replaced is there");
        blackout.Clear();
        Assert(Refuses<ArgumentOutOfRangeException>(blackout.AddDatesInPast) && blackout.Count == 0, "the selected day is one of the days before today");
        calendar.SelectedDates.Clear();
        blackout.AddDatesInPast();
        Assert(blackout.Contains(DateTime.Today.AddDays(-1)) && !blackout.Contains(DateTime.Today), "the days before today are others");
    }

    private static void TestDatesOfPickers(DateTime day)
    {
        var picker = new CalendarDatePicker { SelectedDateFormat = CalendarDatePickerFormat.Custom, CustomDateFormatString = "yyyy-MM-dd", DisplayDate = day };
        var window = new Window { Content = picker, Width = 200, Height = 100 };
        window.Show();
        Assert(picker.BlackoutDates is { } dates && ReferenceEquals(dates, picker.BlackoutDates), "a picker has no days that can not be selected, or others each time");
        picker.BlackoutDates!.Add(new(day));
        CalendarDatePickerDateValidationErrorEventArgs? wrong = null;
        bool throws = false;
        picker.DateValidationError += (_, e) => (wrong, e.ThrowException) = (e, throws);
        picker.Text = "no date";
        Assert(wrong is { Text: "no date", Exception: FormatException } && picker.SelectedDate is null, $"a text that is no date gave {wrong?.Exception.GetType().Name}");
        picker.Text = "2020-05-10";
        Assert(wrong is { Text: "2020-05-10", Exception: ArgumentOutOfRangeException } && picker.SelectedDate is null, $"a day that can not be selected gave {wrong?.Text}");
        throws = true;
        Exception? thrown = null;
        try { picker.Text = "none either"; } catch (FormatException e) { thrown = e; }
        Assert(thrown != null && ReferenceEquals(thrown, wrong!.Exception), "the error a handler wants thrown was not");
        window.Close();

        int spins = 0;
        var own = new SpinningNumber { Value = 1 };
        own.Spinned += (_, e) => spins += e.Direction == SpinDirection.Increase ? 1 : 10;
        own.Turn(SpinDirection.Decrease);
        Assert(spins == 10 && own.Value == 0, $"a number that was turned is {own.Value}, and its event gave {spins}");
    }

    /// <summary>Dates and times are numbers on both sides: a property has the kind of a date and its distance from UTC, whoever gave it.</summary>
    private static void TestDatesAndTimes()
    {
        var date = new DateTimeOffset(2024, 2, 29, 13, 5, 0, TimeSpan.FromMinutes(-570));
        var picker = new DatePicker { MinYear = date.AddYears(-1), SelectedDate = date };
        Assert(picker.SelectedDate is { } chosen && chosen.EqualsExact(date) && picker.MinYear.EqualsExact(date.AddYears(-1)), $"a picker has {picker.SelectedDate:o} from {picker.MinYear:o}");
        var changes = new List<string>();
        picker.SelectedDateChanged += (_, e) => changes.Add($"{e.OldDate:yyyy-MM-dd zzz} {e.NewDate:yyyy-MM-dd zzz}");
        picker.Clear();
        Assert(picker.SelectedDate is null && changes.SequenceEqual(["2024-02-29 -09:30 "]), $"a picker that was cleared has {picker.SelectedDate} and said {string.Join(", ", changes)}");

        foreach (var kind in new[] { DateTimeKind.Unspecified, DateTimeKind.Utc, DateTimeKind.Local })
        {
            var calendar = new Calendar { DisplayDate = new(2020, 1, 1, 0, 0, 0, kind), DisplayDateEnd = DateTime.MaxValue.Date };
            Assert(calendar.DisplayDate.Kind == kind && calendar.DisplayDate == new DateTime(2020, 1, 1) && calendar.DisplayDateEnd == DateTime.MaxValue.Date && calendar.DisplayDateStart is null, $"a {kind} date is {calendar.DisplayDate:o}");
        }

        var style = new Style(x => x.OfType<TimePicker>()) { Setters = { new Setter(TimePicker.SelectedTimeProperty, new TimeSpan(3, 30, 0)) } };
        var (time, box, late) = (new TimePicker(), new AutoCompleteBox { MinimumPopulateDelay = TimeSpan.FromTicks(1_234_567) }, new LateControl { Since = date.UtcDateTime });
        var window = new Window { Styles = { style }, Content = new StackPanel { Children = { time, box, late } }, Width = 300, Height = 200 };
        window.Show();
        Assert(time.SelectedTime == new TimeSpan(3, 30, 0) && box.MinimumPopulateDelay.Ticks == 1_234_567, $"a style gives {time.SelectedTime}, and a delay is {box.MinimumPopulateDelay}");
        time.SelectedTime = TimeSpan.FromMinutes(61);
        Assert(time.SelectedTime == TimeSpan.FromMinutes(61) && late.Since == date.UtcDateTime && late.Since!.Value.Kind == DateTimeKind.Utc && late.Wait == TimeSpan.FromSeconds(-2), $"a time is {time.SelectedTime}, a class has {late.Since:o} and {late.Wait}");
        late.Bind(LateControl.WaitProperty, new Binding(nameof(TimePicker.SelectedTime)) { Source = time });
        time.Clear();
        time.SelectedTime = TimeSpan.FromHours(5);
        Assert(late.Wait == TimeSpan.FromHours(5), $"a bound time is {late.Wait}");
        window.Close();
    }

    private sealed class LateControl : Control
    {
        public static readonly StyledProperty<DateTime?> SinceProperty = AvaloniaProperty.Register<LateControl, DateTime?>(nameof(Since));
        public static readonly StyledProperty<TimeSpan> WaitProperty = AvaloniaProperty.Register<LateControl, TimeSpan>(nameof(Wait), TimeSpan.FromSeconds(-2));
        public DateTime? Since { get => GetValue(SinceProperty); set => SetValue(SinceProperty, value); }
        public TimeSpan Wait { get => GetValue(WaitProperty); set => SetValue(WaitProperty, value); }
    }

    private sealed class SpinningNumber : NumericUpDown
    {
        protected override Type StyleKeyOverride => typeof(NumericUpDown);
        public void Turn(SpinDirection direction) => OnSpin(new SpinEventArgs(Spinner.SpinEvent, direction));
    }
}
