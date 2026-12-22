#nullable enable
using Avalonia.Controls.Platform;
using Avalonia.Controls.Presenters;
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private Avalonia.Controls.Templates.DataTemplates? _dataTemplates { get => OfControl?.DataTemplates; set => MakeOfControl().DataTemplates = Templates.NativeContent.Tie(this, value!); }
    }

}

namespace Avalonia.Controls.Primitives
{
    public partial class HeaderedItemsControl
    {
        /// <summary>The items control whose container this is, until this is in the tree, where the data templates are.</summary>
        private ItemsControl? _prepareItemContainerOnAttach { get; set { field = value; if (value != null) HearTrees(); } }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Func<ContentPresenter, bool>)RegisterContentPresenter) ? FerroHooks.Presenters : 0);
        internal override bool ElementRegisterPresenter(nint presenter) => RegisterContentPresenter((ContentPresenter)At(presenter)!);
        protected virtual bool RegisterContentPresenter(ContentPresenter presenter) => Templates.NativeContent.Register(this, presenter);
    }

    public partial class HeaderedSelectingItemsControl
    {
        /// <summary>The items control whose container this is, until this is in the tree, where the data templates are.</summary>
        private ItemsControl? _prepareItemContainerOnAttach { get; set { field = value; if (value != null) HearTrees(); } }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Func<ContentPresenter, bool>)RegisterContentPresenter) ? FerroHooks.Presenters : 0);
        internal override bool ElementRegisterPresenter(nint presenter) => RegisterContentPresenter((ContentPresenter)At(presenter)!);
        protected virtual bool RegisterContentPresenter(ContentPresenter presenter) => Templates.NativeContent.Register(this, presenter);
    }
}

namespace Avalonia.Controls.Primitives.PopupPositioning
{
    /// <summary>Places a popup of .NET where FerroUI places its own.</summary>
    public unsafe partial class ManagedPopupPositioner
    {

        public void Update(PopupPositionerParameters parameters)
        {
            if (_popup is null) return;
            var screens = _popup.Screens?.Select(static screen => screen._held).ToArray() ?? [];
            Rect place;
            fixed (ManagedPopupPositionerScreenInfo.Held* first = screens)
                FerroAbi.Check(FerroAbi.ferro_managed_popup_positioner_place_by_value(parameters.Size, parameters.Deflate, parameters.AnchorRectangle, (int)parameters.Anchor, (int)parameters.Gravity,
                    (int)parameters.ConstraintAdjustment, parameters.Offset, _popup.ParentClientAreaScreenGeometry, _popup.Scaling, first, screens.Length, &place));
            _popup.MoveAndResize(place.Position, place.Size);
        }
    }
}
