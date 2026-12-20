#nullable enable
using System;
using System.Linq;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    // FerroUI picks; what .NET tells of it follows the property that has it.

    public partial class DatePicker
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == SelectedDateProperty) OnSelectedDateChanged(this, new(change.GetOldValue<DateTimeOffset?>(), change.GetNewValue<DateTimeOffset?>()));
        }

        protected virtual void OnSelectedDateChanged(object? sender, DatePickerSelectedValueChangedEventArgs e) => SelectedDateChanged?.Invoke(sender, e);
    }

    public partial class TimePicker
    {
        /// <summary>The culture decides which clock it is.</summary>
        public TimePicker() => ClockIdentifierProperty.ReadBack(this);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == SelectedTimeProperty) OnSelectedTimeChanged(change.GetOldValue<TimeSpan?>(), change.GetNewValue<TimeSpan?>());
        }

        protected virtual void OnSelectedTimeChanged(TimeSpan? oldTime, TimeSpan? newTime) => SelectedTimeChanged?.Invoke(this, new(oldTime, newTime));
    }

    public partial class CalendarDatePicker
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != SelectedDateProperty) return;
            object[] before = change.OldValue is DateTime old ? [old] : [], now = change.NewValue is DateTime date ? [date] : [];
            SelectedDateChanged?.Invoke(this, new SelectionChangedEventArgs(Primitives.SelectingItemsControl.SelectionChangedEvent, before, now));
        }
    }

    public partial class CalendarDateChangedEventArgs
    {
        internal CalendarDateChangedEventArgs(DateTime? removedDate, DateTime? addedDate) => (RemovedDate, AddedDate) = (removedDate, addedDate);
    }

    [FerroHears("DisplayDate", "DisplayMode")]
    public partial class Calendar
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DisplayDateProperty) DisplayDateChanged?.Invoke(this, new(change.GetOldValue<DateTime>(), change.GetNewValue<DateTime>()));
            else if (change.Property == DisplayModeProperty) DisplayModeChanged?.Invoke(this, new(change.GetOldValue<CalendarMode>(), change.GetNewValue<CalendarMode>()));
        }
    }
}
