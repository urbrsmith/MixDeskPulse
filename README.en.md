# MixDesk Pulse

**Windows x64 · v1.0.0**　[Installer](https://github.com/urbrsmith/MixDeskPulse/releases/download/v1.0.0/MixDeskPulse-1.0.0-Setup.exe) · [Standalone ZIP](https://github.com/urbrsmith/MixDeskPulse/releases/download/v1.0.0/MixDeskPulse-1.0.0-windows-x64.zip) · [SHA-256](https://github.com/urbrsmith/MixDeskPulse/releases/download/v1.0.0/SHA256SUMS.txt) · [Release notes](https://github.com/urbrsmith/MixDeskPulse/releases/tag/v1.0.0)

[日本語](README.md) · English

A Windows x64 tray mixer for per-app volume control. See which apps are playing, where the sound goes, and how loud each session is. Built with Rust and Windows Core Audio.

![Details view showing live meters, default markers and independent left and right controls](docs/screenshots/en-detail.png)

Screenshots use sample sessions.

## Getting started

1. Choose a Windows x64 package. Both work without administrator privileges or Rust.
   - **Installer** — Run `MixDeskPulse-1.0.0-Setup.exe` and choose English or Japanese. Setup installs to `%LOCALAPPDATA%\Programs\MixDesk Pulse` for the current user. Launch from the Start menu. A desktop shortcut and tray startup at sign-in are optional.
   - **Standalone** — Extract `MixDeskPulse-1.0.0-windows-x64.zip` and run `MixDeskPulse.exe`.
2. Play audio. The list refreshes about every two seconds as Windows creates audio sessions. If an app is missing, select **All** and clear the output filter.
3. Drag a slider. Changes take effect immediately and are not undone when you exit.

Closing or minimizing the window hides it in the tray. Click the tray icon to show or hide the mixer. Right-click and choose **Exit** to quit.

## Update and uninstall

Right-click the tray icon and choose Exit before updating or removing the app. Run the new installer or replace the standalone executable. When switching from standalone to installed, disable startup at sign-in before switching and enable it again afterward.

Remove the installed version from Installed apps in Windows Settings. Choose Yes only if you want to delete settings. Both editions share `%LOCALAPPDATA%\MixDesk`, so choose No to keep your standalone settings. To remove the standalone version, disable startup at sign-in and delete the extracted files.

Windows may display a warning because the binaries are unsigned.

## Set a default volume

Start at **70%** to leave room to turn up quieter apps. MixDesk Pulse never amplifies beyond 100%. The yellow line marks the default. The band above the slider shows the live signal.

| Task | How |
| --- | --- |
| Change the default | Use **Base** in the header, or open the default menu on an app row to override it |
| Adjust by 1% | Scroll over a slider |
| Enter a value | Click a percentage, type a number, then press Enter or click **OK**. Press Esc to cancel |
| Restore the default | Double-click the app slider. An app override takes priority |
| Edit an offline app | Open **Overrides** to change or remove saved defaults |
| Adjust several sessions | Open **Batch**, restore individual defaults or set one volume for all, then review the affected sessions and increases before confirming |

Saving a default leaves current volumes unchanged. **Auto-apply is off by default.** When enabled, it applies the default once to newly detected sessions at 100%. It skips sessions already present at launch or when enabled, excluded apps and system sounds. The first sound may play before the adjustment.

## Mini mode and outputs

![Mini mode showing output numbers and device names under each app](docs/screenshots/en-compact.png)

An app can have separate rows for different sessions and outputs. Filter by output in either mode. Widen the window to see more of the names. In Details, double-click an app name for device information.

**Resetting channels can make audio much louder.** If an app sounds quiet even at 100%, check its left and right levels in Details. The lower action button resets both to 100% after confirmation, preserving app volume and mute state. Mute first and check the volume before unmuting.

The first two channels are treated as left and right. Channel controls are hidden when unavailable. The mixer does not change audio routing, device master volume or external mixer settings.

## Settings

![Settings with language, exclusions, startup and taskbar options](docs/screenshots/en-settings.png)

- Open the gear menu and choose **言語 Language**. The initial language is Japanese on Japanese Windows installations and English otherwise.
- **Exclusions** hides an app and skips it during batch changes and auto-apply. Virtual devices it creates and other apps using those devices remain available.
- Optional startup at sign-in opens the tray icon only. Hiding the taskbar button also removes the window from Alt+Tab.
- Settings are stored in `%LOCALAPPDATA%\MixDesk`. When upgrading from MixDesk, exit the previous version first and update its startup shortcut in Settings if needed.

## Build from source

Use Windows x64 with Rust stable (MSVC), the MSVC C++ build tools and the Windows SDK.

```powershell
cargo build --release --locked
cargo fmt --check
cargo test --locked -- --test-threads=1
```

The executable is `target/release/MixDeskPulse.exe`. To include the audio integration test, use a desktop with a default playback device that has at least two channels. The test changes only its own temporary audio session.

```powershell
cargo test --locked -- --include-ignored --test-threads=1
```

To build the installer after the release build, add Inno Setup 6's `ISCC.exe` to PATH, include the Japanese language file, and run `ISCC.exe installer\MixDeskPulse.iss`. The installer is written to `dist`.

## License

Copyright (c) 2026 urbrsmith · [MIT License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
