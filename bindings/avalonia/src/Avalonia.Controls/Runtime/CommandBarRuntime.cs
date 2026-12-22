#nullable enable
namespace Avalonia.Controls
{
    /// <summary>.NET has the lists an application fills, FerroUI decides which commands the bar shows.</summary>
    public partial class CommandBar
    {
        /// <summary>FerroUI places the commands again: it gets them as they are in the lists.</summary>
        private void RequestDynamicOverflowUpdate()
        {
            ChangeBelow(FerroBelow.Primary, 0, null, GetValue(PrimaryCommandsProperty)?.ToArray());
            ChangeBelow(FerroBelow.Secondary, 0, null, GetValue(SecondaryCommandsProperty)?.ToArray());
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            base.ElementChildrenChanged(which, at, removed, added);
            if ((FerroBelow)which is not (FerroBelow.Shown or FerroBelow.Overflow)) return;
            var shown = which == (int)FerroBelow.Shown ? _visiblePrimaryCommands : _overflowItems;
            // Not among them is what FerroUI made itself, the line between the commands and the secondary ones.
            ICommandBarElement[] now = [.. Below((FerroBelow)which).OfType<ICommandBarElement>()];
            RemoveMissingCommands(shown, now);
            ArrangeCommands(shown, now);
        }
    }
}
