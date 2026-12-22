#nullable enable
using System;

namespace Avalonia.Controls
{
    public partial class DrawerClosingEventArgs
    {
        protected internal DrawerClosingEventArgs() { }
    }

    /// <summary>FerroUI keeps the page within the safe area, tells it what happens and gives it the button for going back.</summary>
    public partial class PageNavigationHost
    {

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == PageProperty) SetCurrentValue(ContentProperty, change.NewValue);
        }
    }

    public partial class ToolTip
    {
        public static void SetIsOpen(Control element, bool value)
        {
            if (value && element.TemplatedParent != null && GetTip(element) is StyledElement tipSe && tipSe.TemplatedParent == null)
                tipSe.TemplatedParent = element.TemplatedParent;
            element.SetValue(IsOpenProperty, value);
        }
    }
}

