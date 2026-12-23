# Flux Relay

Flux Relay is a standalone magnetic physics puzzle game built from FerroUI
controls. Launch energy capsules across a machine, redirect them with magnetic
fields and gravity, and deliver the room's quota before running out of launches.
The six-room campaign introduces new obstacles and physical mechanisms, records
your best result, and unlocks the next room when its delivery objective is met.

The playfield is a real control tree: capsules are buttons, magnetic nodes are
toggle buttons, receivers and machinery use ordinary layout/content controls,
and aim, power, progress, campaign selection and game actions use the stock WinUI
theme. There is no custom game renderer, painted HUD, or replacement control
template.

![Flux Relay: the final machine in the built-in dark theme](../../docs/images/physics/flux-relay-machine-dark.png)

Actual control captures: [light theme](../../docs/images/physics/flux-relay-light.png)
and [compact desktop layout](../../docs/images/physics/flux-relay-compact.png).

## Run

From the repository root, using the repository's normal native/Skia prerequisites:

```sh
cargo run -p flux-relay
```

The same game is also available under **Games → Flux Relay** in Motion Studio:

```sh
FERROUI_START_PAGE=game cargo run -p physics-sandbox
```

The application starts in dark mode; **Theme** switches the entire application
between the built-in dark and light variants. The game uses a fixed physical
coordinate system inside an adaptive viewbox, so resizing does not change a
capsule's velocity or alter the level's geometry.

Other supported desktop backend configurations use the same feature conventions
as the other FerroUI samples:

```sh
# macOS native Metal
cargo run -p flux-relay --no-default-features --features quartz-metal

# Windows Direct2D
cargo run -p flux-relay --no-default-features --features direct2d

# Close automatically for a native startup smoke test.
FERROUI_SMOKE_EXIT_MS=1500 cargo run -p flux-relay
```

## Play

1. Read the room objective and hint, then set **Aim** and **Power**. The opening
   room starts with a viable shot, so the first launch demonstrates the complete
   flight and delivery without requiring trial-and-error setup.
2. Choose **Launch**. The capsule is an actual rigid body: gravity, collision
   material, moving machinery and enabled fields determine its path.
3. Change the magnetic switches or gravity direction to steer the flight. A
   **Pulse** spends one of the room's limited impulses to push every active
   capsule rightward and upward; it changes velocity rather than teleporting
   cargo. You can also tap a flying capsule: its standard Button activates on
   press, so the fast-moving target does not have to remain under the pointer
   until release.
4. Deliver the requested capsule quota. A receiver only awards a delivery once;
   completed rooms show their score and star rating and unlock **Next**.
5. Use **Retry** to rebuild the current machine and replenish its resources.
   Campaign progress and the best completed-room results remain available for
   replay during the current application session.

**Pause** stops physical time, and **Resume** continues the same bodies and
velocities. A failed attempt remains retryable. The campaign buttons permit
replaying unlocked rooms; completing an earlier room does not erase subsequent
unlocks. Native sliders support arrow-key adjustment and the normal tab order
keeps the commands accessible without a mouse.

Campaign progress is currently session-local. Retries, room replay and navigation
away from and back to the game in Motion Studio preserve the current session.
Closing the standalone application resets its progress. The game does not write
save files or make network requests.

### Campaign

| Room | Physical idea |
|---|---|
| First light | Follow a ballistic arc and make the first two deliveries |
| Magnetic turn | Use an attractor to bend a flight toward a high receiver |
| Crosswind | Combine an air stream with gravity and collision geometry |
| Clockwork | Pass a paddle driven by an actual motorized revolute joint |
| Upside down | Change the direction of gravity to reach the upper dock |
| Resonance | Combine field controls, obstacles and moving machinery |

Each delivery earns 100 points. Completing a room adds bonuses for unused
launches, unused pulses and elapsed simulation time. Three stars require exactly
the needed launches and no pulses; one extra launch allows two stars. Pause time
does not advance the scoring clock.

### Keyboard

Commands are scoped to keyboard focus within the game. Native controls retain
their normal key behavior.

| Key | Action |
|---|---|
| F5 | Launch |
| Space | Activate the focused native control; launch when no child control handles Space |
| P or Escape | Pause / resume |
| R | Retry the current room |
| N | Enter the next unlocked room after a win |
| Tab / Shift+Tab | Move between standard controls |
| Arrow keys on a slider | Adjust aim or launch power |

## Engine and UI design

The game separates physical simulation and rules from controls:

| File | Responsibility |
|---|---|
| [model.rs](model.rs) | Physics world, fixed stepping, commands, deliveries, scoring, budgets and campaign state |
| [levels.rs](levels.rs) | Authored rooms, physical mechanism and field definitions |
| [model_tests.rs](model_tests.rs) | Model and real-physics campaign regressions |
| [ui.rs](ui.rs) | Stock controls, command bindings, clock lifetime and persistent body presentation |
| [main.rs](main.rs) | Native desktop application and theme setup |
| [preview.rs](preview.rs) | Skia capture host and actual-control interaction scenarios |
| [theme.rs](theme.rs) | Repository-provided Fluent symbol font registration |

The model consumes only `ferroui-physics`. It does not depend on window creation,
Skia, control templates or input devices. Its public commands are the same ones
used by the game UI; the test campaign cannot teleport bodies or directly award
deliveries.

Controls keep stable identities throughout a room. Physics updates persistent
render transforms, preserving the visual/logical tree and transformed hit
testing without setting layout positions every frame. A uniform world scale
separates simulation units from display pixels. The scene is rebuilt deliberately
on retry or level change, releasing the previous room's controls and bindings.

The UI timer advances the model while a running game is attached to its window.
Ready, paused and completed rooms stop requesting simulation ticks; detaching the
game also stops the clock even if application code retains its controls. An
attached running session resumes normally. The expandable diagnostics report
actual simulation state and update counts.

## Model validation

The rules and authored shots can be tested without building the UI or native
rendering dependencies:

```sh
cargo test -p flux-relay --no-default-features --lib --locked
```

The model suite exercises campaign progression through physical simulation,
score/resource accounting, pause/restart behavior, command bounds and finite
body state. Successful shot sequences use ordinary launch/aim/power/field/gravity
commands and the same fixed-step simulation as interactive play.

## Actual-control captures and interaction scenarios

The preview executable uses the real game UI, stock WinUI resources, a FerroUI
headless window, and Skia rendering. Its arguments are:

```text
flux-relay-preview [light|dark] output.png width height [scenario]
```

Available scenarios:

| Scenario | Behavior |
|---|---|
| `still` | Capture the initial room, with its simulation clock stopped |
| `flight` | Launch through routed pointer input, advance a real flight, then pause for capture |
| `victory` | Deliver the introductory room's quota using actual launch controls and capture its completed state |
| `play` | Verify input, persistent moving controls, pause/resume, real delivery/win/unlock, fields, gravity, pulse/retry, campaign selection, theme switching and compact layout |
| `lifecycle` | Run `play`, verify retained detach/reattach, then dispose the page owner through conditional navigation and build fresh controls around the same session; verify preserved bodies, settings, records, clock restart and inert old commands |
| `campaign` | Configure each reference shot through native sliders and field/gravity commands; complete all six rooms through normal launches and verify every three-star result, unlock and stopped completion clock |
| `machine` | Complete the first five rooms through the same controls, then launch and pause a real flight in the final room for capture |

```sh
cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- dark flux-relay-dark.png 1320 900 still

cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- light flux-relay-flight.png 1320 900 flight

cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- dark flux-relay-play.png 1320 900 play

cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- light flux-relay-lifecycle.png 960 800 lifecycle

cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- dark flux-relay-campaign.png 1320 900 campaign

cargo run -p flux-relay --no-default-features --features preview \
  --bin flux-relay-preview -- dark flux-relay-machine.png 1320 900 machine
```

Launches in the interaction scenarios use routed pointer input; aim and power use
routed keyboard input. Other command checks invoke the native button's click
action. Assertions inspect the real model and retained controls. A failed
scenario still saves its rendered frame for diagnosis and returns an error.
Campaign and machine scenarios set the native sliders to the reference shot
values; the sliders' normal change handlers apply the game commands. There are
no position or score overrides. Set `FERROUI_FLUX_TRACE_INPUT=1` to log pointer
coordinates, actual hit-test targets and button press state while diagnosing
moving-control interactions.

These commands are reproducible validation entry points. A successful local
headless run establishes the behavior of that backend and environment; it is not
a claim about physical-GPU throughput or native runtime coverage on other
platforms.

### Validation recorded for this pass

Validated on Linux using the actual sample controls and Skia headless rendering:

| Check | Result |
|---|---|
| Renderer-independent model tests | 12 passed, including all six real-physics campaign solutions and collision/field/motor regressions |
| All-targets preview build | Passed for `flux-relay` and the embedding `physics-sandbox` sample |
| Default desktop configuration | Compile check passed for both sample crates |
| Complete campaign, dark 1320×900 | All six rooms completed through the UI with three stars; records, unlocks and stopped completion clocks verified |
| Lifecycle scenario, light and dark 960×800 | Passed concurrently on the same CPU, including the full play scenario, compact field-control synchronization, retained detach/reattach and fresh-page reconstruction around the same session |
| Initial room, light 1320×900 | Rendered and captured |
| Compact room, dark 760×720 | Rendered and captured |
| Final machine, dark 1320×900 | First five rooms completed through controls; final-room flight launched, paused and captured |
| Motion Studio embedding, dark 1320×900 | Game page rendered successfully |
| Focused Viewbox public contract | One regression passed; the full View unit-test build did not complete in this runner |

The moving-capsule interaction was also checked through real pointer routing:
hit testing reached the retained capsule control, its on-press action consumed
one pulse, and the control continued moving. Final captures flush pending
layout/render work and assert that a ready, paused or completed game does not
advance its simulation clock while the frame is captured.

The navigation check uses the same conditional reactive page-host pattern as
Motion Studio. It retains the old capsule and launch button while disposing their
page owner, then verifies that the replacement page creates different controls
without resetting body poses, room settings, resources or campaign records. It
waits for an actual resumed physics step with a bounded deadline, verifies that
time spent away is not replayed, and checks that invoking an old retained launch
button cannot change the game. This avoids assuming that a background timer must
fire within a fixed delay during expensive initial layout.

The preview checks validate these UI workflows and lifecycle contracts. Native
Windows/macOS runtime, physical GPUs and deployed browser/mobile applications
were not exercised by this validation.
