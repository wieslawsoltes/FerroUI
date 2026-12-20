#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Windows.Input;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using FerroUI.Abi.Avalonia_Controls;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>What few controls have (<see cref="ElementExtra"/>).</summary>
        private sealed class ControlExtra
        {
            public CommandLink? Command;
            public ToolTip? ToolTip;
            public Dictionary<int, PartTemplate?>? PartTemplates;
            public Templates.DataTemplates? DataTemplates;
        }

        private ControlExtra? OfControl => _extra?.OfControl as ControlExtra;
        private ControlExtra MakeOfControl() => (ControlExtra)(Extra.OfControl ??= new ControlExtra());

        private CommandLink? _command { get => OfControl?.Command; set => MakeOfControl().Command = value; }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Action<SizeChangedEventArgs>)OnSizeChanged) ? FerroHooks.Bounds : 0);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == BoundsProperty) OnBoundsChanged(change);
            if (_command != null || change.Property.PropertyType == typeof(ICommand)) OnCommandChanged(change);
            if (change.Property == ToolTip.TipProperty) WatchToolTip();
            if (change.Property == FocusAdornerProperty) SetPartTemplate(3, FocusAdorner, 1);
        }

        private static bool s_areToolTipsWatched;
        private ToolTip? _toolTip { get => OfControl?.ToolTip; set => MakeOfControl().ToolTip = value; }

        private void WatchToolTip()
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            EnsureElement(handle);
            if (s_areToolTipsWatched) return;
            s_areToolTipsWatched = true;
            FerroImports.WatchToolTips();
        }

        internal override void OnMade(int what)
        {
            base.OnMade(what);
            // The tip is open: the styles of .NET are for it too.
            if (what != 3 || Existing(FerroImports.ToolTip(FerroHandle), static () => new ToolTip(), hasLook: false) is not { } tip || ReferenceEquals(tip, _toolTip) || tip.Parent != null) return;
            _toolTip = tip;
            AdoptLogicalChild(tip);
            tip.WatchContent();
            tip.ApplyStyling();
        }

        /// <summary>The command of a control that has one: FerroUI runs it, and asks whether it can run.</summary>
        private void OnCommandChanged(AvaloniaPropertyChangedEventArgs change)
        {
            if (this is not ICommandSource) return;
            if (change.Property.PropertyType == typeof(ICommand))
            {
                _command?.Dispose();
                _command = change.NewValue is ICommand command ? new CommandLink(this, command) : null;
                FerroElementBridge.SetCommand(EnsureElement(), _command != null);
            }
            else if (change.Property.Name == nameof(ICommandSource.CommandParameter))
            {
                FerroElementBridge.SetCommand(FerroHandle, true);
            }
        }

        internal override bool ElementCommand(bool execute)
        {
            if (this is not ICommandSource { Command: { } command } source) return true;
            if (!execute) return command.CanExecute(source.CommandParameter);
            command.Execute(source.CommandParameter);
            return true;
        }

        /// <summary>Hears a command that lives longer than the control without keeping the control alive.</summary>
        private sealed class CommandLink : IDisposable
        {
            private readonly WeakReference<Control> _control;
            private readonly ICommand _command;

            public CommandLink(Control control, ICommand command)
            {
                (_control, _command) = (new(control), command);
                command.CanExecuteChanged += OnCanExecuteChanged;
            }

            private void OnCanExecuteChanged(object? sender, EventArgs e)
            {
                if (!_control.TryGetTarget(out var control)) { Dispose(); return; }
                if (control.CheckAccess()) FerroElementBridge.SetCommand(control.FerroHandle, true);
                else control.Dispatcher.Post(() => { if (ReferenceEquals(control._command, this)) FerroElementBridge.SetCommand(control.FerroHandle, true); });
            }

            public void Dispose() => _command.CanExecuteChanged -= OnCanExecuteChanged;
        }
    }

    public partial class Control
    {
        /// <summary>The elements in a list FerroUI has of the control, each with a reference for the caller
        /// (<see cref="FerroImports.Elements"/>).</summary>
        private protected unsafe ulong[] ElementsOf(int list)
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return [];
            var handles = new ulong[FerroImports.Elements(handle, list, null, 0)];
            fixed (ulong* elements = handles) FerroImports.Elements(handle, list, elements, handles.Length);
            return handles;
        }

        private Dictionary<int, PartTemplate?>? _partTemplates { get => OfControl?.PartTemplates; set => MakeOfControl().PartTemplates = value; }

        /// <summary>Gives FerroUI a template it builds parts of this control with (<see cref="FerroElementBridge.SetPartTemplate"/>).
        /// FerroUI alone has them in its tree, so the control keeps the last <paramref name="most"/> of them.</summary>
        internal void SetPartTemplate(int kind, ITemplate<Control>? template, int most)
        {
            var part = template is null ? null : new PartTemplate(template, most);
            (_partTemplates ??= [])[kind] = part;
            FerroElementBridge.SetPartTemplate(EnsureElement(), kind, part);
        }

        private sealed class PartTemplate(ITemplate<Control> template, int most) : ITemplate<Control>
        {
            private readonly Queue<Control> _built = new();

            public Control Build()
            {
                var part = template.Build();
                _built.Enqueue(part);
                if (_built.Count > most) _built.Dequeue();
                return part;
            }

            object? Avalonia.Styling.ITemplate.Build() => Build();
        }
    }

    /// <summary>FerroUI opens the menu where it belongs; <see cref="Open(Control)"/> does it from code.</summary>
    public partial class ContextMenu
    {
        public void Open(Control? control) => FerroElementBridge.ShowFlyout(EnsureElement(), control?.EnsureElement() ?? 0, false);
        public override void Open() => Open(null);
        public override void Close() => FerroElementBridge.HideFlyout(FerroHandle, true);
    }

    public partial class Spinner
    {
        static Spinner()
        {
            InputElement.SpinArgs = static (direction, wheel) => new SpinEventArgs((SpinDirection)direction, wheel);
            InputElement.SpinOf = static e => e is SpinEventArgs spin ? ((int)spin.Direction, spin.UsingMouseWheel ? 1 : 0) : default;
            RouteInput(FerroInput.Spin, SpinEvent);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class Thumb
    {
        static Thumb()
        {
            RouteInput(FerroInput.DragStarted, DragStartedEvent);
            RouteInput(FerroInput.DragDelta, DragDeltaEvent);
            RouteInput(FerroInput.DragCompleted, DragCompletedEvent);
        }
    }
}

namespace Avalonia.Controls
{
    public partial class WindowIcon : IFerroOwned
    {
        private readonly Media.Imaging.Bitmap _bitmap;
        private FerroOwned? _made;

        public WindowIcon(Media.Imaging.Bitmap bitmap) => _bitmap = bitmap;
        ulong IFerroOwned.FerroHandle => (_made ??= new(FerroImports.IconOf(_bitmap.FerroHandle))).Handle;
        public WindowIcon(string fileName) : this(new Media.Imaging.Bitmap(fileName)) { }
        public WindowIcon(System.IO.Stream stream) : this(new Media.Imaging.Bitmap(stream)) { }
        public void Save(System.IO.Stream stream) => _bitmap.Save(stream);
    }
}

namespace Avalonia.Controls
{
    public partial class ThemeVariantScope
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == RequestedThemeVariantProperty) SetLocalThemeVariant(RequestedThemeVariant);
        }
    }
}

namespace Avalonia.Controls
{
    public partial class MenuFlyout
    {
        private Classes? _flyoutPresenterClasses;

        public Classes FlyoutPresenterClasses => _flyoutPresenterClasses ??= new Classes();

        [global::Avalonia.Metadata.Content]
        public ItemCollection Items { get; } = new();

        protected override Control CreatePresenter()
        {
            return new MenuFlyoutPresenter
            {
                ItemsSource = Items,
                [!ItemsControl.ItemTemplateProperty] = this[!ItemTemplateProperty],
                [!ItemsControl.ItemContainerThemeProperty] = this[!ItemContainerThemeProperty],
            };
        }

        protected override void OnOpening(System.ComponentModel.CancelEventArgs args)
        {
            DressPresenter(_flyoutPresenterClasses, FlyoutPresenterTheme);
            base.OnOpening(args);
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == ItemsSourceProperty) Items.SetItemsSource(ItemsSource);
        }
    }
}


namespace Avalonia.Controls.Primitives
{
    public partial class AccessText
    {
        internal static unsafe string? RemoveAccessKeyMarker(string? text)
        {
            var given = System.Text.Encoding.UTF8.GetBytes(text ?? string.Empty);
            byte* room = stackalloc byte[256];
            var made = new FerroBound.Text(room, 256);
            byte present = 1;
            int status;
            fixed (byte* start = given)
                do status = FerroAbi.ferro_access_text_remove_access_key_marker(text != null ? (byte)1 : (byte)0, start, given.Length, made.Room, made.Size, made.Length, &present);
                while (made.Grow(status));
            FerroAbi.Check(status);
            return present != 0 ? made.Take() : null;
        }
    }
}
