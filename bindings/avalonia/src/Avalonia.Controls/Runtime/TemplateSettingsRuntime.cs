#nullable enable
// The values a template reads of a control, which FerroUI computes, and the parts of a calendar it fills.
using System;
using System.Globalization;
using System.Linq;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls.Primitives
{
    public partial class TemplatedControl
    {
        /// <summary>Reads the values FerroUI has for the template of this control, and hears of it when they change.</summary>
        private protected unsafe double[] ReadSettings(bool isFirst)
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return [];
            if (isFirst) FerroImports.WatchTemplateSettings(EnsureElement(handle));
            var values = new double[FerroImports.TemplateSettings(handle, null, 0)];
            fixed (double* v = values) FerroImports.TemplateSettings(handle, v, values.Length);
            return values;
        }
    }

    public sealed partial class CalendarItem
    {
        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            foreach (var name in new[] { "PART_MonthView", "PART_YearView" })
                if (e.NameScope.Find(name) is Panel part)
                {
                    part.WatchFilling();
                    if (name == "PART_MonthView") SetTitles(part);
                }
            (e.NameScope.Find("PART_HeaderButton") as ContentControl)?.WatchContent();
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DayTitleTemplateProperty) SetPartTemplate(2, DayTitleTemplate, 7);
        }

        /// <summary>The names of the days, as data of what the template of a title made.</summary>
        private void SetTitles(Panel month)
        {
            var format = CultureInfo.CurrentCulture.DateTimeFormat;
            var first = (TemplatedParent as Calendar)?.FirstDayOfWeek ?? format.FirstDayOfWeek;
            foreach (var (title, index) in month.Children.TakeWhile(child => child is not CalendarDayButton).Select((child, index) => (child, index)))
                title.DataContext = format.ShortestDayNames[((int)first + index) % 7];
        }
    }

    public partial class PipsPagerTemplateSettings
    {
        public AvaloniaList<int> Pips { get; } = new();
    }

    public partial class DateTimePickerPanel
    {
        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            WatchFilling();
        }
    }
}

namespace Avalonia.Controls
{
    public partial class SplitView
    {
        private SplitViewTemplateSettings? _settings;

        public SplitViewTemplateSettings TemplateSettings
        {
            get
            {
                if (_settings is null)
                {
                    _settings = new SplitViewTemplateSettings();
                    Read(isFirst: true);
                }
                return _settings;
            }
        }

        internal override void OnMade(int what)
        {
            base.OnMade(what);
            if (what == 1) Read(isFirst: false);
        }

        private void Read(bool isFirst)
        {
            if (ReadSettings(isFirst) is not [var width, var height, var column, var columnUnit, var row, var rowUnit]) return;
            _settings!.SetCurrentValue(SplitViewTemplateSettings.ClosedPaneWidthProperty, width);
            _settings.SetCurrentValue(SplitViewTemplateSettings.ClosedPaneHeightProperty, height);
            _settings.SetCurrentValue(SplitViewTemplateSettings.PaneColumnGridLengthProperty, new GridLength(column, (GridUnitType)(int)columnUnit));
            _settings.SetCurrentValue(SplitViewTemplateSettings.PaneRowGridLengthProperty, new GridLength(row, (GridUnitType)(int)rowUnit));
        }
    }

    public partial class ProgressBar
    {
        private ProgressBarTemplateSettings? _settings;

        public ProgressBarTemplateSettings TemplateSettings
        {
            get
            {
                if (_settings is null)
                {
                    _settings = new ProgressBarTemplateSettings();
                    Read(isFirst: true);
                }
                return _settings;
            }
        }

        internal override void OnMade(int what)
        {
            base.OnMade(what);
            if (what == 1) Read(isFirst: false);
        }

        private void Read(bool isFirst)
        {
            if (ReadSettings(isFirst) is not [var width, var width2, var start, var end, var start2, var end2, var from, var to]) return;
            (_settings!.ContainerWidth, _settings.Container2Width) = (width, width2);
            (_settings.ContainerAnimationStartPosition, _settings.ContainerAnimationEndPosition) = (start, end);
            (_settings.Container2AnimationStartPosition, _settings.Container2AnimationEndPosition) = (start2, end2);
            (_settings.IndeterminateStartingOffset, _settings.IndeterminateEndingOffset) = (from, to);
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears("SelectedPageIndex")]
    public partial class PipsPager
    {
        private PipsPagerTemplateSettings? _settings;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == SelectedPageIndexProperty) RaiseEvent(new PipsPagerSelectedIndexChangedEventArgs(change.GetOldValue<int>(), change.GetNewValue<int>()));
        }

        public PipsPagerTemplateSettings TemplateSettings
        {
            get
            {
                if (_settings is null)
                {
                    _settings = new PipsPagerTemplateSettings();
                    Read(isFirst: true);
                }
                return _settings;
            }
        }

        internal override void OnMade(int what)
        {
            base.OnMade(what);
            if (what == 1) Read(isFirst: false);
        }

        private void Read(bool isFirst)
        {
            var pips = ReadSettings(isFirst);
            while (_settings!.Pips.Count > pips.Length) _settings.Pips.RemoveAt(_settings.Pips.Count - 1);
            while (_settings.Pips.Count < pips.Length) _settings.Pips.Add((int)pips[_settings.Pips.Count]);
        }
    }
}
