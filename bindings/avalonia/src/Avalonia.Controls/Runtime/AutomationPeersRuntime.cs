#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Automation.Provider;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Interactivity;
using Avalonia.VisualTree;

namespace Avalonia.Automation
{
    public static partial class AutomationElementIdentifiers
    {
        public static AutomationProperty AutomationIdProperty { get; } = new();
        public static AutomationProperty BoundingRectangleProperty { get; } = new();
        public static AutomationProperty ClassNameProperty { get; } = new();
        public static AutomationProperty HeadingLevelProperty { get; } = new();
        public static AutomationProperty HelpTextProperty { get; } = new();
        public static AutomationProperty ItemStatusProperty { get; } = new();
        public static AutomationProperty LandmarkTypeProperty { get; } = new();
        public static AutomationProperty NameProperty { get; } = new();
    }

    public static partial class ExpandCollapsePatternIdentifiers
    {
        public static AutomationProperty ExpandCollapseStateProperty { get; } = new();
    }

    public static partial class RangeValuePatternIdentifiers
    {
        public static AutomationProperty IsReadOnlyProperty { get; } = new();
        public static AutomationProperty MaximumProperty { get; } = new();
        public static AutomationProperty MinimumProperty { get; } = new();
        public static AutomationProperty ValueProperty { get; } = new();
    }

    public static partial class ScrollPatternIdentifiers
    {
        public static AutomationProperty HorizontalScrollPercentProperty { get; } = new();
        public static AutomationProperty HorizontalViewSizeProperty { get; } = new();
        public static AutomationProperty HorizontallyScrollableProperty { get; } = new();
        public static AutomationProperty VerticalScrollPercentProperty { get; } = new();
        public static AutomationProperty VerticalViewSizeProperty { get; } = new();
        public static AutomationProperty VerticallyScrollableProperty { get; } = new();
    }

    public static partial class SelectionItemPatternIdentifiers
    {
        public static AutomationProperty IsSelectedProperty { get; } = new();
        public static AutomationProperty SelectionContainerProperty { get; } = new();
    }

    public static partial class SelectionPatternIdentifiers
    {
        public static AutomationProperty CanSelectMultipleProperty { get; } = new();
        public static AutomationProperty IsSelectionRequiredProperty { get; } = new();
        public static AutomationProperty SelectionProperty { get; } = new();
    }

    public static partial class TogglePatternIdentifiers
    {
        public static AutomationProperty ToggleStateProperty { get; } = new();
    }

    public static partial class ValuePatternIdentifiers
    {
        public static AutomationProperty IsReadOnlyProperty { get; } = new();
        public static AutomationProperty ValueProperty { get; } = new();
    }

    public partial class AutomationPropertyChangedEventArgs
    {
        public AutomationPropertyChangedEventArgs(AutomationProperty property, object? oldValue, object? newValue)
        {
            Property = property;
            OldValue = oldValue;
            NewValue = newValue;
        }
        protected internal AutomationPropertyChangedEventArgs() { }
        public AutomationProperty Property { get; } = null!;
        public object? OldValue { get; }
        public object? NewValue { get; }
    }

    public static partial class AutomationProperties
    {
        public static string? GetAcceleratorKey(StyledElement element) => element.GetValue(AcceleratorKeyProperty);
        public static void SetAcceleratorKey(StyledElement element, string? value) => element.SetValue(AcceleratorKeyProperty, value!);
        public static string? GetAccessKey(StyledElement element) => element.GetValue(AccessKeyProperty);
        public static void SetAccessKey(StyledElement element, string? value) => element.SetValue(AccessKeyProperty, value!);
        public static AccessibilityView GetAccessibilityView(StyledElement element) => element.GetValue(AccessibilityViewProperty);
        public static void SetAccessibilityView(StyledElement element, AccessibilityView value) => element.SetValue(AccessibilityViewProperty, value);
        public static string? GetAutomationId(StyledElement element) => element.GetValue(AutomationIdProperty);
        public static void SetAutomationId(StyledElement element, string? value) => element.SetValue(AutomationIdProperty, value!);
        public static string? GetClassNameOverride(StyledElement element) => element.GetValue(ClassNameOverrideProperty);
        public static void SetClassNameOverride(StyledElement element, string? value) => element.SetValue(ClassNameOverrideProperty, value!);
        public static Peers.AutomationControlType? GetControlTypeOverride(StyledElement element) => element.GetValue(ControlTypeOverrideProperty);
        public static void SetControlTypeOverride(StyledElement element, Peers.AutomationControlType? value) => element.SetValue(ControlTypeOverrideProperty, value);
        public static int GetHeadingLevel(StyledElement element) => element.GetValue(HeadingLevelProperty);
        public static void SetHeadingLevel(StyledElement element, int value) => element.SetValue(HeadingLevelProperty, value);
        public static string? GetHelpText(StyledElement element) => element.GetValue(HelpTextProperty);
        public static void SetHelpText(StyledElement element, string? value) => element.SetValue(HelpTextProperty, value!);
        public static bool GetIsColumnHeader(StyledElement element) => element.GetValue(IsColumnHeaderProperty);
        public static void SetIsColumnHeader(StyledElement element, bool value) => element.SetValue(IsColumnHeaderProperty, value);
        public static bool? GetIsControlElementOverride(StyledElement element) => element.GetValue(IsControlElementOverrideProperty);
        public static void SetIsControlElementOverride(StyledElement element, bool? value) => element.SetValue(IsControlElementOverrideProperty, value);
        public static IsOffscreenBehavior GetIsOffscreenBehavior(StyledElement element) => element.GetValue(IsOffscreenBehaviorProperty);
        public static void SetIsOffscreenBehavior(StyledElement element, IsOffscreenBehavior value) => element.SetValue(IsOffscreenBehaviorProperty, value);
        public static bool GetIsRequiredForForm(StyledElement element) => element.GetValue(IsRequiredForFormProperty);
        public static void SetIsRequiredForForm(StyledElement element, bool value) => element.SetValue(IsRequiredForFormProperty, value);
        public static bool GetIsRowHeader(StyledElement element) => element.GetValue(IsRowHeaderProperty);
        public static void SetIsRowHeader(StyledElement element, bool value) => element.SetValue(IsRowHeaderProperty, value);
        public static string? GetItemStatus(StyledElement element) => element.GetValue(ItemStatusProperty);
        public static void SetItemStatus(StyledElement element, string? value) => element.SetValue(ItemStatusProperty, value!);
        public static string? GetItemType(StyledElement element) => element.GetValue(ItemTypeProperty);
        public static void SetItemType(StyledElement element, string? value) => element.SetValue(ItemTypeProperty, value!);
        public static Control? GetLabeledBy(StyledElement element) => element.GetValue(LabeledByProperty);
        public static void SetLabeledBy(StyledElement element, Control? value) => element.SetValue(LabeledByProperty, value!);
        public static Peers.AutomationLandmarkType? GetLandmarkType(StyledElement element) => element.GetValue(LandmarkTypeProperty);
        public static void SetLandmarkType(StyledElement element, Peers.AutomationLandmarkType? value) => element.SetValue(LandmarkTypeProperty, value);
        public static AutomationLiveSetting GetLiveSetting(StyledElement element) => element.GetValue(LiveSettingProperty);
        public static void SetLiveSetting(StyledElement element, AutomationLiveSetting value) => element.SetValue(LiveSettingProperty, value);
        public static string? GetName(StyledElement element) => element.GetValue(NameProperty);
        public static void SetName(StyledElement element, string? value) => element.SetValue(NameProperty, value!);
        public static int GetPositionInSet(StyledElement element) => element.GetValue(PositionInSetProperty);
        public static void SetPositionInSet(StyledElement element, int value) => element.SetValue(PositionInSetProperty, value);
        public static int GetSizeOfSet(StyledElement element) => element.GetValue(SizeOfSetProperty);
        public static void SetSizeOfSet(StyledElement element, int value) => element.SetValue(SizeOfSetProperty, value);
    }
}

namespace Avalonia.Automation.Peers
{
    public abstract partial class AutomationPeer
    {
        public void BringIntoView() => BringIntoViewCore();
        public string? GetAcceleratorKey() => GetAcceleratorKeyCore();
        public string? GetAccessKey() => GetAccessKeyCore();
        public AutomationControlType GetAutomationControlType() => GetControlTypeOverrideCore();
        public string? GetAutomationId() => GetAutomationIdCore();
        public Rect GetBoundingRectangle() => GetBoundingRectangleCore();
        public IReadOnlyList<AutomationPeer> GetChildren() => GetOrCreateChildrenCore();
        public string GetClassName() => GetClassNameOverrideCore();
        public int GetHeadingLevel() => GetHeadingLevelCore();
        public string? GetHelpText() => GetHelpTextCore();
        public string? GetItemStatus() => GetItemStatusCore();
        public string? GetItemType() => GetItemTypeCore();
        public AutomationPeer? GetLabeledBy() => GetLabeledByCore();
        public AutomationLandmarkType? GetLandmarkType() => GetLandmarkTypeCore();
        public AutomationLiveSetting GetLiveSetting() => GetLiveSettingCore();
        public string? GetLocalizedControlType() => GetLocalizedControlTypeCore();
        public string? GetName() => GetNameCore();
        public AutomationPeer? GetParent() => GetParentCore();
        public string? GetPlaceholderText() => GetPlaceholderTextCore();
        public T? GetProvider<T>() => GetProviderCore(typeof(T)) is T t ? t : default;
        protected virtual object? GetProviderCore(Type providerType) => providerType.IsInstanceOfType(this) ? this : null;
        public bool HasKeyboardFocus() => HasKeyboardFocusCore();
        public bool IsContentElement() => IsContentElementOverrideCore();
        public bool IsControlElement() => IsControlElementOverrideCore();
        public bool IsEnabled() => IsEnabledCore();
        public bool IsKeyboardFocusable() => IsKeyboardFocusableCore();
        public bool IsOffscreen() => IsOffscreenCore();
        public void SetFocus() => SetFocusCore();
        public bool ShowContextMenu() => ShowContextMenuCore();

        protected virtual string GetClassNameOverrideCore() => GetClassNameCore();
        protected virtual AutomationControlType GetControlTypeOverrideCore() => GetAutomationControlTypeCore();
        protected virtual bool IsContentElementOverrideCore() => IsContentElementCore();
        protected virtual bool IsControlElementOverrideCore() => IsControlElementCore();

        protected void RaiseChildrenChangedEvent() => ChildrenChanged?.Invoke(this, EventArgs.Empty);
        public void RaisePropertyChangedEvent(AutomationProperty property, object? oldValue, object? newValue)
            => PropertyChanged?.Invoke(this, new AutomationPropertyChangedEventArgs(property, oldValue, newValue));
    }

    public partial class ControlAutomationPeer
    {
        private static readonly ConditionalWeakTable<Control, AutomationPeer> s_peers = new();
        private readonly Control _owner = null!;
        private AutomationPeer? _parent;

        public ControlAutomationPeer(Control owner)
        {
            _owner = owner ?? throw new ArgumentNullException(nameof(owner));
        }

        protected internal ControlAutomationPeer() { }

        public Control Owner => _owner;

        public static AutomationPeer CreatePeerForElement(Control element)
        {
            if (element == null) throw new ArgumentNullException(nameof(element));
            if (s_peers.TryGetValue(element, out var existing))
                return existing;
            var created = element.CreateAutomationPeerInternal();
            s_peers.AddOrUpdate(element, created);
            return created;
        }

        public static AutomationPeer? FromElement(Control element)
        {
            if (element == null) throw new ArgumentNullException(nameof(element));
            return s_peers.TryGetValue(element, out var existing) ? existing : null;
        }

        public AutomationPeer GetOrCreate(Control element) => CreatePeerForElement(element);

        protected override void BringIntoViewCore() => _owner.BringIntoView();
        protected override string? GetAcceleratorKeyCore() => AutomationProperties.GetAcceleratorKey(_owner);
        protected override string? GetAccessKeyCore() => AutomationProperties.GetAccessKey(_owner);
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
        protected override AutomationControlType GetControlTypeOverrideCore()
            => AutomationProperties.GetControlTypeOverride(_owner) ?? GetAutomationControlTypeCore();
        protected override string? GetAutomationIdCore()
            => AutomationProperties.GetAutomationId(_owner) ?? _owner.Name;
        protected override Rect GetBoundingRectangleCore() => _owner.Bounds;
        protected override string GetClassNameCore() => _owner.GetType().Name;
        protected override string GetClassNameOverrideCore()
            => AutomationProperties.GetClassNameOverride(_owner) ?? GetClassNameCore();
        protected override int GetHeadingLevelCore() => AutomationProperties.GetHeadingLevel(_owner);
        protected override string? GetHelpTextCore() => AutomationProperties.GetHelpText(_owner);
        protected override string? GetItemStatusCore() => AutomationProperties.GetItemStatus(_owner);
        protected override string? GetItemTypeCore() => AutomationProperties.GetItemType(_owner);
        protected override AutomationPeer? GetLabeledByCore()
            => AutomationProperties.GetLabeledBy(_owner) is { } lbl ? CreatePeerForElement(lbl) : null;
        protected override AutomationLandmarkType? GetLandmarkTypeCore() => AutomationProperties.GetLandmarkType(_owner);
        protected override AutomationLiveSetting GetLiveSettingCore() => AutomationProperties.GetLiveSetting(_owner);

        protected override string? GetNameCore()
        {
            var name = AutomationProperties.GetName(_owner);
            if (!string.IsNullOrEmpty(name)) return name;
            var labeledBy = AutomationProperties.GetLabeledBy(_owner);
            if (labeledBy != null) return CreatePeerForElement(labeledBy).GetName();
            return null;
        }

        protected virtual IReadOnlyList<AutomationPeer> GetChildrenCore()
        {
            var result = new List<AutomationPeer>();
            CollectChildPeers(_owner, result);
            return result;
        }

        private static void CollectChildPeers(Visual parent, List<AutomationPeer> result)
        {
            var vc = parent.VisualChildren;
            for (int i = 0; i < vc.Count; i++)
            {
                var child = vc[i];
                if (!child.IsVisible)
                    continue;
                if (child is Control c)
                {
                    var peer = CreatePeerForElement(c);
                    if (peer is NoneAutomationPeer || !peer.IsControlElement())
                        CollectChildPeers(c, result);
                    else
                        result.Add(peer);
                }
                else
                {
                    CollectChildPeers(child, result);
                }
            }
        }

        protected override IReadOnlyList<AutomationPeer> GetOrCreateChildrenCore() => GetChildrenCore();

        protected override AutomationPeer? GetParentCore()
        {
            if (_parent != null) return _parent;
            for (var p = _owner.VisualParent; p != null; p = p.VisualParent)
            {
                if (p is Control c)
                {
                    var peer = CreatePeerForElement(c);
                    if (peer is not NoneAutomationPeer && peer.IsControlElement())
                        return peer;
                }
            }
            return null;
        }

        protected override bool HasKeyboardFocusCore() => _owner.IsFocused;
        protected override bool IsContentElementCore() => true;
        protected override bool IsContentElementOverrideCore()
        {
            var view = AutomationProperties.GetAccessibilityView(_owner);
            return view switch
            {
                AccessibilityView.Content => true,
                AccessibilityView.Control => false,
                AccessibilityView.Raw => false,
                _ => IsContentElementCore(),
            };
        }

        protected override bool IsControlElementCore() => true;
        protected override bool IsControlElementOverrideCore()
        {
            if (AutomationProperties.GetIsControlElementOverride(_owner) is bool b)
                return b;
            var view = AutomationProperties.GetAccessibilityView(_owner);
            return view switch
            {
                AccessibilityView.Content or AccessibilityView.Control => true,
                AccessibilityView.Raw => false,
                _ => IsControlElementCore(),
            };
        }

        protected override bool IsEnabledCore() => _owner.IsEffectivelyEnabled;
        protected override bool IsKeyboardFocusableCore() => _owner.Focusable && _owner.IsEffectivelyEnabled && _owner.IsEffectivelyVisible;
        protected override void SetFocusCore() => _owner.Focus();
        protected override bool ShowContextMenuCore() => false;
        protected internal override bool TrySetParent(AutomationPeer? parent) { _parent = parent; return true; }
    }

    public partial class NoneAutomationPeer
    {
        public NoneAutomationPeer(Control owner) : base(owner) { }
        protected internal NoneAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.None;
        protected override bool IsControlElementCore() => false;
        protected override bool IsContentElementCore() => false;
    }

    public partial class ContentControlAutomationPeer
    {
        public ContentControlAutomationPeer(ContentControl owner) : base(owner) { }
        protected internal ContentControlAutomationPeer() : base() { }
        public new ContentControl Owner => (ContentControl)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetHelpTextCore() => base.GetHelpTextCore();
        protected override string? GetNameCore()
        {
            var baseName = base.GetNameCore();
            if (!string.IsNullOrEmpty(baseName)) return baseName;
            var content = Owner.Content;
            if (content is null) return null;
            if (content is string s) return s;
            if (content is Visual vis)
                return FindFirstTextBlockText(vis);
            return content.ToString();
        }

        private static string? FindFirstTextBlockText(Visual root)
        {
            if (root is TextBlock tb && !string.IsNullOrEmpty(tb.Text))
                return tb.Text;
            if (root is Panel p)
            {
                for (int i = 0; i < p.Children.Count; i++)
                {
                    var found = FindFirstTextBlockText(p.Children[i]);
                    if (!string.IsNullOrEmpty(found)) return found;
                }
            }
            if (root is Decorator dec && dec.Child != null)
            {
                var found = FindFirstTextBlockText(dec.Child);
                if (!string.IsNullOrEmpty(found)) return found;
            }
            if (root is ContentControl cc && cc.Content is Visual cv)
            {
                var found = FindFirstTextBlockText(cv);
                if (!string.IsNullOrEmpty(found)) return found;
            }
            if (root.HasVisualChildren)
            {
                var vc = root.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                {
                    var found = FindFirstTextBlockText(vc[i]);
                    if (!string.IsNullOrEmpty(found)) return found;
                }
            }
            return null;
        }

        protected override bool IsContentElementCore() => base.IsContentElementCore();
        protected override bool IsControlElementCore() => base.IsControlElementCore();
    }

    public partial class ButtonAutomationPeer
    {
        public ButtonAutomationPeer(Button owner) : base(owner) { }
        protected internal ButtonAutomationPeer() : base() { }
        public new Button Owner => (Button)base.Owner;
        protected override string? GetAcceleratorKeyCore() => base.GetAcceleratorKeyCore();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Button;
        protected override string GetClassNameCore() => "Button";
        protected override bool IsContentElementCore() => true;
        protected override bool IsControlElementCore() => true;
        public void Invoke() => Owner.PerformClick();
    }

    public partial class ToggleButtonAutomationPeer
    {
        public ToggleButtonAutomationPeer(ToggleButton owner) : base(owner) { }
        protected internal ToggleButtonAutomationPeer() : base() { }
        public new ToggleButton Owner => (ToggleButton)base.Owner;
        public ToggleState ToggleState => Owner.IsChecked switch
        {
            true => ToggleState.On,
            false => ToggleState.Off,
            null => ToggleState.Indeterminate,
        };
        protected override AutomationControlType GetAutomationControlTypeCore()
            => Owner is CheckBox ? AutomationControlType.CheckBox : AutomationControlType.Button;
        protected override bool IsContentElementCore() => true;
        protected override bool IsControlElementCore() => true;
        public void Toggle()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            var oldState = ToggleState;
            bool? next = Owner.IsChecked == true ? (Owner.IsThreeState ? null : false) : (Owner.IsChecked == null ? false : true);
            Owner.SetCurrentValue(ToggleButton.IsCheckedProperty, next);
            RaisePropertyChangedEvent(TogglePatternIdentifiers.ToggleStateProperty, oldState, ToggleState);
        }
    }


    public partial class SplitButtonAutomationPeer
    {
        public SplitButtonAutomationPeer(SplitButton owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == SplitButton.FlyoutProperty)
                    HookFlyout(e.OldValue as FlyoutBase, e.NewValue as FlyoutBase);
            };
            HookFlyout(null, owner.Flyout);
        }
        protected internal SplitButtonAutomationPeer() : base() { }

        private void HookFlyout(FlyoutBase? oldF, FlyoutBase? newF)
        {
            if (oldF != null) { oldF.Opened -= OnFlyoutOpened; oldF.Closed -= OnFlyoutClosed; }
            if (newF != null) { newF.Opened += OnFlyoutOpened; newF.Closed += OnFlyoutClosed; }
        }
        private void OnFlyoutOpened(object? s, EventArgs e)
            => RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, ExpandCollapseState.Collapsed, ExpandCollapseState.Expanded);
        private void OnFlyoutClosed(object? s, EventArgs e)
            => RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, ExpandCollapseState.Expanded, ExpandCollapseState.Collapsed);

        public new SplitButton Owner => (SplitButton)base.Owner;
        public bool ShowsMenu => true;
        public ExpandCollapseState ExpandCollapseState => Owner.Flyout?.IsOpen == true ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.SplitButton;
        protected override string GetClassNameCore() => "SplitButton";
        protected override bool IsContentElementCore() => true;
        protected override bool IsControlElementCore() => true;

        public void Expand()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.Flyout?.ShowAt(Owner);
        }

        public void Collapse()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.Flyout?.Hide();
        }

        void IInvokeProvider.Invoke()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.RaiseEvent(new RoutedEventArgs(SplitButton.ClickEvent, Owner));
            var cmd = Owner.Command;
            if (cmd != null && cmd.CanExecute(Owner.CommandParameter))
                cmd.Execute(Owner.CommandParameter);
        }
    }

    public partial class ToggleSplitButtonAutomationPeer
    {
        public ToggleSplitButtonAutomationPeer(ToggleSplitButton owner) : base(owner) { }
        protected internal ToggleSplitButtonAutomationPeer() : base() { }
        public new ToggleSplitButton Owner => (ToggleSplitButton)base.Owner;
        public ToggleState ToggleState => Owner.IsChecked ? ToggleState.On : ToggleState.Off;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.SplitButton;
        protected override string GetClassNameCore() => "ToggleSplitButton";
        public void Toggle()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            var old = ToggleState;
            Owner.SetCurrentValue(ToggleSplitButton.IsCheckedProperty, !Owner.IsChecked);
            Owner.RaiseEvent(new RoutedEventArgs(SplitButton.ClickEvent, Owner));
            var cmd = Owner.Command;
            if (cmd != null && cmd.CanExecute(Owner.CommandParameter))
                cmd.Execute(Owner.CommandParameter);
            RaisePropertyChangedEvent(TogglePatternIdentifiers.ToggleStateProperty, old, ToggleState);
        }
    }

    public partial class TextBlockAutomationPeer
    {
        public TextBlockAutomationPeer(TextBlock owner) : base(owner) { }
        protected internal TextBlockAutomationPeer() : base() { }
        public new TextBlock Owner => (TextBlock)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Text;
        protected override bool IsControlElementCore() => true;
    }

    public partial class TextBoxAutomationPeer
    {
        public TextBoxAutomationPeer(TextBox owner) : base(owner)
        {
            owner.PropertyChanged += OwnerPropertyChanged;
        }
        protected internal TextBoxAutomationPeer() : base() { }
        public new TextBox Owner => (TextBox)base.Owner;
        public bool IsReadOnly => Owner.IsReadOnly;

        private static string? MaskText(string? text, char passwordChar, bool reveal)
            => (passwordChar != '\0' && !reveal && !string.IsNullOrEmpty(text))
                ? new string(passwordChar, text.Length)
                : text;

        public string? Value => MaskText(Owner.Text, Owner.PasswordChar, Owner.RevealPassword);
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Edit;
        protected override string? GetPlaceholderTextCore() => Owner.PlaceholderText ?? Owner.Watermark;
        public void SetValue(string? value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (IsReadOnly) throw new InvalidOperationException("TextBox is read-only.");
            Owner.SetCurrentValue(TextBox.TextProperty, value!);
        }
        protected virtual void OwnerPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == TextBox.TextProperty)
            {
                var oldMasked = MaskText(e.GetOldValue<string?>(), Owner.PasswordChar, Owner.RevealPassword);
                var newMasked = MaskText(e.GetNewValue<string?>(), Owner.PasswordChar, Owner.RevealPassword);
                if (!string.Equals(oldMasked, newMasked, StringComparison.Ordinal))
                    RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, oldMasked, newMasked);
            }
            else if (e.Property == TextBox.PasswordCharProperty)
            {
                var oldMasked = MaskText(Owner.Text, e.GetOldValue<char>(), Owner.RevealPassword);
                var newMasked = MaskText(Owner.Text, e.GetNewValue<char>(), Owner.RevealPassword);
                if (!string.Equals(oldMasked, newMasked, StringComparison.Ordinal))
                    RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, oldMasked, newMasked);
            }
            else if (e.Property == TextBox.RevealPasswordProperty)
            {
                var oldMasked = MaskText(Owner.Text, Owner.PasswordChar, e.GetOldValue<bool>());
                var newMasked = MaskText(Owner.Text, Owner.PasswordChar, e.GetNewValue<bool>());
                if (!string.Equals(oldMasked, newMasked, StringComparison.Ordinal))
                    RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, oldMasked, newMasked);
            }
            else if (e.Property == TextBox.IsReadOnlyProperty)
                RaisePropertyChangedEvent(ValuePatternIdentifiers.IsReadOnlyProperty, e.OldValue, e.NewValue);
        }
    }

    public abstract partial class RangeBaseAutomationPeer
    {
        protected RangeBaseAutomationPeer(RangeBase owner) : base(owner)
        {
            owner.PropertyChanged += OwnerPropertyChanged;
        }
        protected internal RangeBaseAutomationPeer() : base() { }
        public new RangeBase Owner => (RangeBase)base.Owner;
        public double Value => Owner.Value;
        public double Minimum => Owner.Minimum;
        public double Maximum => Owner.Maximum;
        public double SmallChange => Owner.SmallChange;
        public double LargeChange => Owner.LargeChange;
        public virtual bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public void SetValue(double value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.SetCurrentValue(RangeBase.ValueProperty, Math.Clamp(value, Owner.Minimum, Owner.Maximum));
        }
        protected virtual void OwnerPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == RangeBase.ValueProperty)
                RaisePropertyChangedEvent(RangeValuePatternIdentifiers.ValueProperty, e.OldValue, e.NewValue);
            else if (e.Property == RangeBase.MinimumProperty)
                RaisePropertyChangedEvent(RangeValuePatternIdentifiers.MinimumProperty, e.OldValue, e.NewValue);
            else if (e.Property == RangeBase.MaximumProperty)
                RaisePropertyChangedEvent(RangeValuePatternIdentifiers.MaximumProperty, e.OldValue, e.NewValue);
        }
    }



    public partial class ScrollBarAutomationPeer
    {
        public ScrollBarAutomationPeer(ScrollBar owner) : base(owner) { }
        protected internal ScrollBarAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ScrollBar;
        protected override string GetClassNameCore() => "ScrollBar";
        protected override bool IsContentElementCore() => false;
    }

    public partial class NumericUpDownAutomationPeer
    {
        public NumericUpDownAutomationPeer(NumericUpDown owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == NumericUpDown.ValueProperty)
                {
                    RaisePropertyChangedEvent(RangeValuePatternIdentifiers.ValueProperty, e.OldValue, e.NewValue);
                }
                else if (e.Property == NumericUpDown.MinimumProperty)
                {
                    RaisePropertyChangedEvent(RangeValuePatternIdentifiers.MinimumProperty, (double)e.GetOldValue<decimal>(), (double)e.GetNewValue<decimal>());
                }
                else if (e.Property == NumericUpDown.MaximumProperty)
                {
                    RaisePropertyChangedEvent(RangeValuePatternIdentifiers.MaximumProperty, (double)e.GetOldValue<decimal>(), (double)e.GetNewValue<decimal>());
                }
                else if (e.Property == NumericUpDown.IsReadOnlyProperty)
                {
                    RaisePropertyChangedEvent(RangeValuePatternIdentifiers.IsReadOnlyProperty, e.OldValue, e.NewValue);
                }
            };
        }
        protected internal NumericUpDownAutomationPeer() : base() { }

        private static double ClampToDouble(decimal? val, decimal min, decimal max)
        {
            decimal v = val ?? 0m;
            if (min <= max)
            {
                if (v < min) v = min;
                if (v > max) v = max;
            }
            return (double)v;
        }

        public new NumericUpDown Owner => (NumericUpDown)base.Owner;
        public bool IsReadOnly => Owner.IsReadOnly;
        public double Maximum => (double)Owner.Maximum;
        public double Minimum => (double)Owner.Minimum;
        public double SmallChange => (double)Owner.Increment;
        public double LargeChange => (double)Owner.Increment;
        public double Value => ClampToDouble(Owner.Value, Owner.Minimum, Owner.Maximum);
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Spinner;
        protected override string GetClassNameCore() => "NumericUpDown";
        public void SetValue(double value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (Owner.IsReadOnly) throw new InvalidOperationException("NumericUpDown is read-only.");
            if (double.IsNaN(value) || double.IsInfinity(value)) return;
            var d = (decimal)value;
            if (Owner.Minimum <= Owner.Maximum)
            {
                if (d < Owner.Minimum) d = Owner.Minimum;
                if (d > Owner.Maximum) d = Owner.Maximum;
            }
            Owner.SetCurrentValue(NumericUpDown.ValueProperty, d);
        }
    }

    public partial class AutoCompleteBoxAutomationPeer
    {
        public AutoCompleteBoxAutomationPeer(AutoCompleteBox owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == AutoCompleteBox.TextProperty)
                    RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, e.OldValue ?? string.Empty, e.NewValue ?? string.Empty);
                else if (e.Property == AutoCompleteBox.IsDropDownOpenProperty)
                    RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                        e.GetOldValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed,
                        e.GetNewValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
            };
        }
        protected internal AutoCompleteBoxAutomationPeer() : base() { }
        public new AutoCompleteBox Owner => (AutoCompleteBox)base.Owner;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public bool ShowsMenu => true;
        public ExpandCollapseState ExpandCollapseState => Owner.IsDropDownOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        public string? Value { get => Owner.Text; set => Owner.SetCurrentValue(AutoCompleteBox.TextProperty, value!); }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;
        protected override string GetClassNameCore() => "AutoCompleteBox";
        public void Expand() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(AutoCompleteBox.IsDropDownOpenProperty, true); }
        public void Collapse() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(AutoCompleteBox.IsDropDownOpenProperty, false); }
        void IValueProvider.SetValue(string? value) { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(AutoCompleteBox.TextProperty, value!); }
    }

    public partial class CalendarAutomationPeer
    {
        public CalendarAutomationPeer(Calendar owner) : base(owner) { }
        protected internal CalendarAutomationPeer() : base() { }
        public new Calendar Owner => (Calendar)base.Owner;
        public bool CanSelectMultiple => Owner.SelectionMode == CalendarSelectionMode.MultipleRange || Owner.SelectionMode == CalendarSelectionMode.SingleRange;
        public bool IsSelectionRequired => false;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public string? Value => Owner.SelectedDate?.ToString();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Calendar;
        protected override string GetClassNameCore() => "Calendar";
        public IReadOnlyList<AutomationPeer> GetSelection() => Array.Empty<AutomationPeer>();
        public void SetValue(string? value)
        {
            if (DateTime.TryParse(value, out var dt)) Owner.SetCurrentValue(Calendar.SelectedDateProperty, dt);
        }
    }

    public partial class CalendarDatePickerAutomationPeer
    {
        public CalendarDatePickerAutomationPeer(CalendarDatePicker owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == CalendarDatePicker.TextProperty)
                    RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, e.OldValue, e.NewValue);
                else if (e.Property == CalendarDatePicker.IsDropDownOpenProperty)
                    RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                        e.GetOldValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed,
                        e.GetNewValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
            };
        }
        protected internal CalendarDatePickerAutomationPeer() : base() { }
        public new CalendarDatePicker Owner => (CalendarDatePicker)base.Owner;
        public ExpandCollapseState ExpandCollapseState => Owner.IsDropDownOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public bool ShowsMenu => true;
        public string? Value => Owner.Text ?? Owner.SelectedDate?.ToShortDateString();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Button;
        protected override string GetClassNameCore() => "CalendarDatePicker";
        protected override bool IsContentElementCore() => true;
        protected override bool IsControlElementCore() => true;
        public void Expand() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(CalendarDatePicker.IsDropDownOpenProperty, true); }
        public void Collapse() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(CalendarDatePicker.IsDropDownOpenProperty, false); }
        public void SetValue(string? value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            Owner.SetCurrentValue(CalendarDatePicker.TextProperty, value!);
            if (DateTime.TryParse(value, out var dt)) Owner.SetCurrentValue(CalendarDatePicker.SelectedDateProperty, dt);
        }
        public void Invoke() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(CalendarDatePicker.IsDropDownOpenProperty, !Owner.IsDropDownOpen); }
    }

    public partial class DatePickerAutomationPeer
    {
        public DatePickerAutomationPeer(DatePicker owner) : base(owner) { }
        protected internal DatePickerAutomationPeer() : base() { }
        public new DatePicker Owner => (DatePicker)base.Owner;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public string? Value => Owner.SelectedDate?.ToString();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
        public void SetValue(string? value)
        {
            if (DateTimeOffset.TryParse(value, out var dt)) Owner.SetCurrentValue(DatePicker.SelectedDateProperty, (DateTimeOffset?)dt);
        }
    }

    public partial class TimePickerAutomationPeer
    {
        public TimePickerAutomationPeer(TimePicker owner) : base(owner) { }
        protected internal TimePickerAutomationPeer() : base() { }
        public new TimePicker Owner => (TimePicker)base.Owner;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public string? Value => Owner.SelectedTime?.ToString();
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
        public void SetValue(string? value)
        {
            if (TimeSpan.TryParse(value, out var ts)) Owner.SetCurrentValue(TimePicker.SelectedTimeProperty, (TimeSpan?)ts);
        }
    }

    public partial class ItemsControlAutomationPeer
    {
        public ItemsControlAutomationPeer(ItemsControl owner) : base(owner) { }
        protected internal ItemsControlAutomationPeer() : base() { }
        public new ItemsControl Owner => (ItemsControl)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;
    }

    public abstract partial class SelectingItemsControlAutomationPeer
    {
        protected SelectingItemsControlAutomationPeer(SelectingItemsControl owner) : base(owner)
        {
            owner.PropertyChanged += OwnerPropertyChanged;
            if (owner is ListBox lb && lb.Selection != null)
                lb.Selection.SelectionChanged += OwnerSelectionChanged;
        }
        protected internal SelectingItemsControlAutomationPeer() : base() { }
        public new SelectingItemsControl Owner => (SelectingItemsControl)base.Owner;
        public bool CanSelectMultiple => GetSelectionModeCore().HasFlag(SelectionMode.Multiple);
        public bool IsSelectionRequired => GetSelectionModeCore().HasFlag(SelectionMode.AlwaysSelected);
        public IReadOnlyList<AutomationPeer> GetSelection() => GetSelectionCore();
        protected virtual SelectionMode GetSelectionModeCore() => Owner is ListBox lb ? lb.SelectionMode : SelectionMode.Single;
        protected virtual IReadOnlyList<AutomationPeer> GetSelectionCore()
        {
            var list = new List<AutomationPeer>();
            if (Owner.SelectedItem is Control c)
                list.Add(CreatePeerForElement(c));
            return list;
        }
        protected virtual void OwnerPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == SelectingItemsControl.SelectedItemProperty || e.Property == SelectingItemsControl.SelectedIndexProperty)
                RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, null, GetSelection());
        }
        protected virtual void OwnerSelectionChanged(object? sender, global::Avalonia.Controls.Selection.SelectionModelSelectionChangedEventArgs e)
        {
            RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, null, GetSelection());
        }
    }

    public partial class ListBoxAutomationPeer
    {
        public ListBoxAutomationPeer(ListBox owner) : base(owner) { }
        protected internal ListBoxAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;
    }

    public partial class ListItemAutomationPeer
    {
        public ListItemAutomationPeer(ContentControl owner) : base(owner) { }
        protected internal ListItemAutomationPeer() : base() { }
        public bool IsSelected => SelectingItemsControl.GetIsSelected(Owner) || (Owner is ListBoxItem lbi && lbi.IsSelected);
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ListItem;
        public void Select()
        {
            if (Owner is ListBoxItem lbi) lbi.IsSelected = true;
            else SelectingItemsControl.SetIsSelected(Owner, true);
        }
    }

    public partial class ComboBoxAutomationPeer
    {
        public ComboBoxAutomationPeer(ComboBox owner) : base(owner) { }
        protected internal ComboBoxAutomationPeer() : base() { }
        public new ComboBox Owner => (ComboBox)base.Owner;
        public bool ShowsMenu => true;
        public ExpandCollapseState ExpandCollapseState => Owner.IsDropDownOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ComboBox;
        protected override IReadOnlyList<AutomationPeer> GetSelectionCore() => base.GetSelectionCore();
        public void Expand() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(ComboBox.IsDropDownOpenProperty, true); }
        public void Collapse() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(ComboBox.IsDropDownOpenProperty, false); }
        bool IValueProvider.IsReadOnly => !Owner.IsEditable || !Owner.IsEffectivelyEnabled;
        string? IValueProvider.Value => Owner.IsEditable ? Owner.Text : Owner.SelectedItem?.ToString();
        void IValueProvider.SetValue(string? value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (!Owner.IsEditable) throw new InvalidOperationException("ComboBox is not editable.");
            Owner.SetCurrentValue(ComboBox.TextProperty, value!);
        }
        protected override void OwnerPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            base.OwnerPropertyChanged(sender, e);
            if (e.Property == ComboBox.IsDropDownOpenProperty)
                RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                    e.GetOldValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed,
                    e.GetNewValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
            else if (e.Property == ComboBox.TextProperty)
                RaisePropertyChangedEvent(ValuePatternIdentifiers.ValueProperty, e.OldValue, e.NewValue);
        }
    }

    public partial class TreeViewAutomationPeer
    {
        private IReadOnlyList<AutomationPeer> _lastVisibleSelection = Array.Empty<AutomationPeer>();

        public TreeViewAutomationPeer(TreeView owner) : base(owner)
        {
            _lastVisibleSelection = GetSelection();
            owner.AddHandler(SelectingItemsControl.SelectionChangedEvent, (_, e) =>
            {
                if (!ReferenceEquals(e.Source, owner)) return;
                _lastVisibleSelection = GetSelection();
                RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, null, _lastVisibleSelection);
            }, handledEventsToo: true);
            owner.AddHandler(TreeViewItem.ExpandedEvent, (_, _) => RefreshVisibleSelection(), handledEventsToo: true);
            owner.AddHandler(TreeViewItem.CollapsedEvent, (_, _) => RefreshVisibleSelection(), handledEventsToo: true);
            owner.LayoutUpdated += (_, _) => RefreshVisibleSelection();
        }
        protected internal TreeViewAutomationPeer() : base() { }
        public new TreeView Owner => (TreeView)base.Owner;
        public bool CanSelectMultiple => Owner.SelectionMode.HasFlag(SelectionMode.Multiple);
        public bool IsSelectionRequired => false;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Tree;

        private void RefreshVisibleSelection()
        {
            var cur = GetSelection();
            if (cur.Count == _lastVisibleSelection.Count)
            {
                bool same = true;
                for (int i = 0; i < cur.Count; i++)
                {
                    if (!ReferenceEquals(cur[i], _lastVisibleSelection[i]))
                    {
                        same = false;
                        break;
                    }
                }
                if (same) return;
            }
            var prev = _lastVisibleSelection;
            _lastVisibleSelection = cur;
            RaisePropertyChangedEvent(SelectionPatternIdentifiers.SelectionProperty, prev, cur);
        }

        public IReadOnlyList<AutomationPeer> GetSelection()
        {
            var list = new List<AutomationPeer>();
            CollectSelectedTreeViewItems(Owner, list);
            return list;
        }

        private static void CollectSelectedTreeViewItems(ItemsControl container, List<AutomationPeer> result)
        {
            int count = container.ItemCount;
            for (int i = 0; i < count; i++)
            {
                var item = container.ContainerFromIndex(i) as TreeViewItem
                    ?? (i < container.Items.Count ? container.Items[i] as TreeViewItem : null);
                if (item == null || !item.IsVisible) continue;
                if (item.IsSelected)
                    result.Add(CreatePeerForElement(item));
                if (item.IsExpanded)
                    CollectSelectedTreeViewItems(item, result);
            }
        }
    }

    public partial class TreeViewItemAutomationPeer
    {
        private ExpandCollapseState _lastExpandState;

        public TreeViewItemAutomationPeer(TreeViewItem owner) : base(owner)
        {
            _lastExpandState = ExpandCollapseState;
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == TreeViewItem.IsExpandedProperty || e.Property == ItemsControl.ItemCountProperty)
                    UpdateExpandCollapseState();
                else if (e.Property == TreeViewItem.IsSelectedProperty)
                    RaisePropertyChangedEvent(SelectionItemPatternIdentifiers.IsSelectedProperty, e.OldValue, e.NewValue);
            };
            owner.ItemsView.CollectionChanged += (_, _) => UpdateExpandCollapseState();
            owner.Items.CollectionChanged += (_, _) => UpdateExpandCollapseState();
        }
        protected internal TreeViewItemAutomationPeer() : base() { }

        private void UpdateExpandCollapseState()
        {
            var next = ExpandCollapseState;
            if (next == _lastExpandState) return;
            var prev = _lastExpandState;
            _lastExpandState = next;
            RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty, prev, next);
        }

        public new TreeViewItem Owner => (TreeViewItem)base.Owner;
        public bool ShowsMenu => false;
        public bool IsSelected => Owner.IsSelected;
        public ExpandCollapseState ExpandCollapseState
            => Owner.ItemCount == 0 ? ExpandCollapseState.LeafNode
             : (Owner.IsExpanded ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
        public ISelectionProvider? SelectionContainer
        {
            get
            {
                for (Visual? cur = Owner.VisualParent; cur != null; cur = cur.VisualParent)
                {
                    if (cur is TreeView tv)
                        return CreatePeerForElement(tv).GetProvider<ISelectionProvider>();
                }
                return null;
            }
        }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.TreeItem;
        public void Expand()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (ExpandCollapseState == ExpandCollapseState.LeafNode) throw new InvalidOperationException("Cannot expand a leaf TreeViewItem.");
            Owner.SetCurrentValue(TreeViewItem.IsExpandedProperty, true);
        }
        public void Collapse()
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (ExpandCollapseState == ExpandCollapseState.LeafNode) throw new InvalidOperationException("Cannot collapse a leaf TreeViewItem.");
            Owner.SetCurrentValue(TreeViewItem.IsExpandedProperty, false);
        }
        public void Select() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(TreeViewItem.IsSelectedProperty, true); }
        void ISelectionItemProvider.AddToSelection() => Select();
        void ISelectionItemProvider.RemoveFromSelection() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(TreeViewItem.IsSelectedProperty, false); }
    }


    public partial class MenuItemAutomationPeer
    {
        public MenuItemAutomationPeer(MenuItem owner) : base(owner) { }
        protected internal MenuItemAutomationPeer() : base() { }
        public new MenuItem Owner => (MenuItem)base.Owner;
        public bool ShowsMenu => Owner.ItemCount > 0;
        public ExpandCollapseState ExpandCollapseState => Owner.ItemCount == 0 ? ExpandCollapseState.LeafNode : (Owner.IsSubMenuOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
        public ToggleState ToggleState => Owner.IsChecked ? ToggleState.On : ToggleState.Off;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.MenuItem;
        public void Expand() => Owner.SetCurrentValue(MenuItem.IsSubMenuOpenProperty, true);
        public void Collapse() => Owner.SetCurrentValue(MenuItem.IsSubMenuOpenProperty, false);
        void IInvokeProvider.Invoke() => Owner.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent, Owner));
        void IToggleProvider.Toggle() => Owner.SetCurrentValue(MenuItem.IsCheckedProperty, !Owner.IsChecked);
    }

    public partial class NativeMenuBarAutomationPeer
    {
        public NativeMenuBarAutomationPeer(NativeMenuBar owner) : base(owner) { }
        protected internal NativeMenuBarAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.MenuBar;
    }

    public partial class PipsPagerAutomationPeer
    {
        public PipsPagerAutomationPeer(PipsPager owner) : base(owner) { }
        protected internal PipsPagerAutomationPeer() : base() { }
        public new PipsPager Owner => (PipsPager)base.Owner;
        public bool CanSelectMultiple => false;
        public bool IsSelectionRequired => true;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.List;
        protected override string GetClassNameCore() => "PipsPager";
        protected override string? GetNameCore() => base.GetNameCore();
        public IReadOnlyList<AutomationPeer> GetSelection() => Array.Empty<AutomationPeer>();
    }

    public partial class ScrollViewerAutomationPeer
    {
        public ScrollViewerAutomationPeer(ScrollViewer owner) : base(owner) { }
        protected internal ScrollViewerAutomationPeer() : base() { }
        public new ScrollViewer Owner => (ScrollViewer)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ScrollViewer;
    }

    public partial class ContentPageAutomationPeer
    {
        public ContentPageAutomationPeer(ContentPage owner) : base(owner) { }
        protected internal ContentPageAutomationPeer() : base() { }
        public new ContentPage Owner => (ContentPage)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString();
        protected override string GetClassNameCore() => "ContentPage";
    }

    public partial class NavigationPageAutomationPeer
    {
        public NavigationPageAutomationPeer(NavigationPage owner) : base(owner) { }
        protected internal NavigationPageAutomationPeer() : base() { }
        public new NavigationPage Owner => (NavigationPage)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString() ?? Owner.CurrentPage?.Header?.ToString();
        protected override string GetClassNameCore() => "NavigationPage";
    }

    public partial class TabbedPageAutomationPeer
    {
        public TabbedPageAutomationPeer(TabbedPage owner) : base(owner) { }
        protected internal TabbedPageAutomationPeer() : base() { }
        public new TabbedPage Owner => (TabbedPage)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString();
        protected override string GetClassNameCore() => "TabbedPage";
    }

    public partial class CarouselPageAutomationPeer
    {
        public CarouselPageAutomationPeer(CarouselPage owner) : base(owner) { }
        protected internal CarouselPageAutomationPeer() : base() { }
        public new CarouselPage Owner => (CarouselPage)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString();
        protected override string GetClassNameCore() => "CarouselPage";
    }

    public partial class DrawerPageAutomationPeer
    {
        public DrawerPageAutomationPeer(DrawerPage owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == DrawerPage.IsOpenProperty)
                    RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                        e.GetOldValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed,
                        e.GetNewValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
            };
        }
        protected internal DrawerPageAutomationPeer() : base() { }
        public new DrawerPage Owner => (DrawerPage)base.Owner;
        public bool ShowsMenu => false;
        public ExpandCollapseState ExpandCollapseState => Owner.IsOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Pane;
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Header?.ToString();
        protected override string GetClassNameCore() => "DrawerPage";
        public void Expand() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(DrawerPage.IsOpenProperty, true); }
        public void Collapse() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(DrawerPage.IsOpenProperty, false); }
    }

    public partial class WindowBaseAutomationPeer
    {
        public WindowBaseAutomationPeer(WindowBase owner) : base(owner) { }
        protected internal WindowBaseAutomationPeer() : base() { }
        public new WindowBase Owner => (WindowBase)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Window;
    }

    public partial class WindowAutomationPeer
    {
        public WindowAutomationPeer(Window owner) : base(owner) { }
        protected internal WindowAutomationPeer() : base() { }
        public new Window Owner => (Window)base.Owner;
        protected override IReadOnlyList<AutomationPeer> GetChildrenCore() => base.GetChildrenCore();
        protected override string? GetNameCore() => base.GetNameCore() ?? Owner.Title;
    }

    public partial class PopupAutomationPeer
    {
        public PopupAutomationPeer(Popup owner) : base(owner) { }
        protected internal PopupAutomationPeer() : base() { }
        public new Popup Owner => (Popup)base.Owner;
        protected override IReadOnlyList<AutomationPeer> GetChildrenCore() => base.GetChildrenCore();
        protected override bool IsContentElementCore() => false;
        protected override bool IsControlElementCore() => false;
    }

    public partial class PopupRootAutomationPeer
    {
        public PopupRootAutomationPeer(PopupRoot owner) : base(owner) { }
        protected internal PopupRootAutomationPeer() : base() { }
        public new PopupRoot Owner => (PopupRoot)base.Owner;
        protected override AutomationPeer? GetParentCore() => base.GetParentCore();
        protected override bool IsContentElementCore() => false;
        protected override bool IsControlElementCore() => true;
    }

    public partial class ToolTipAutomationPeer
    {
        public ToolTipAutomationPeer(ToolTip owner) : base(owner) { }
        protected internal ToolTipAutomationPeer() : base() { }
        public new ToolTip Owner => (ToolTip)base.Owner;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ToolTip;
        protected override string GetClassNameCore() => "ToolTip";
    }

}


namespace Avalonia.Controls.Automation.Peers
{
    using global::Avalonia.Automation;
    using global::Avalonia.Automation.Peers;
    using global::Avalonia.Automation.Provider;

    public partial class ExpanderAutomationPeer
    {
        public ExpanderAutomationPeer(Control owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == Expander.IsExpandedProperty)
                    RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                        e.GetOldValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed,
                        e.GetNewValue<bool>() ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
            };
        }
        protected internal ExpanderAutomationPeer() : base() { }
        public new Expander Owner => (Expander)base.Owner;
        public bool ShowsMenu => false;
        public ExpandCollapseState ExpandCollapseState => Owner.IsExpanded ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Expander;
        protected override bool IsContentElementCore() => true;
        protected override bool IsControlElementCore() => true;
        public void Expand() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(Expander.IsExpandedProperty, true); }
        public void Collapse() { if (!IsEnabled()) throw new ElementNotEnabledException(); Owner.SetCurrentValue(Expander.IsExpandedProperty, false); }
    }

    public partial class ProgressBarAutomationPeer
    {
        public ProgressBarAutomationPeer(RangeBase owner) : base(owner) { }
        protected internal ProgressBarAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.ProgressBar;
        protected override string GetClassNameCore() => "ProgressBar";
    }

    public partial class UserControlAutomationPeer
    {
        public UserControlAutomationPeer(UserControl owner) : base(owner) { }
        protected internal UserControlAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
    }

    public partial class SliderAutomationPeer
    {
        public SliderAutomationPeer(Slider owner) : base(owner) { }
        protected internal SliderAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Slider;
        protected override string GetClassNameCore() => "Slider";
    }

    public partial class ThumbAutomationPeer
    {
        public ThumbAutomationPeer(Thumb owner) : base(owner) { }
        protected internal ThumbAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Thumb;
        protected override bool IsContentElementCore() => false;
    }

    public partial class ImageAutomationPeer
    {
        public ImageAutomationPeer(Control owner) : base(owner) { }
        protected internal ImageAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Image;
        protected override string GetClassNameCore() => "Image";
    }

    public partial class RadioButtonAutomationPeer
    {
        public RadioButtonAutomationPeer(RadioButton owner) : base(owner) { }
        protected internal RadioButtonAutomationPeer() : base() { }
        public new RadioButton Owner => (RadioButton)base.Owner;
        public bool IsSelected => Owner.IsChecked == true;
        public ISelectionProvider? SelectionContainer => null;
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.RadioButton;
        protected override string GetClassNameCore() => "RadioButton";
        public void Select() => Owner.SetCurrentValue(ToggleButton.IsCheckedProperty, true);
        public void AddToSelection() => Select();
        public void RemoveFromSelection() => Owner.SetCurrentValue(ToggleButton.IsCheckedProperty, false);
    }

    public partial class LabelAutomationPeer
    {
        public LabelAutomationPeer(Label owner) : base(owner) { }
        protected internal LabelAutomationPeer() : base() { }
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;
        protected override string GetClassNameCore() => "Label";
        protected override string? GetNameCore() => base.GetNameCore() ?? (Owner is Label l ? l.Content?.ToString() : null);
    }
}

namespace Avalonia.Controls
{
    public partial class Control
    {
        internal global::Avalonia.Automation.Peers.AutomationPeer CreateAutomationPeerInternal()
            => OnCreateAutomationPeer() ?? new global::Avalonia.Automation.Peers.ControlAutomationPeer(this);

        protected virtual global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer()
            => new global::Avalonia.Automation.Peers.ControlAutomationPeer(this);
    }

    public partial class ContentControl { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ContentControlAutomationPeer(this); }
    public partial class Button { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ButtonAutomationPeer(this); }
    public partial class SplitButton { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.SplitButtonAutomationPeer(this); }
    public partial class ToggleSplitButton { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ToggleSplitButtonAutomationPeer(this); }
    public partial class RadioButton { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.RadioButtonAutomationPeer(this); }
    public partial class TextBlock { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TextBlockAutomationPeer(this); }
    public partial class TextBox { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TextBoxAutomationPeer(this); }
    public partial class Slider { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.SliderAutomationPeer(this); }
    public partial class ProgressBar { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.ProgressBarAutomationPeer(this); }
    public partial class NumericUpDown { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.NumericUpDownAutomationPeer(this); }
    public partial class AutoCompleteBox { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.AutoCompleteBoxAutomationPeer(this); }
    public partial class Calendar { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.CalendarAutomationPeer(this); }
    public partial class CalendarDatePicker { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.CalendarDatePickerAutomationPeer(this); }
    public partial class DatePicker { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.DatePickerAutomationPeer(this); }
    public partial class TimePicker { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TimePickerAutomationPeer(this); }
    public partial class ItemsControl { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ItemsControlAutomationPeer(this); }
    public partial class ListBox { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ListBoxAutomationPeer(this); }
    public partial class ListBoxItem { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ListItemAutomationPeer(this); }
    public partial class ComboBox { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ComboBoxAutomationPeer(this); }
    public partial class TreeView { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TreeViewAutomationPeer(this); }
    public partial class TreeViewItem { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TreeViewItemAutomationPeer(this); }
    public partial class Expander { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.ExpanderAutomationPeer(this); }
    public partial class MenuItem { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.MenuItemAutomationPeer(this); }
    public partial class NativeMenuBar { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.NativeMenuBarAutomationPeer(this); }
    public partial class PipsPager { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.PipsPagerAutomationPeer(this); }
    public partial class ScrollViewer { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ScrollViewerAutomationPeer(this); }
    public partial class ContentPage { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ContentPageAutomationPeer(this); }
    public partial class NavigationPage { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.NavigationPageAutomationPeer(this); }
    public partial class TabbedPage { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.TabbedPageAutomationPeer(this); }
    public partial class CarouselPage { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.CarouselPageAutomationPeer(this); }
    public partial class DrawerPage { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.DrawerPageAutomationPeer(this); }
    public partial class WindowBase { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.WindowBaseAutomationPeer(this); }
    public partial class Window { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.WindowAutomationPeer(this); }
    public partial class Image { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.ImageAutomationPeer(this); }
    public partial class Label { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.LabelAutomationPeer(this); }
    public partial class ToolTip { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ToolTipAutomationPeer(this); }
    public partial class UserControl { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.UserControlAutomationPeer(this); }
}

namespace Avalonia.Controls.Primitives
{
    public partial class ToggleButton { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ToggleButtonAutomationPeer(this); }
    public partial class ScrollBar { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.ScrollBarAutomationPeer(this); }
    public partial class Thumb { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Controls.Automation.Peers.ThumbAutomationPeer(this); }
    public partial class Popup { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.PopupAutomationPeer(this); }
    public partial class PopupRoot { protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer() => new global::Avalonia.Automation.Peers.PopupRootAutomationPeer(this); }
}
