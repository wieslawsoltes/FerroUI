#nullable enable
// The values a template reads of a control, which FerroUI computes, and the parts of a calendar it fills.

namespace Avalonia.Controls.Primitives
{
    public sealed partial class CalendarItem
    {
        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            // The names of the days FerroUI gave the titles, as data of what the template of a title made.
            if (e.NameScope.Find("PART_MonthView") is Panel month)
                foreach (var title in month.Children.TakeWhile(static child => child is not CalendarDayButton)) title.DataContext = NativeResources.Own(title, DataContextProperty.FerroPropertyId);
            if (e.NameScope.Find("PART_HeaderButton") is not ContentControl heading) return;
            ContentControl.ContentProperty.ReportOf(heading);
            ContentControl.ContentProperty.ReadBack(heading);
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DayTitleTemplateProperty) SetPartTemplate(2, DayTitleTemplate, 7);
        }
    }

    public unsafe partial class PipsPagerTemplateSettings
    {
        public AvaloniaList<int> Pips { get; } = new();

        private protected override void OnTaken()
        {
            FerroElementBridge.Attach(FerroHandle, Weak, 0);
            FerroNative.Check(FerroImports.WatchPips((void*)NativeAddress));
            ElementMade(1);
        }

        /// <summary>The list has the numbers of the pages, which are one after the other.</summary>
        internal override void ElementMade(int what)
        {
            var pips = new int[FerroImports.Pips((void*)NativeAddress, null, 0)];
            fixed (int* first = pips) FerroImports.Pips((void*)NativeAddress, first, pips.Length);
            if (Pips.Count > pips.Length) Pips.RemoveRange(pips.Length, Pips.Count - pips.Length);
            else Pips.AddRange(pips[Pips.Count..]);
        }
    }
}

namespace Avalonia.Controls
{
    public partial class ProgressBar
    {
        public partial class ProgressBarTemplateSettings
        {
            private protected override void OnTaken()
            {
                foreach (var property in AvaloniaPropertyRegistry.Instance.GetRegisteredDirect(GetType()))
                {
                    property.ReportOf(this);
                    property.ReadBack(this);
                }
            }
        }
    }

    public partial class PipsPager
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == SelectedPageIndexProperty) RaiseEvent(new PipsPagerSelectedIndexChangedEventArgs(change.GetOldValue<int>(), change.GetNewValue<int>()));
        }
    }
}
