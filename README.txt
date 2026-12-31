GATOR LOCK 0.12.0  |  Windows 10 and 11 x64

Gator Lock remembers your windows across multiple monitors and puts them
back when they move. All 50 themes are free.

Installation
Exit the previous copy using the tray menu. Run GatorLock-Setup.exe from
GitHub Releases. Setup installs for your account and adds a Start menu
shortcut. Builds are unsigned. Existing settings stay in place. Keep
a separate copy of %LOCALAPPDATA%\GatorLock before upgrading.
Closing the dashboard hides it. Use the tray menu to exit.

Updates
The bottom-right button checks GitHub Releases. The app also checks once
on launch. Checks use Windows curl and send no saved window information.
Click Update available to read the notes. Confirm to download and verify
the installer against the GitHub asset digest, close the app and run setup.
If using a portable copy, this installs to the default per-user location.
Use GitHub Releases for older versions and their release notes.

Windows startup
Use the switch beside each saved app to choose what Gator Lock launches.
Windows startup above the list and the sign-in checkbox in Preferences
control the same master switch. Turning it off keeps your selections.
Existing apps start selected to preserve prior behaviour. Newly added apps
start unselected. Discord pop-outs require an active call and open manually.
Restore can still launch all saved apps. Locking can position open windows
regardless of startup choices. Apps with their own startup settings may
still launch independently.

Layout
Unlock with Ctrl + Alt + L. Select the main window for each program, use
the window, arrange it, then save with Ctrl + Alt + S and lock again.
Settings lets you change both shortcuts. Restore can launch missing programs.
Keep the original displays connected. Missing displays are skipped.

Discord streams and cameras
Open each pop-out in Discord. Unlock the layout and arrange the windows.
Click Refresh, choose a Discord pop-out by title and click Add pop-out.
Repeat for every distinct title. Save the layout and lock it. Use the arrows
to scroll through saved windows. The main Discord position is separate.
Unassigned streams remain free. Restore does not join calls or open streams.
While locked, a reopened pop-out with the same title can return automatically.
Matching uses the executable path and exact window title. Changed titles may
need a new entry. Identical titles share one slot and ambiguous matches are
skipped when the original handle is gone. Windows titled Discord or ending
in " - Discord" are normally treated as the main window. Other apps such as
Edge still track one selected window per executable.

Settings > Theme
Choose Other Themes for 25 palettes or Premium Themes for 25 illustrated styles. Select a tile or use arrow keys
to preview colours. Cancel or Esc keeps the current theme. Apply theme,
Enter or Customize accepts the preview and returns to the editor.
Select any of six colours to open the colour wheel. Save As creates a new
profile. Save updates
the selected profile. Windows draws native menus and the title bar separately.

Files and rollback
The Rust version reads existing XML settings from %LOCALAPPDATA%\GatorLock
when rust-v06.json is absent. It writes its own JSON and keeps the preceding
save in rust-v06.bak. Old XML files stay unchanged. To roll back, disable
sign-in, exit, then open the old program and re-enable sign-in if desired.

Development
Run cargo test --locked at the repository root.
Install Rust target x86_64-pc-windows-gnu, MinGW-w64 and NSIS.
Put x86_64-w64-mingw32-gcc and x86_64-w64-mingw32-windres on PATH.
cargo build --locked --release --target x86_64-pc-windows-gnu
makensis setup.nsi

Manual checks before deployment
Verify sign-in selections, multiple displays and reconnects, tray exit,
Discord pop-outs, dashboard scaling, and updates with a saved layout.
