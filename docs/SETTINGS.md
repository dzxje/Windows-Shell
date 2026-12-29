# Settings

`WindowsShell.exe --settings`, "Cài đặt", is one window for what Windows Shell can change, and the way into the Settings of Windows for
the rest. When the taskbar of Windows Shell is running, it runs on a thread of its own in the same process (and a panic in it ends only
that window); otherwise it runs alone in its own process. Vietnamese unless switched to English. No administrator, no network, no telemetry.
Close, minimise and zoom are three round buttons at the right; the rows of a section share one box.

## Rules

1. **Nothing changes without a click.** Opening a page only reads.
2. **A switch shows what is so.** After a change the value is read back from the system; if it did not take, a message says so.
3. **The window never waits.** Slow work is done on a worker thread. There is no timer that repeats.
4. **What can be decided without Windows is in `crates/settings`** (`src/lib.rs`) and tested: the pages and their rows, the search,
   the settings file of Tệp. The crate is a library called by `crates/app`.

## Pages

| Page | What it changes |
|---|---|
| Tổng quan | nothing; the computer and the parts of Windows Shell |
| Thanh tác vụ | starts and quits the taskbar of Windows Shell, opens its settings, starting with Windows (the same registry entry as its own switch) |
| Tệp | folders open with Tệp, after a question, and Win+E does, each with a switch of its own (see [INSTALL.md](INSTALL.md)); `config.txt` of Tệp, one line at a time |
| Giao diện | `AppsUseLightTheme`, `SystemUsesLightTheme`, `EnableTransparency` under `HKCU\…\Themes\Personalize`, then `WM_SETTINGCHANGE` "ImmersiveColorSet" |
| Âm thanh | volume, mute and the output in use |
| Hệ thống | nothing; opens `ms-settings:` pages, which are not rebuilt here |
| Giới thiệu | restores how folders open, or runs `setup.exe --uninstall` |

The search field finds every row and every Windows page, with or without accents.

## Keyboard

Tab and Shift+Tab go through everything, the arrows up and down, Space or Enter presses, Esc leaves, Ctrl+F or just typing
searches, Ctrl+1 to Ctrl+7 open the pages, F5 reads again, Left and Right move the volume.

## Command line

`WindowsShell.exe --settings` opens the window; its options go behind `--settings`:
`--page overview|taskbar|files|look|sound|system|about`,
`--render <page> out.png [light] [vi|en] [scale=2]` (invented data; also `question` and `search`), `--version`, `--help`.

The window, the controls and what screen readers see are shared with the task manager, in `crates/window`.
