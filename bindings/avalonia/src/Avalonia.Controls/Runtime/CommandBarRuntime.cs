#nullable enable
// The commands of a command bar: .NET has the lists an application fills, FerroUI decides which commands it shows.
namespace Avalonia.Controls
{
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
            // Not among them is what FerroUI made itself, the line between the commands and the secondary ones.
            if (which is (int)FerroBelow.Shown) Arrange(_visiblePrimaryCommands);
            else if (which is (int)FerroBelow.Overflow) Arrange(_overflowItems);

            void Arrange(System.Collections.ObjectModel.ObservableCollection<ICommandBarElement> shown)
                => ChildrenLink<ICommandBarElement>.Arrange(shown, [.. Below((FerroBelow)which).OfType<ICommandBarElement>()], shown.Move, static change => change());
        }
    }
}
