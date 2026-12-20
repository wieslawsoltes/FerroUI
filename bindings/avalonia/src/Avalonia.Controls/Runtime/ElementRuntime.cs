#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Windows.Input;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private CommandLink? _command;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (_command != null || change.Property.PropertyType == typeof(ICommand)) OnCommandChanged(change);
            if (change.Property == ToolTip.TipProperty) WatchToolTip();
            if (change.Property == FocusAdornerProperty) SetPartTemplate(3, FocusAdorner, 1);
        }

        private static bool s_areToolTipsWatched;
        private ToolTip? _toolTip;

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

        private Dictionary<int, PartTemplate?>? _partTemplates;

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
        public override void Close() => FerroElementBridge.HideFlyout(FerroHandle);
    }

    public partial class SizeChangedEventArgs
    {
        public bool HeightChanged => PreviousSize.Height != NewSize.Height;
        public bool WidthChanged => PreviousSize.Width != NewSize.Width;
    }

    public partial class RefreshRequestedEventArgs
    {
        private readonly RefreshCompletionDeferral _deferral;

        public RefreshRequestedEventArgs(Action deferredAction, Avalonia.Interactivity.RoutedEvent routedEvent)
            : this(new RefreshCompletionDeferral(deferredAction), routedEvent) { }

        public RefreshRequestedEventArgs(RefreshCompletionDeferral completionDeferral, Avalonia.Interactivity.RoutedEvent routedEvent)
            : base(routedEvent) => _deferral = completionDeferral;

        public RefreshCompletionDeferral GetDeferral() => _deferral;
    }

    public partial class Spinner
    {
        static Spinner()
        {
            InputElement.SpinArgs = static (direction, wheel) => new SpinEventArgs((SpinDirection)direction, wheel);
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
    public partial class WindowIcon : Media.INativeIcon
    {
        private readonly Media.Imaging.Bitmap _bitmap;

        public WindowIcon(Media.Imaging.Bitmap bitmap) => _bitmap = bitmap;
        public WindowIcon(string fileName) : this(new Media.Imaging.Bitmap(fileName)) { }
        public WindowIcon(System.IO.Stream stream) : this(new Media.Imaging.Bitmap(stream)) { }

        Media.Imaging.Bitmap Media.INativeIcon.Bitmap => _bitmap;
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
            if (_flyoutPresenterClasses != null) SetPresenterClasses(Popup.Child, _flyoutPresenterClasses);
            if (FlyoutPresenterTheme is { } theme && Popup.Child is { } presenter) presenter.Theme = theme;
            base.OnOpening(args);
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == ItemsSourceProperty) Items.SetItemsSource(ItemsSource);
        }
    }
}

namespace Avalonia.Controls.Templates
{
    public static partial class DataTemplateExtensions
    {
        public static IDataTemplate? FindDataTemplate(this Control control, object? data, IDataTemplate? primary = null)
            => primary?.Match(data!) == true ? primary : Presenters.ContentPresenter.FindDataTemplate(control, data!);
    }

    public partial class FuncTreeDataTemplate
    {
        private readonly Func<object, System.Collections.IEnumerable>? _children;

        public FuncTreeDataTemplate(Type type, Func<object?, INameScope, Control?> build, Func<object?, System.Collections.IEnumerable> itemsSelector)
            : this(data => data != null && type.IsInstanceOfType(data), build, itemsSelector) { }

        public FuncTreeDataTemplate(Func<object?, bool> match, Func<object?, INameScope, Control?> build, Func<object?, System.Collections.IEnumerable> itemsSelector)
            : base(match, build) => _children = itemsSelector;

        public IDisposable BindChildren(AvaloniaObject target, AvaloniaProperty targetProperty, object item)
            => target.Bind(targetProperty, new Single(_children!(item)));

        /// <summary>An observable of one value, which never ends: the children stay bound.</summary>
        private sealed class Single(object? value) : IObservable<object?>, IDisposable
        {
            public IDisposable Subscribe(IObserver<object?> observer)
            {
                observer.OnNext(value);
                return this;
            }

            public void Dispose() { }
        }
    }

    public partial class FuncTreeDataTemplate<T>
    {
        public FuncTreeDataTemplate(Func<T, INameScope, Control> build, Func<T, System.Collections.IEnumerable> itemsSelector) : this(static _ => true, build, itemsSelector) { }

        public FuncTreeDataTemplate(Func<T, bool> match, Func<T, INameScope, Control> build, Func<T, System.Collections.IEnumerable> itemsSelector)
            : base(data => data is T item && match(item), (data, names) => build((T)data!, names), data => itemsSelector((T)data!)) { }
    }
}
