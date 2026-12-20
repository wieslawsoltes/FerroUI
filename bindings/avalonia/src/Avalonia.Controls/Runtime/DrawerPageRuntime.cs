#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

namespace Avalonia.Platform
{
#pragma warning disable CS8714
}

namespace Avalonia.Controls
{
    public partial class DrawerClosingEventArgs
    {
        internal override bool IsCanceled => Cancel;
        protected internal DrawerClosingEventArgs() { }
    }

    /// <summary>FerroUI keeps the page within the safe area, tells it what happens and gives it the button for going back.</summary>
    public partial class PageNavigationHost
    {
        protected override Type StyleKeyOverride => typeof(ContentControl);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == PageProperty) SetCurrentValue(ContentProperty, change.NewValue);
        }
    }

    /// <summary>FerroUI shows the two bars, and keeps them and the content within the safe area.</summary>
    public partial class ContentPage
    {
        protected override Type StyleKeyOverride => typeof(ContentPage);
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

