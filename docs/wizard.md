# Guided workflows

`ferroui-controls-wizard` (`src/FerroUI.Controls.Wizard`) guides a user through a workflow over the
application's own controls. The engine has no document, command, executor or browser dependency;
the controls show its state and raise events.

| Part | What it does |
| --- | --- |
| `WizardDefinition`, `WizardStepDefinition`, `WizardRequirement`, `WizardCompletionRule` | The steps of a workflow, what each needs and how it is completed. Plain `serde` data, validated when a session starts. |
| `WizardSession`, `WizardStatus`, `WizardStepReadiness`, `WizardAdvance` | The current step, live conditions, completion evidence and navigation. |
| `WizardActionTicket`, `WizardActionOutcome` | The correlation of one host operation and its result. |
| `WizardCheckpoint`, `WizardError` | Conservative bookmarks and the errors of the engine. |
| `Wizard` | The control: header, instructions of the current step, the host's content and the navigation. |
| `WizardHeader`, `WizardStepView`, `WizardFooter` (namespace `FerroUI.Controls.Primitives`) | The parts, for a host that puts them into rows of its own shell. |

The crate came from Pdf Studio and joined the framework with #1638 (see "Origin" at the end).

## Completion is explicit

| Rule | Evidence before Next | Use |
| --- | --- | --- |
| `Acknowledge` | The user's Next | Instructions, a review that claims no operation happened |
| `Condition(key)` | A current boolean of the host | A document is open, the input is valid, something is selected |
| `Action(key)` | A successful receipt for this step's outstanding ticket | Any real operation: editing, importing, exporting, signing |

Requirements gate a step and the start of its action. The engine does not run commands, show
file pickers or take a click for successful work. A successful operation may consume a
prerequisite (deleting a selection clears it) without blocking the next step.

```rust
use ferroui_controls_wizard::{WizardActionOutcome, WizardDefinition, WizardSession, WizardStepDefinition};

let definition = WizardDefinition::new("resize", "Resize an object", vec![
    WizardStepDefinition::condition("select", "Select an object", "Select the object on the page.", "has-selection")
        .with_target("canvas"),
    WizardStepDefinition::action("apply", "Set the size", "Enter the size and choose Apply.", "object.resize")
        .requires("has-selection", "Select an object before applying a size.")
        .requires("valid-size", "Enter a positive width and height."),
    WizardStepDefinition::acknowledge("review", "Review the result", "Inspect the object before finishing the guide."),
]).with_revision(1);

let mut guide = WizardSession::start(definition, "document:42")?;
guide.set_condition("has-selection", true);
guide.set_condition("valid-size", true);
guide.next()?;
// Capture the ticket when the real operation starts; resolve it with its real result.
let ticket = guide.begin_action("object.resize")?;
guide.resolve_action(ticket.token(), WizardActionOutcome::Succeeded)?;
guide.next()?;
# Ok::<(), ferroui_controls_wizard::WizardError>(())
```

## Connecting asynchronous operations

Keep one authoritative session in the host's state and update it when work completes, instead of
resolving a captured, outdated clone.

1. The host's command handler calls `begin_action` only if the current step expects that command.
2. It carries `ticket.token()` with that one operation through any worker or bridge.
3. It waits for the operation's actual result.
4. It calls `resolve_action(token, outcome)` on the current session. `StaleAction` is an obsolete
   receipt, not a reason to retry.
5. It sets the new session on the `Wizard`. Success makes Next available; it does not advance.

`Failed(message)` and `Cancelled` clear the ticket, keep the step incomplete, show the message and
allow a retry. A second action cannot start while one is pending; Back and Next are blocked during
work. Closing the guide does not cancel the host operation. Tickets are correlation values, not
credentials; their tokens are strings so that JavaScript and JSON keep them exactly.

## Navigation, scope and invalidation

- `current_step`, `current_index`, `total_steps`, `status` and `completed_count` give progress.
- `readiness` distinguishes ready, unmet requirements, waiting for an action, an action in progress
  and an inactive guide; `can_advance` and `blocking_reasons` are what the footer shows.
- `next` returns `WizardAdvance::Step { index }` or `WizardAdvance::Completed`; `back` from a
  completed guide reopens its last step; `go_to` reviews reachable steps only.
- `set_condition` accepts the keys the definition uses and returns whether a value changed.
- `restart` clears navigation and evidence and keeps the live inputs; `rebind_scope` with a new
  scope also clears the inputs; `invalidate_from(step)` withdraws the evidence of that step and the
  later ones; `cancel` closes the guide and refuses later receipts.

## The Wizard control

```xml
<Wizard Session="{Binding Guide}"
        IsHelpButtonVisible="True"
        NextRequested="OnNext"
        BackRequested="OnBack"
        CloseRequested="OnClose">
  <local:ExportOptions />
</Wizard>
```

| Member | Kind | Meaning |
| --- | --- | --- |
| `Session` | property | The session shown. |
| `IsCompact` | property | Shorter insets and titles on one line; buttons keep 44 pixel targets. |
| `IsHelpButtonVisible`, `IsCancelButtonVisible` | properties | Which buttons are shown. |
| `Content` | property | The host's real feature controls, under the instructions in the scrollable body. |
| `BackRequested`, `NextRequested`, `CloseRequested`, `HelpRequested` | routed events (bubble) | Requests to the host. Done of a finished guide raises `CloseRequested`. |

The parts have the same `Session` and `IsCompact` properties. `WizardHeader` shows `Title`,
`ProgressText`, `ProgressValue`, `ProgressMaximum` and `IsBusy`, with `ProgressFormat` (`Step {0} of
{1}`), `CompletedText` and `ClosedText` for localization. `WizardStepView` shows `StepTitle`,
`Instruction`, `ErrorText` and `StatusText`. `WizardFooter` shows `CanGoBack`, `CanGoNext`,
`IsFinished`, `NextButtonText` and `NextButtonHelpText`, with `BackText`, `NextText`,
`FinishText`, `DoneText` and `CancelText`. A host that must keep a live canvas under the same
parent while guidance opens and closes puts the header and footer into its own shell rows and the
step view above its controls; the events bubble from the parts as from the `Wizard`. No Enter key
handler takes key input from the host's fields.

## Conservative bookmarks

`checkpoint` returns a `WizardCheckpoint` with the schema, the definition's identity, revision and
fingerprint, the scope, the current step and the acknowledged instructional steps.
`WizardSession::restore` checks it against the current definition and scope and resumes at the
first condition or operation that needs the host's current state; it never replays work or
restores a claim that an operation succeeded. The fingerprint detects a changed definition; it is
not a signature, and a checkpoint is not an authorization boundary.

## Themes

Control themes for the Fluent, Simple and WinUI themes:

```xml
<StyleInclude Source="ferres://FerroUI.Controls.Wizard/Themes/WinUI/WinUI.xaml" />
```

or, in code, `styles.add(WizardWinUITheme::new().as_style())` (`WizardFluentTheme`,
`WizardSimpleTheme`), which links that theme's styles alone. The crate is not part of the facade
or of the base themes. The types are in the default XML namespace, the parts included. With the
feature `view` the crate has the elements of the declarative API (`wizard()`, `wizard_header()`,
`wizard_step_view()`, `wizard_footer()` in `ferroui_controls_wizard::view`).

## Origin

The crate was written in Pdf Studio as `ferroui-wizard` (commit `de7a11c` of that repository, its
only commit there) and moved here with #1638. Its definition and session code and their tests are
carried over with framework names (`StepDefinition` to `WizardStepDefinition`, `Requirement` to
`WizardRequirement`, `CompletionRule` to `WizardCompletionRule`, `ActionOutcome` to
`WizardActionOutcome`, `ActionTicket` to `WizardActionTicket`, `Advance` to `WizardAdvance`,
`StepReadiness` to `WizardStepReadiness`). Its declarative presentation functions
(`wizard_header`, `wizard_step`, `wizard_footer`, `wizard_frame`) became the `Wizard` control and
its parts, with control themes, markup and localizable labels.
