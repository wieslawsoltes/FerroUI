#nullable enable
using System;
using System.Collections.Generic;
using System.Windows.Input;
using Avalonia.Animation.Easings;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Platform;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private Avalonia.Controls.Templates.DataTemplates? _dataTemplates;

        public Avalonia.Controls.Templates.DataTemplates DataTemplates
            => _dataTemplates ??= new Avalonia.Controls.Templates.DataTemplates();

        bool Avalonia.Controls.Templates.IDataTemplateHost.IsDataTemplatesInitialized => _dataTemplates != null;
    }

    public partial class ReversibleStackPanel
    {
    }

    public partial class NativeMenuItem
    {
        private bool _canExecute = true;

        public bool HasClickHandlers => Click != null;

        public bool IsEnabled
        {
            get => GetValue(IsEnabledProperty) && _canExecute;
            set => SetValue(IsEnabledProperty, value);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == CommandProperty)
            {
                if (change.OldValue is ICommand oldCmd)
                    oldCmd.CanExecuteChanged -= OnCanExecuteChanged;
                if (change.NewValue is ICommand newCmd)
                    newCmd.CanExecuteChanged += OnCanExecuteChanged;
                UpdateCanExecute();
            }
            else if (change.Property == CommandParameterProperty)
            {
                if (Command != null)
                    UpdateCanExecute();
            }
        }

        private void OnCanExecuteChanged(object? sender, EventArgs e) => UpdateCanExecute();

        private void UpdateCanExecute()
        {
            var cmd = Command;
            bool next = cmd == null || cmd.CanExecute(CommandParameter);
            _canExecute = next;
            SetCurrentValue(IsEnabledProperty, next);
        }

        void INativeMenuItemExporterEventsImplBridge.RaiseClicked()
        {
            Click?.Invoke(this, EventArgs.Empty);
            var cmd = Command;
            if (cmd != null && cmd.CanExecute(CommandParameter))
                cmd.Execute(CommandParameter);
        }
    }

    public static partial class WaylandProperties
    {
        static WaylandProperties()
        {
            AppIdProperty.Changed.AddClassHandler<Window>((w, e) =>
            {
                var appId = e.GetNewValue<string?>();
                w.PlatformImpl?.TryGetFeature<IWaylandOptionsToplevelImplFeature>()?.SetAppId(appId!);
            });
        }

        public static string? GetAppId(Window obj)
        {
            if (obj is null) throw new ArgumentNullException(nameof(obj));
            return obj.GetValue(AppIdProperty);
        }

        public static void SetAppId(Window obj, string? value)
        {
            if (obj is null) throw new ArgumentNullException(nameof(obj));
            obj.SetValue(AppIdProperty, value!);
        }
    }

    /// <summary>FerroUI makes room for the input pane.</summary>
    public partial class InputPaneAwareDecorator
    {
        private InputPaneAwareBehavior _behavior;

        public InputPaneAwareBehavior Behavior
        {
            get => _behavior;
            set => SetAndRaise(BehaviorProperty, ref _behavior, value);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>The items of a container that shows a part of a tree: its data template says which they are.</summary>
    internal struct TreeItems
    {
        private IDisposable? _binding;
        private ItemsControl? _waiting;

        public void Prepare(Control container, ItemsControl parent, object? item, Avalonia.Controls.Templates.IDataTemplate? headerTemplate, AvaloniaProperty itemsSource)
        {
            _binding?.Dispose();
            _binding = null;
            _waiting = null;
            if (item == null) return;
            var template = headerTemplate ?? parent.ItemTemplate;
            if (template == null)
            {
                if (((ILogical)container).IsAttachedToLogicalTree) template = Avalonia.Controls.Presenters.ContentPresenter.FindDataTemplate(container, item);
                else _waiting = parent;
            }
            if (template is Avalonia.Controls.Templates.ITreeDataTemplate tree && tree.Match(item)) _binding = tree.BindChildren(container, itemsSource, item);
        }

        public void Attached(Control container, object? item, Avalonia.Controls.Templates.IDataTemplate? headerTemplate, AvaloniaProperty itemsSource)
        {
            if (_waiting is { } parent) Prepare(container, parent, item, headerTemplate, itemsSource);
        }
    }

    public partial class HeaderedSelectingItemsControl
    {
        private Avalonia.Controls.ContentSlot? _headerSlot;
        private TreeItems _treeItems;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is Control before) ReleaseLogicalChild(before);
                if (change.NewValue is Control { Parent: null } after) AdoptLogicalChild(after);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
            _treeItems.Attached(this, Header, HeaderTemplate, ItemsSourceProperty);
        }

        internal void PrepareItemContainer(ItemsControl parent) => _treeItems.Prepare(this, parent, Header, HeaderTemplate, ItemsSourceProperty);
    }

    public partial class HeaderedContentControl
    {
        private Avalonia.Controls.ContentSlot? _headerSlot;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is Control before) ReleaseLogicalChild(before);
                if (change.NewValue is Control { Parent: null } after) AdoptLogicalChild(after);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
        }
    }

    public partial class HeaderedItemsControl
    {
        private Avalonia.Controls.Presenters.ContentPresenter? _headerPresenter;

        public Avalonia.Controls.Presenters.ContentPresenter? HeaderPresenter => _headerPresenter;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is ILogical oldLogical)
                    LogicalChildren.Remove(oldLogical);
                if (change.NewValue is ILogical newLogical && !LogicalChildren.Contains(newLogical))
                    LogicalChildren.Add(newLogical);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private Avalonia.Controls.ContentSlot? _headerSlot;
        private TreeItems _treeItems;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
            _treeItems.Attached(this, Header, HeaderTemplate, ItemsSourceProperty);
        }

        internal void PrepareItemContainer(ItemsControl parent) => _treeItems.Prepare(this, parent, Header, HeaderTemplate, ItemsSourceProperty);

        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            if (e.NameScope.Find<Avalonia.Controls.Presenters.ContentPresenter>("PART_HeaderPresenter") is { } hp)
                RegisterContentPresenter(hp);
        }

        protected virtual bool RegisterContentPresenter(Avalonia.Controls.Presenters.ContentPresenter presenter)
        {
            if (presenter == null) return false;
            if (presenter.Name == "PART_HeaderPresenter" || ReferenceEquals(presenter, _headerPresenter) || _headerPresenter == null)
            {
                _headerPresenter = presenter;
                return true;
            }
            return false;
        }
    }
}

namespace Avalonia.Controls.Primitives.PopupPositioning
{
    /// <summary>What <see cref="ManagedPopupPositioner"/> needs of the file it has in Avalonia with the classes of a window.</summary>
    internal static class PopupPositioningEdgeHelper
    {
        public static PopupAnchor FlipX(this PopupAnchor edge) => (edge & PopupAnchor.HorizontalMask) != 0 ? edge ^ PopupAnchor.HorizontalMask : edge;
        public static PopupAnchor FlipY(this PopupAnchor edge) => (edge & PopupAnchor.VerticalMask) != 0 ? edge ^ PopupAnchor.VerticalMask : edge;
        public static PopupGravity FlipX(this PopupGravity gravity) => (PopupGravity)((PopupAnchor)gravity).FlipX();
        public static PopupGravity FlipY(this PopupGravity gravity) => (PopupGravity)((PopupAnchor)gravity).FlipY();
    }
}
