#nullable enable
using System;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Templates;

namespace Avalonia.Controls
{
    /// <summary>Shows the content of the selected tab in the part of the template for it. FerroUI does this for its own
    /// template, and moves between the two parts where there is a transition.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("SelectedIndex")]
    public partial class TabControl
    {
        private ContentPresenter? _contentPart;
        private Control? _shown;

        protected virtual bool RegisterContentPresenter(ContentPresenter presenter)
        {
            if (presenter.Name != "PART_SelectedContentHost") return false;
            _contentPart = presenter;
            return true;
        }

        private protected override void OnOwnTemplateApplied(Primitives.TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            _contentPart = null;
            if (e.NameScope.Find<ContentPresenter>("PART_SelectedContentHost") is { } part) RegisterContentPresenter(part);
            ShowSelected();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedIndexProperty || change.Property == ContentTemplateProperty) ShowSelected();
        }

        internal override void ElementContainerPrepared(Visual? element, int index)
        {
            base.ElementContainerPrepared(element, index);
            if (index == SelectedIndex) ShowSelected(element as Control);
        }

        internal override void ElementClearContainer(Visual? element)
        {
            base.ElementClearContainer(element);
            if (ReferenceEquals(element, _shown)) ShowSelected(null);
        }

        private void ShowSelected() => ShowSelected(SelectedIndex < 0 ? null : ContainerFromIndex(SelectedIndex));

        private void ShowSelected(Control? container)
        {
            if (!ReferenceEquals(container, _shown))
            {
                if (_shown != null) _shown.PropertyChanged -= OnShownChanged;
                _shown = container;
                if (container != null) container.PropertyChanged += OnShownChanged;
            }
            var content = container?.GetValue(ContentControl.ContentProperty);
            var template = container is null ? null : container.GetValue(ContentControl.ContentTemplateProperty) ?? ContentTemplate;
            // What is shown by the template before has no place in the next one.
            if (!ReferenceEquals(template, SelectedContentTemplate)) Set(SelectedContentTemplateProperty, null);
            Set(SelectedContentProperty, content);
            Set(SelectedContentTemplateProperty, template);
            if (_contentPart is not { } part) return;
            if (!ReferenceEquals(part.Content, content)) part.Content = null;
            part.ContentTemplate = template;
            part.Content = content;
            if (content is Control && template is null) part.DataContext = container!.DataContext;
        }

        private void Set<T>(DirectPropertyBase<T> property, T? value)
        {
            var before = GetValue(property);
            if (ReferenceEquals(before, value)) return;
            SetDirectStoreValue(property, value);
            RaisePropertyChanged(property, before, value!);
        }

        private void OnShownChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == ContentControl.ContentProperty || e.Property == ContentControl.ContentTemplateProperty || e.Property == DataContextProperty) ShowSelected(_shown);
        }
    }
}
