GATOR LOCK 0.11  /  Rust test build for Windows 10 and 11 x64

The dashboard stays at its launch size. It uses a 1160 x 720 client area
and scales down at launch for smaller screens. Minimize is available.
Version 0.11 keeps your layout and settings from 0.10. Back up rust-v06.json before
upgrading if you want a separate copy. Editing a colour updates its whole
group. Use Save As to keep the old profile.

1. Exit the old copy from the system tray. Extract to a permanent folder.
2. Open GatorLock.exe. The executable is unsigned. No Rust installation is needed.
3. Check your saved windows before enabling sign-in. If enabled previously,
   switch sign-in off and on again in Settings to point Windows at this copy.
4. Closing the dashboard hides it. Right-click the tray icon to exit.
 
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
Click Other Themes to browse 25 presets. Select a tile or use arrow keys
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
Run cargo test --locked for logic tests.
Build with Rust and MinGW-w64 GCC and windres on PATH from the repository root using
cargo build --locked --release --target x86_64-pc-windows-gnu
The Windows GUI, tray, startup and physical display behaviour need live testing.
