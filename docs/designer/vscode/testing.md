---
title: "Test UI and review visual changes"
description: "Run native XAML and RSX scenarios, compare screenshots with a Git branch, and approve checked baselines from VS Code, Studio, MCP, or CI."
---

## Run saved UI scenarios

Open a workspace containing the [Task filter and Status indicator examples](../samples/scenarios). In VS Code, **Testing → FerroUI Scenarios** finds saved files ending in `*.ferroui-scenario.json`. The list follows additions, renames, and deletions. Run one test or the selected set. FerroUI opens a fresh native preview for each scenario, sends its input, and checks rendered properties, accessibility, and screenshots.

Use a FerroUI selector such as `#Filter` for interaction and property assertions. For an RSX file with multiple invocations, add a zero-based UTF-16 `caret` with `line` and `character`. Document, stage set, and baseline paths are relative to the scenario file. A saved `.ferrostages` flow can exercise the prototype player, including overlays, focus, keyboard input, and settled transitions. [Scenario format](../../../editors/vscode/README.md#native-ui-scenarios) · [Prototype transitions](motion.md#set-a-prototype-transition)

A normal test run checks the PNG in your working copy. A missing baseline or a visual difference above the specified tolerance fails the matching screenshot assertion. **Test Results** links to the available expected, actual, and difference images. The samples commit their approved PNGs alongside the scenarios. Use a consistent rendering host and fonts when screenshots contain text.

VS Code keeps the generated images for the current extension session. Use the CLI artifact directory for a review you need to retain.

## Review and approve a screenshot

1. Open a scenario and select the compare icon in its editor toolbar, or choose **Review FerroUI Screenshot Baselines** in Testing. **FerroUI: Review Scenario Baselines** also lets you choose a saved scenario from the Command Palette.
2. Use **Side by side**, **Overlay**, or **Highlight differences**. The overlay slider reveals the current image over the expected image. Magenta marks changed pixels outside the channel tolerance. The screenshot picker appears when the scenario captures several steps.
3. Select **Approve** to update the one PNG you reviewed. The runner repeats the saved scenario and verifies its source, the capture, the current baseline, and the Git checkout. If another assertion fails or the review is stale, run the review again after resolving the issue.
4. Run the normal test and commit the approved PNG with the corresponding source and scenario. A new PNG can be approved from the same view after its assertions pass.

![VS Code Test Results and the expected and actual native screenshots from a Git review](../images/vscode-scenario-review.png)

![Highlight differences shows changed pixels in the native capture](../images/vscode-scenario-difference.png)

Studio offers **Review scenario baselines** from the Project toolbar. Open the project folder first, choose a saved scenario, and run it in the comparison window. Use the difference icon to inspect changed pixels and the check icon to approve the selected image. Studio looks for the companion `ferroui-designer-preview` executable beside itself or on PATH. A source checkout can build both with `cargo build -p designer-studio -p ferroui-designer-preview`. Set `FERROUI_DESIGNER_PREVIEW` to the executable path when the helper is elsewhere. [Studio guide](../README.md)

## Compare against Git

Run **FerroUI: Compare Scenario Baselines with Git** and choose a local branch, tag, or commit. You can also set `ferroui.scenarios.baselineRef` for routine review, or enter the reference in Studio. FerroUI reads the recorded PNG from the merge base of that reference and the current checkout. A missing image in that commit appears as a new screenshot.

The comparison displays the historical image beside the current live capture. **Baseline verified** describes the working-copy PNG, so an approved feature branch can pass its tests and still show its proposed changes from the merge base. Approval updates the current workspace PNG. Commit and review that file through your normal Git workflow.

A shallow checkout needs enough local history to find both sides and their merge base. The review displays the resolved commit so you can confirm which image it used. [Git merge-base](https://git-scm.com/docs/git-merge-base)

## Run a suite in CI

Run the installed native preview helper from your project root, or put its build directory on PATH. Pass the scenario directory to `--scenario-suite`. The suite discovers saved scenarios recursively and writes one JSON report with per-case results. The command exits unsuccessfully if any scenario fails to render or an assertion fails.

```sh
mkdir -p scenario-results
ferroui-designer-preview --scenario-suite tests/ui --workspace "$PWD" \
    --artifacts "$PWD/scenario-results" > scenario-results/report.json
```

Publish `scenario-results` even when the step fails. Open `review.html` from the downloaded artifact to inspect each assertion and its available PNG evidence. The directory also contains the JSON summary. A branch-aware job can pass `--baseline-ref origin/main` to collect historical comparisons in the same run. On a pull request, check out the feature head with its history and fetch the intended base ref before running. The pass or fail result is based on the working-copy PNGs, interaction, and accessibility assertions.

FerroUI's own [Visual Designer workflow](../../../.github/workflows/designer.yml) runs the XAML and RSX sample suite with its compiled preview helper and uploads the reports. Single-case runs use `--scenario <file>`. For a single-case review, add `--review-baselines` and optional `--baseline-ref`. An explicit checked approval uses `--approve-baseline <approval>` with the scenario and the same reference. [Scenario tools for agents](reference.md#review-and-approve-a-scenario-with-mcp)

## Test the installed extension with a running app

The extension's `npm test` checks that closing a native helper's stdio pipe during a request reports the failure to the caller. It covers both the message header and body, where a failed write could otherwise trigger an unhandled error in the workbench.

Build the platform VSIX. From `editors/vscode`, run `npm run build` to generate the local test driver, then run `npm run test:vsix -- <package.vsix>`. The runner installs the package into temporary profiles for the minimum supported and current stable versions of VS Code. It reports download, installation, extension test, and cleanup failures by version. Set `FERROUI_TEST_INSTALLED_RUNTIME=1` to compile and run the Release Review fixture through **Run with Hot Reload**. Set `CARGO_TARGET_DIR` to reuse a build cache on the workspace host. [Build a platform package](../../../editors/vscode/README.md#build-a-platform-vsix)

The fixture opens Live App, types Unicode into a native field, checks Tab and Shift+Tab, and saves XAML and RSX edits in place. A rejected XAML save, a failed Cargo compilation, and a candidate startup failure all leave the current app available. A successful Rust rebuild produces a new process and inspector with the fixture’s persisted review count. Live App keeps its editor during the replacement. The test stops the app and removes the temporary profiles and workspace.

With `FERROUI_TEST_INSTALLED_GESTURES=1`, the runtime test also starts a second copy of the warmed fixture outside FerroUI’s process manager. It enables RSX source mapping with `FERROUI_EDITOR_SOURCE=1`, connects through the authenticated VS Code prompt, and opens a pinned Live App editor for each process through the **App Sessions** command. After the managed app rebuilds, **Reveal Source** takes you to the matching RSX control. The test verifies both tabs stay open through replacement. The older process keeps its native frame and selected live property while its stale source actions disappear. **Disconnect** leaves that process available for native input until the test stops it.

Set `FERROUI_TEST_INSTALLED_LLDB_DAP` to the host’s `lldb-dap` executable to run **Run and Debug with Hot Reload** in that test. It hits an authored Rust breakpoint and uses **FerroUI: Continue Paused App** to complete the callback. It verifies that failed candidates keep the original debugger, repeats the breakpoint on the replacement process, and detaches while the app keeps running. On macOS, use the executable reported by `xcrun --find lldb-dap`. The installed-package CI matrix supplies LLDB on each host. [LLDB adapter setup](https://lldb.llvm.org/use/lldbdap.html)

The runner uses a canonical temporary workspace path for the editor and Cargo. On Linux, the debugger fixture resolves symbols locally. If debugger startup fails, the runner starts a fresh app to verify native reload and reports the original debugger failure. [LLDB symbol settings](https://lldb.llvm.org/use/settings.html#symbols)

The fixture repeats **Attach Debugger to This App** and checks that the existing debugger stays attached. It uses **Detach Debugger from This App** on the accepted target and, on Windows, verifies the adapter’s acknowledgement of a non-terminating disconnect. It exercises native input while detached, then reattaches and checks the breakpoint, process, and inspector again. A detach failure reports the adapter’s response, process state, and any connection error.

Set `FERROUI_TEST_HOSTED_APP` to Todo Workbench built with `app-preview,hot-reload,mcp` to also exercise native App Preview through the bundled helper. Use `FERROUI_TEST_HOSTED_SOURCE` to point at its matching Todo Workbench source directory if the app was built from another checkout. FerroUI’s installed-package CI runs both native checks on macOS, Linux, and Windows. [Todo Workbench](../../../samples/TodoWorkbench/README.md)

On Windows with MSVC 14.52, set `LIBCLANG_PATH` to the LLVM `bin` directory for Clang 22 or newer before building the native fixtures. ANGLE uses that library to generate its bindings. The hosted Windows job supplies its own LLVM toolchain. [MSVC compiler compatibility check](https://github.com/microsoft/STL/blob/main/stl/inc/yvals_core.h)

### Replay an installed package in CI

In **Visual designer**, choose the runner that matches the package. Set **Replay the uploaded VSIX from this Visual designer run ID** to the numeric ID of a manual run in this repository. Start the replay when that platform's VSIX appears in the source run's artifacts. The replay tests it in minimum and current stable VS Code with the fixtures from the selected branch. The job summary reports the artifact ID, package revision, test revision, and VSIX SHA-256. Use matching revisions for release verification. [Visual designer workflow](../../../.github/workflows/designer.yml)

The full replay covers installed previews, source operations, cross-view placement, and keyboard editing using the bundled native helpers. Choose `placement` for a retained package that predates the destination picker or the current Outline, Stages, and Timeline checks. This mode exercises the five original mouse routes, exact Undo, and Escape in both XAML and Rust while still running the installed preview checks. Set `FERROUI_TEST_INSTALLED_GESTURES=placement` to use the same mode locally.

To check a change to the editor or its webviews, select **Package the current editor with the replay’s native helpers**. The job builds an installable VSIX from the selected branch and copies its two native executables from the retained archive. The summary records both revisions and both package hashes. Use this mode for editor changes that work with the retained helpers. Use a fresh build from one revision for release verification.

Select **Use Windows desktop input for installed designer gestures** when the Windows runner has an interactive desktop. Use **Run installed VSIX smoke tests** with the replay field empty to build a fresh package and run the app-hosted, hot reload, and LLDB checks.

### Validate a Linux ARM64 workspace package

In the **Visual designer** workflow, enable **Run installed VSIX smoke tests** and select `ubuntu-24.04-arm`. The runner builds the `linux-arm64` VSIX and checks it under both VS Code versions. Download the `ferroui-vsix-Linux-ARM64` artifact from that run. [Visual designer workflow](../../../.github/workflows/designer.yml) · [GitHub-hosted ARM64 runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)

Install the artifact in a **Remote–SSH** window connected to an ARM64 Linux workspace. Open XAML and RSX files, check symbols and native preview frames, and make and undo a source edit through editor MCP. Launch a Cargo app from **App Sessions**, open its **Live App** editor, and verify that its inspector stays associated with the remote application. [Open a remote workspace](README.md#open-a-remote-workspace)

### Check placement across designer views

Copy [PlacementWorkbench.xaml](../../../editors/vscode/test/fixtures/PlacementWorkbench.xaml) and [placement_workbench.rs](../../../editors/vscode/test/fixtures/placement_workbench.rs) into a temporary workspace. Copy [status.png](../samples/scenarios/Baselines/status.png) there as `PlacementBadge.png`. Open **Design** for each source and choose **Select** mode. Open **Toolbox** and **Outline** and set Outline to **Source**. Use the **Resolved** panel as the destination.

| Gesture | Expected result |
| --- | --- |
| Drag a Toolbox TextBox between two controls on the canvas. | The native insertion hint identifies the gap. Releasing adds one TextBox at that position. |
| Drag the same Toolbox control onto the center of the StackPanel in Outline. | The landing marker shows an inside drop. Releasing adds one child to the StackPanel. |
| Select **Second**, then add **First** to the selection in Outline. Drag the group to **Resolved** on the canvas. | Both controls move together and keep their authored order. |
| Drag an authored control from the canvas onto a different position in Outline. | Source reflects the marked Outline position. |
| Open **Assets** and drag the PNG onto the canvas. | XAML adds an Image with a relative URI. Mapped Rust adds an Image with `embedded_image` and `include_bytes!`. |
| Hold a Toolbox drag at the upper or lower edge of a scrollable Source Outline. | The tree continues to scroll while the pointer holds at the edge, and the landing marker follows the row it passes. Move away from the edge, release, or press Escape to stop scrolling. |
| Start a Toolbox drag, wait for a landing hint, then press Escape and release. | The source buffer stays unchanged. |
| Start a Toolbox drag, release over the Canvas toolbar or Outline filter, then drag from there onto the previous landing area. | The first release clears the placement. Both gestures leave the source buffer unchanged. |
| Start a Toolbox drag and release over the source editor. Start a mouse selection at a different position in the editor and move onto the previous landing area before releasing. Then start another Toolbox drag and release at a valid destination. | The mouse selection ends the pending placement and leaves the source buffer unchanged. The new Toolbox drag completes normally with one Undo step. |

For the scrolling check, shrink Outline until several rows extend below the pane, or use a longer source view. After each completed drop, focus the source editor and Undo once. Check that the original source is restored, including surrounding Rust. Record the VS Code version, package platform, and input method for each run. Include a desktop mouse run to cover window-system routing between the docks and editor. [Arrange controls and choose placements](authoring.md#arrange-controls-on-the-canvas-and-in-outline)

On a physical touchscreen, swipe the labels to scroll, then begin placement on the grip of a Toolbox control, Outline row, or raster asset. Keep the primary contact held over the destination while touching and lifting a second finger. The hint follows the primary contact, and its release applies one source edit. Check moving a control from the canvas in **Select** mode and repeat the routes with a pen.

The **Visual designer** workflow runs these routes with the installed VSIX on both VS Code versions. Set `FERROUI_TEST_INSTALLED_GESTURES=1` to include the placement, Stages, and Timeline keyboard checks when running the installed-package check locally. The runner opens XAML and Rust fixtures in its temporary workbench, keeps the mouse button held across webviews, and waits for the landing marker before dropping. It checks continuous Outline scrolling in both directions and the destination picker for control insertion, grouped moves, and raster insertion. It also checks one Undo per edit, Escape cancellation with focus in the drag source, Canvas, Outline, and the source editor, and rejection when the source changes during a gesture or with the picker open. [Place or move controls without dragging](authoring.md#place-or-move-controls-without-dragging)

The installed gesture suite also sends primary and secondary touch events to the designer webviews. It checks grip activation, pointer ownership, and exact Undo for the resulting edit. Run the physical routes above to verify desktop event routing on the device.

The runner scrolls the sidebar to expose Toolbox and Assets before using them as drag sources. It waits for the current frame to enable Toolbox, then checks that the same control remains available after Undo and preview refresh. The grouped drag follows the click that extends the selection. The designer captures the group in the extension host, so the drop uses the ordered selection even while an Outline update is pending. The Canvas checks use **Zoom options** as a focus and release target in both wide and compact designer editors. When a drag fails, the run reports the route, the stage of the gesture, and the mouse input each view received. A failed cancellation also reports which of the source view, landing view, and workbench received Escape. The language, preview, and configured runtime checks still run for that VS Code version. Any failed gesture keeps the installed check failed.

The full renderer check also holds a mouse drag and separately sends a pen move and release over the canvas and Outline. It checks that the source and landing hint stay intact, then verifies that the original mouse release commits one edit and that Undo restores the original source. Use a physical device to check its input routing through the desktop.

For a Windows desktop-input run, also set `FERROUI_TEST_INSTALLED_WINDOWS_POINTER=1` and run the installed check from a signed-in, unlocked Windows desktop. Keep the isolated VS Code test window foreground while the suite runs. It checks the screen coordinate mapping and sends the drag and cancellation through Windows. The source and landing views must receive trusted mouse events with the button held. [Windows SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

### Check Project in the installed workbench

Run the full installed check with `FERROUI_TEST_INSTALLED_GESTURES=1`. The project check opens **New Project** in a temporary workspace, reviews the generated Cargo manifest, and cancels one proposal before anything is written. It creates both the XAML and RSX starters, compares their files with the reviewed plan, and waits for each native Design preview. It also opens **Check Project Toolchain** and verifies the Cargo, compiler, and target entries. [Start a FerroUI project](authoring.md#start-a-ferroui-project)

The Windows check verifies the file URIs produced from native drive and UNC paths. It also confirms that creating a starter inside the workspace opens **Design** in the existing window.

The installed runtime check uses its warmed fixture to run **Run Cargo Binary** through the VS Code task service. It verifies that the task starts, the chosen binary writes its receipt, and the task exits successfully. [Test the installed extension with a running app](#test-the-installed-extension-with-a-running-app)

### Check Scenario Review in the installed workbench

The full installed check also starts from an empty baseline directory. In **Testing**, it runs a XAML scenario with native text input and accessibility assertions, an RSX scenario, and a prototype journey through two stages and an overlay. It approves the native screenshots through **Baseline Review**. The XAML test checks a real Git merge base, opens the overlay and difference views, rejects a stale approval, and reruns the scenario successfully after approval. [Review and approve a screenshot](#review-and-approve-a-screenshot)

### Check Design Handoff and token review in the installed workbench

The full installed workbench run filters for a design asset, opens its import action with Tab and Enter, and verifies the copied bytes. After the import, focus moves to the placement action on the same row. The run refreshes a changed mapping and a changed DTCG value and verifies that the refresh action keeps keyboard focus. [Review design handoff](authoring.md#review-design-handoff) · [Review a token conversion](authoring.md#review-a-design-token-conversion)

### Check Prototype Player in the installed workbench

The full installed renderer check opens a saved Stage Set, restores its graph, and starts the flow from **Prototype**. It follows native keyboard focus through two screens and a modal, closes the modal with Escape, and exits to the flow's play button. The stage set and all three source documents are checked for changes after playback. [Operate a native prototype](motion.md#operate-a-native-prototype)

### Check keyboard editing in Timeline

Open **Timeline** for [ClipSequence.xaml](../samples/ClipSequence.xaml) or the `forecast` invocation in [animation_view.rs](../../../editors/vscode/test/fixtures/animation_view.rs). Focus the playhead and press Home, then Right. The position advances by one frame and its accessible value reports seconds. With a desktop screen reader, also try its increment and decrement actions.

If the screen reader uses the arrows to browse the panel, switch to focus mode with **Orca Modifier+A** or **NVDA+Space**. Right advances the playhead and announces the current and total seconds. Tab to an **Opacity** key to hear which key has focus. [Orca focus mode](https://help.gnome.org/orca/commands_reading.html#browse-and-focus-modes) · [NVDA browse and focus modes](https://download.nvaccess.org/releases/stable/documentation/en/userGuide.html#BrowseMode)

Focus the final **Opacity** key and press Enter. Focus moves to its time field. Change **Value** to `0.9` and press Enter. The source changes and focus stays in the keyframe editor. Escape returns focus to the key before hiding the editor. If a source edit removes the open key, the draft closes and focus returns to its target. The installed check verifies these behaviors in both languages and checks that Undo restores the original source. [Edit an animation](motion.md#edit-an-animation)

### Check spoken focus in Stages

Turn on the desktop screen reader and open **Stages** for [SettingsView.xaml](../../../editors/vscode/test/fixtures/SettingsView.xaml). Wait for the Desktop stage to render. Choose **Interact with Desktop** and then **Keyboard input for Desktop**. The screen reader reports the native text field. Press Tab to hear **Save changes**, with its Button role. Shift+Tab returns to the text field.

Press Escape to return focus to **Keyboard input for Desktop**. Repeat the check for the `workspace_settings` invocation in [views.rs](../../../editors/vscode/test/fixtures/views.rs) and confirm that both source buffers stay unchanged. [Use the keyboard in a stage](motion.md#use-the-keyboard-in-a-stage)

The installed-package keyboard check verifies forward and reverse native focus and toolbar focus on Escape. On macOS it also checks the update to the live status region. Follow the steps above with VoiceOver, NVDA, or Orca to verify what the screen reader speaks on its platform.

### Verify VoiceOver speech on macOS

Open the installed package on a signed-in macOS desktop. Turn on VoiceOver in **System Settings → Accessibility → VoiceOver**. To see the spoken output, open VoiceOver Utility and select **Visuals → Panels and Menus → Show caption panel**. [Turn on VoiceOver](https://support.apple.com/guide/voiceover/vo2682/mac) · [Show the caption panel](https://support.apple.com/en-euro/guide/voiceover/unac078/10/mac/26)

In XAML and Rust Stages, listen for the text field and Save changes button as Tab and Shift+Tab move native focus. After Escape, verify that focus returns to **Keyboard input for Desktop** and the source stays unchanged. [Stages focus check](#check-spoken-focus-in-stages)

In Timeline, use **VO+Shift+Q** to turn off arrow-key Quick Nav if VoiceOver uses Right Arrow for navigation. In both languages, listen for the playhead's current and total seconds, the focused Opacity key, and its Time field. Verify that Escape restores keyframe focus and Undo restores the original source. [Timeline keyboard check](#check-keyboard-editing-in-timeline) · [VoiceOver Quick Nav](https://support.apple.com/guide/voiceover/quick-nav-vo27943/mac)

In **Visual designer**, select `macos-15` and a full installed-package replay, then enable **Verify spoken Stages and Timeline during a full macOS replay**. This replay runs the speech checks and the installed package smoke tests. The disposable runner prepares VoiceOver, checks that it can capture speech, and uses macOS keyboard events in the installed workbench. The test checks the phrases for native focus, playhead updates, keyframe editing, and Escape in XAML and Rust. The replay summary records the VSIX hash and both revisions. [Replay an installed package in CI](#replay-an-installed-package-in-ci) · [Guidepup CI setup](https://www.guidepup.dev/docs/getting-started/ci-cd)

### Verify NVDA speech on Windows

On a dedicated, unlocked Windows test desktop, point `FERROUI_TEST_INSTALLED_NVDA` to `nvda.exe` from a portable NVDA release. Close any running NVDA instance first. Set `FERROUI_TEST_INSTALLED_GESTURES=1` and `FERROUI_TEST_INSTALLED_WINDOWS_POINTER=1`, then run the installed VSIX check. The suite creates a fresh NVDA profile in focus mode and uses actual Windows key events for the Stages and Timeline steps. It first verifies that NVDA reads the stage's **Keyboard input** button with **NVDA+Tab**. It then checks the synthesized native control names and roles, the playhead value in seconds, keyframe focus, and return focus on Escape in XAML and RSX. Failures report the speech sent to the synthesizer and which phrases finished. The test profile and receipt file are removed after the run. [NVDA command options and focus mode](https://download.nvaccess.org/releases/stable/documentation/en/userGuide.html)

In the **Visual designer** workflow, select a full Windows replay and enable **Verify spoken Stages and Timeline during a full Windows replay**. The job prepares a portable NVDA release and enables Windows desktop input automatically. The hosted runner captures the native eSpeak output in a temporary PCM file. Each matched phrase must produce nonzero audio samples. To use the same output on a Windows desktop without an audio endpoint, set `FERROUI_TEST_INSTALLED_NVDA_PCM=1` with NVDA 2026.3.1. The default local test uses the system audio device. For release evidence, replay the VSIX and test code from the same revision. [Replay an installed package in CI](#replay-an-installed-package-in-ci)

### Verify Orca speech on Linux

On Ubuntu 24.04, install Orca, Speech Dispatcher with its eSpeak NG module, Xvfb, Xauth, Openbox, D-Bus, and xdotool. Close any running Orca instance for your user so the test can start its own. From `editors/vscode`, run the installed check with a Linux package for your host architecture.

```sh
bash test/linuxScreenReader/run.sh /path/to/ferroui-designer.vsix
```

The runner starts an isolated X11 desktop, D-Bus session, and Orca profile. It uses desktop keys for the XAML and Rust Stages and Timeline fixtures, with sticky focus mode for the playhead. It starts listening before focusing the stage keyboard entry button and the Timeline playhead. It requests Orca's **Where Am I** only if the expected focus announcement has yet to complete. The runner also lets current speech settle before asking Orca to read other focused controls, including the keyframe after Escape. The test accepts completed speech from Speech Dispatcher with nonzero eSpeak PCM samples and removes the private desktop, profiles, and audio after the run. [Orca focus commands](https://help.gnome.org/orca/commands_where_am_i.html) · [Orca focus mode](https://help.gnome.org/orca/commands_reading.html#browse-and-focus-modes)

In **Visual designer**, select a full Linux replay and enable **Verify spoken Stages and Timeline during a full Linux replay**. The runner installs the speech tools and uses the selected VSIX. For release verification, use a package and test code from the same revision. [Replay an installed package in CI](#replay-an-installed-package-in-ci)

## Verify mobile device workflows

### iOS simulator

From `editors/vscode` on a Mac with Xcode, run `npm test` against a built Contact Review fixture and a booted simulator. Set `FERROUI_TEST_IOS_SIMULATOR` to the simulator’s UDID and `FERROUI_TEST_IOS_SIMULATOR_APP` to the built `.app` path. Use a test simulator because the runner launches and stops the fixture on it. [Build and run the Contact Review fixture](runtime.md#run-an-app-on-an-ios-simulator)

Set `FERROUI_TEST_IOS_DEBUG_EXTENSIONS` to an isolated extensions directory containing `llvm-vs-code-extensions.lldb-dap` to add simulator debugger acceptance. The test uses Xcode’s `lldb-dap`, stops at the Rust contact review callback, and checks that detaching and reattaching preserve the running session. [Debug Rust on an iOS simulator](runtime.md#debug-rust-on-an-ios-simulator)

Add `FERROUI_TEST_IOS_MANAGED=1` to test the source-build workflow with the cached Contact Review bundle. The test packager supplies controlled build and startup failures. Xcode installs and launches the resulting bundles on the selected simulator. The test exercises Rust and XAML saves, fresh frames and generations, rollback, and cancellation. With the debugger extensions configured, it also verifies automatic attach to the replacement and an authored Rust breakpoint. [Build and redeploy simulator apps from source](runtime.md#build-and-redeploy-simulator-apps-from-source)

Use `FERROUI_TEST_IOS_MANAGED=native` with `FERROUI_TEST_IOS_SIMULATOR` and `FERROUI_TEST_IOS_DEBUG_EXTENSIONS` to build Contact Review from source. Install the simulator Rust target for the workspace Mac. This run compiles a temporary Cargo workspace, saves real Rust and XAML changes, and checks the updated frames and Rust breakpoint on each replacement. Set `CARGO_TARGET_DIR` to reuse an external build cache.

### Physical iOS and Android devices

Run these checks from `editors/vscode` on the workspace host with the linked device toolchains. Use a device on which you can install and stop the fixture app. Start with **App Sessions → Open Mobile App → Check iOS Device** or **Check Android Device**. Point `CARGO_TARGET_DIR` at a test build cache on that host and keep the cache outside the checkout.

The iOS check builds and signs Contact Review for the selected iPhone or iPad. Obtain the CoreDevice identifier from `xcrun devicectl list devices`. Use a development identity and a provisioning profile for that identity that includes the device. Point the debugger variable at a VS Code extensions directory containing LLDB DAP. For a prebuilt Contact Review check, set `FERROUI_TEST_IOS_DEVICE_APP` to the development-signed `.app` with a dedicated test bundle identifier. Use `FERROUI_TEST_IOS_DEVICE_SOURCE` when the matching source is in another checkout. [Build and debug on an iPhone or iPad](runtime.md#build-and-redeploy-from-cargo-on-an-iphone-or-ipad)

```sh
FERROUI_TEST_IOS_DEVICE="<CoreDevice identifier>" \
FERROUI_TEST_IOS_DEVICE_MANAGED=native \
FERROUI_TEST_IOS_DEVICE_BUNDLE_ID="<development bundle identifier>" \
FERROUI_TEST_IOS_DEVICE_IDENTITY="<development certificate fingerprint>" \
FERROUI_TEST_IOS_DEVICE_PROVISION="/path/to/ContactReview.mobileprovision" \
FERROUI_TEST_IOS_DEBUG_EXTENSIONS="/path/to/vscode/extensions" \
npm test
```

In a separate iOS run, start Contact Review independently with `--mcp --mcp-input` and set `FERROUI_EDITOR_SOURCE=1` in the app’s launch environment. Set `FERROUI_TEST_IOS_DEVICE`, `FERROUI_TEST_IOS_DEVICE_BUNDLE_ID`, `FERROUI_TEST_IOS_DEVICE_ATTACH_PORT`, and `FERROUI_TEST_IOS_DEVICE_ATTACH_TOKEN`, then run `npm test`. Use the current inspector port and keep the token out of shared logs. The test discovers `inetcat` or uses `FERROUI_TEST_IOS_DEVICE_INETCAT`. It verifies authentication, mapped Rust source, native input and frames, and the same process and review count after a workbench disconnect. Set `FERROUI_TEST_IOS_DEVICE_SOURCE` to the matching checkout if you built the app elsewhere. [Connect the USB inspector](runtime.md#attach-to-an-independently-running-iphone-or-ipad-app)

To include LLDB on the independent iOS run, start Contact Review without an attached debugger. Set `FERROUI_TEST_IOS_DEBUG_EXTENSIONS` and point `FERROUI_TEST_IOS_DEVICE_APP` at the matching signed bundle on the workspace Mac. The runner reads its executable for symbols. It hits the authored Rust callback and detaches while the independently launched process keeps its inspector available.

The Android check builds Service Review for the selected device. Use its serial from `adb devices -l` and the absolute path to the host's `adb`. [Build and debug on Android](runtime.md#build-and-redeploy-android-source-in-vs-code)

```sh
FERROUI_TEST_ANDROID_DEVICE="<ADB serial>" \
FERROUI_TEST_ANDROID_ADB="/path/to/platform-tools/adb" \
FERROUI_TEST_ANDROID_MANAGED=native \
FERROUI_TEST_ANDROID_DEBUG_EXTENSIONS="/path/to/vscode/extensions" \
npm test
```

Both source-build checks wait for the first native frame, resolve the review control to the current Rust file, and hit an authored breakpoint by sending native app input. They save Rust and XAML changes, verify the replacement generations and debugger handoff, and check that a failed build keeps the last accepted process and debugger. For the separate Android attachment and debugger check, replace `FERROUI_TEST_ANDROID_MANAGED=native` with `FERROUI_TEST_ANDROID_APK="/path/to/service-review.apk"` and supply its matching unstripped library with `FERROUI_TEST_ANDROID_DEBUG_SYMBOLS`. The test exercises native frames, input, Rust source mapping, and LLDB in both the managed and independently started sessions. It verifies that disconnect preserves the independent process and its review count, and releases the session’s ADB forward. [Attach to an Android app](runtime.md#run-or-attach-an-android-app)

For the Android breakpoint fixture, build with `scripts/android/apk.sh inspector --debugger`. Set `FERROUI_TEST_ANDROID_DEBUG_EXTENSIONS` to an isolated extensions directory with LLDB DAP and point `FERROUI_TEST_ANDROID_DEBUG_SYMBOLS` to its unstripped `libandroid_inspector.so`. Set `FERROUI_TEST_ANDROID_LLDB_DAP` to select a host adapter executable. [Debug Rust on Android](runtime.md#debug-rust-on-android)

Use `FERROUI_TEST_ANDROID_MANAGED=1 npm test` on macOS or Linux to check Cargo target selection with simulated packaging, ADB, and inspector endpoints. It checks scoped saves, superseded builds, retained sessions on compile failure, recovery after a failed deployment, agent write permissions, and cancellation. The native source-build and installed APK workflows cover device validation. [Build and redeploy Android source in VS Code](runtime.md#build-and-redeploy-android-source-in-vs-code)

## Verify browser workflows

Build and serve the Dispatch Desk debug example. From `editors/vscode`, run `npm test` with `FERROUI_TEST_BROWSER_URL` set to its full loopback URL. The test discovers Chromium or uses `FERROUI_TEST_BROWSER_EXECUTABLE` when provided. It exercises the managed browser and a separate temporary debug profile. [Build and run Dispatch Desk](runtime.md#run-or-attach-a-browser-app)

Run `npm test` with `FERROUI_TEST_BROWSER_BUILD=1` and the browser toolchain active to check managed builds. The test creates an independent Cargo project and saves XAML and Rust from VS Code. It checks compiler and startup failures, superseded pages, state, source reveal, and cleanup in Chromium. Set `CARGO_TARGET_DIR` to reuse a browser build cache. Set `FERROUI_TEST_BROWSER_BUILD_TIMEOUT_MS` if the acceptance run uses a shared build queue or a slower workspace host. [Managed browser workflow](runtime.md#build-and-reload-a-browser-app-in-vs-code)

Set `FERROUI_TEST_BROWSER_DEBUG_SITE` to the compiled Dispatch Desk site to check JavaScript debugging with `npm test`. The test stages the compiled Wasm app with an authored browser script and uses VS Code JavaScript Debug to verify real breakpoints, a failed replacement, debugger handoff, stale-generation rejection, and cleanup. [Debug browser host scripts](runtime.md#debug-browser-host-scripts)

Set `FERROUI_TEST_BROWSER_DWARF_EXTENSIONS` to an isolated VS Code extensions directory containing `ms-vscode.wasm-dwarf-debugging`. Run `npm test` with the browser toolchain active. The test builds the standalone Dispatch Desk app with Rust symbols and clicks its button to stop in `mark_dispatched`. It checks the retained frame, blocks further input during the pause, and verifies that continuing finishes the original click once. It then saves a Rust change and runs the same checks on the accepted replacement. Use `CARGO_TARGET_DIR` and `FERROUI_TEST_BROWSER_BUILD_TIMEOUT_MS` as for the managed build test. [Debug Rust code in a browser app](runtime.md#debug-rust-code-in-a-browser-app)

## Compare native preview performance

Extract the `extension/bin` directories from the baseline and candidate VSIX packages for the same platform. On macOS and Linux, make both helpers executable if the archive tool removed those permissions. From `editors/vscode`, run the paired benchmark with the two directories.

```sh
node test/nativePreviewBenchmark.mjs /path/to/baseline/extension/bin /path/to/candidate/extension/bin > native-preview.json
```

The report records executable digests, the fixture digest, raw timings, and p50 and p95. The render and drop-hint measurements alternate between packages after warmup. Indexing starts a fresh XAML language server for each lookup of an unopened file in a 160-file workspace. The report records the first launch separately from the 12 later launches. Run both packages under the same display and fonts. On Linux you can use the same Xvfb configuration as the [installed package check](#test-the-installed-extension-with-a-running-app).

The memory figures cover the helper's resident set after repeated single-artboard renders. Helpers that support Stages also report separate resident-set samples at zero, one, two, and four captured stages. These timings measure the native request boundary.

### Measure edit-to-frame latency in VS Code

Extract each full `extension` directory from its VSIX and use the same VS Code executable for both runs. Keep the packaged files in each directory, including the native helpers.

```sh
node test/workbenchBenchmark.mjs /path/to/Code /path/to/baseline/extension /path/to/candidate/extension workbench-preview.json
```

The harness opens the packaged extension in an isolated VS Code test profile. It alternates two same-length text values in the real editor, waits for the corresponding native image, and measures through the canvas reply after image decoding. The result includes the edit debounce. Each run uses four warmup edits and nine measured edits. The default four rounds give 36 measurements per package, alternating which package runs first. Pass a fifth argument to change the number of rounds. If you set a custom temporary directory on macOS or Linux, use a short path so VS Code can create its local IPC socket.

Both test profiles disable the built-in AI features and use the same Electron renderer scheduling options to reduce differences when a benchmark window is covered. [VS Code AI settings](https://code.visualstudio.com/docs/agents/reference/ai-settings) · [Electron command-line switches](https://www.electronjs.org/docs/latest/api/command-line-switches/#--disable-renderer-backgrounding)
