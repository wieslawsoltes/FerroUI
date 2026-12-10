# Known warnings: controls, control crates and themes

The warnings of `ferroui-controls`, the control crates (`ferroui-controls-*`) and the theme
crates that are left in the code on purpose, because a fix could change the performance of a
hot path or the layout of a hot type. Each one stays as it is until a run of the local
performance gate shows that its fix is neutral. The code carries no `allow` attribute for them;
this file is the list of known exceptions the warnings-as-errors gate (#2051) reads.

The warnings removed in the clean-up (#2045) are not listed here.

| Location | Lint | Why it is left | What a fix needs |
|---|---|---|---|
| `src/FerroUI.Controls/navigation_view_item.rs:143` | `dead_code`: field `presenter` is never read | The field belongs to the template parts of `NavigationViewItem`, held by every item of a navigation view. Removing it changes the size of each item and drops a name lookup from `on_apply_template`, which runs for every item when the tree is templated (styling, trees and the gauntlet). | Remove the field and its `NavigationViewItemPresenter` lookup, then run the gate (`styling_subsystem`, `trees`, gauntlet) and confirm the item size and the template application time do not grow. |
