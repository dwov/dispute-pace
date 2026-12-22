# Dispute Pace

A small Rust desktop clock for tracking dispute work against an hourly target.

## Run

Install Rust with the Windows MSVC build tools, then run:

```powershell
cargo run --release
```

The standalone Windows app is built at `target/release/dispute-pace.exe`.

The EXE and app window use the clock icon in `assets/`. Windows builds embed
the icon using the Windows SDK resource compiler (included with the MSVC build
tools). To regenerate the icon assets, run
`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/generate-icon.ps1`.
If an existing taskbar pin still shows the old icon after rebuilding, close the
app, unpin it, then launch the rebuilt EXE and pin it again.

## Use

1. Set disputes per hour (default 30) and your working hours/minutes, excluding breaks.
2. Start the shift. Every target interval, the balance increases by one.
3. Click **Dispute completed** for each finished dispute. This reduces the balance: positive is behind, negative is ahead.
4. Pause for breaks, then resume. Undo removes one recorded completion.
5. At the shift limit, time and target increments stop. You can still record completions.
6. Use **New shift** to clear progress while retaining your settings.

The shift view uses a pink accent and fits without scrolling. Choose **System**,
**Light**, or **Dark** in Settings. System follows changes to your operating
system's appearance. Dark mode uses a pure black background and near-black
surfaces for OLED displays.

During a shift, choose **Enter compact mode** from Settings to switch to a small,
fixed-size status strip. The counter, countdown, and progress remain visible at
a glance. Hover over the strip to reveal the completion button, pause/resume,
undo, and Settings. The strip stays the same size while hovering. Drag the
status label to reposition it. Open Settings from the strip and choose
**Exit compact mode** to return to the full view without losing shift progress.
Compact mode enables **Keep on top**, which can be turned off in Settings.

At the end of a shift, the app shows a **Shift complete** message and six seconds
of fireworks. On Windows it also requests a taskbar flash and plays the system
information sound once. On macOS it requests attention in the Dock and plays a
system sound. Open the **⚙ settings menu** at the top to toggle
**Keep on top** or **Finish sound**, or use **Preview celebration** to try the
fireworks without changing your timer or counts. Sound follows
your system volume and sound settings. This is an in-app message and taskbar
alert, not a Windows Notification Center toast.

Fireworks start immediately when the shift ends, even without window focus;
the completion message stays until dismissed. Pausing does not trigger the alert,
and reopening a finished shift does not replay it. The app must be open for the
finish alert to run.

The expected count is rounded down to whole disputes. For example, 3h 05m at 30/hour expects 92 disputes. Rates that do not divide evenly into an hour use precise elapsed-time arithmetic without accumulating interval rounding errors.

Progress is stored locally using eframe persistence and saved every second and on normal close. Reopening restores progress **paused**; time while the app is closed is excluded. Pause before putting the computer to sleep. There are no accounts. The app checks GitHub Releases once at launch and can be used offline. Settings also shows the installed version and offers **Check for updates**.

## Checks

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Downloads and releases

Download the Windows executable or the universal macOS disk image from the
[GitHub Releases page](https://github.com/dwov/dispute-pace/releases).

When a newer stable release is available, the app displays a notification for
10 seconds. Select **Download update** to open GitHub Releases in your browser.
The app continues running while you decide whether to update.

On Windows, run `Dispute-Pace-Windows-x64.exe`. On macOS, open the disk image
and drag Dispute Pace into Applications. The universal app supports Apple Silicon
and Intel Macs. Builds are unsigned on Windows and ad-hoc signed on macOS, so
macOS Gatekeeper may require approval in System Settings before first launch.

GitHub Actions runs tests and builds both downloads on pushes to `main`, pull
requests, and manual runs. The artifacts are available from the workflow run.
To publish a release, update the version in `Cargo.toml` and `Cargo.lock`, commit
it, and push a matching version tag (for example `v0.1.0`). The workflow publishes
both assets to GitHub Releases after both builds succeed.
