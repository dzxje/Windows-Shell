# Installing

Extract the whole zip and run `setup.exe`. It installs for your account only and never asks for an administrator.

| Option | |
|---|---|
| (none) | a window with *Install*, *Uninstall*, *Close* and the box *Open folders with Tệp* (not ticked) |
| `--install` | install or update from the files beside `setup.exe` |
| `--default-files` | with `--install`: open folders with Tệp |
| `--uninstall` | remove; settings stay |
| `--forget-settings` | with `--uninstall`: delete the settings too (notes and lists stay) |
| `--restore` | only let folders open as before |
| `--quiet` | no windows; exit code 0 done, 1 failed, 2 wrong option, or restored except what others had changed |

## What is put on the PC

- `%LOCALAPPDATA%\Programs\WindowsShell`: the program `WindowsShell.exe`, `setup.exe`, and `installed.txt`, the list of what may be deleted again.
- Shortcuts in your Start menu: Windows Shell, Tệp, Tác vụ, Cài đặt Windows Shell (in English: Windows Shell, Windows Shell Files, Windows Shell Tasks, Windows Shell Settings).
- `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\WindowsShell`: the entry under *Installed apps*.

Nothing is made to start with Windows that did not before.

## Coming from the separate programs

Until 0.6.0-vi.7 the taskbar (Barely, before that Smooth), Tệp, Tác vụ, Cài đặt and the round buttons were programs of their own. `setup.exe` puts the
one program in their place: it closes them, starts the new one, and only when that runs it takes the old files, shortcuts and entries away. If it
does not start, the old ones are put back. What was on stays on: starting with Windows, the round buttons, Win+E, opening folders, and the status line of
Claude Code. Settings, lists and notes stay where they are, in `%LOCALAPPDATA%\Smooth` or `%LOCALAPPDATA%\Barely`.

The original Smooth, or a copy that runs from somewhere else, is left alone, and the taskbar of Windows Shell is not switched on beside it.

## Opening folders with Tệp

Off until you ask: the box in `setup.exe`, or `WindowsShell.exe --files --make-default`. `--undo-default` puts everything back,
`--is-default` answers with 0 yes, 1 no, 2 partly (3 if it cannot tell). These are about folders, drives and Win+E together; in the
settings, on the page *Tệp*, Win+E has a switch of its own.

All of it is below `HKCU\Software\Classes` (your account only):

| Key | Value | Data |
|---|---|---|
| `Directory\shell` | (default) | `open` |
| `Directory\shell\open\command` | (default) | `"…\WindowsShell.exe" --files "%1"` |
| | `DelegateExecute` | empty |
| | `WindowsShell` | `takeover` |
| `Drive\shell` and `Drive\shell\open\command` | the same as for `Directory` | |
| `CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command` (Win+E) | (default) | `"…\WindowsShell.exe" --files --this-pc` |
| | `DelegateExecute` | empty |
| | `WindowsShell` | `takeover` |

Before the first change, what was there is written to `%LOCALAPPDATA%\WindowsShell\before.json`, or `before-win-e.json` for Win+E. Undoing puts exactly that
back. A value that another program has changed since is left as it is, and named.

Control Panel, the Recycle Bin, This PC on the desktop, searches, file dialogs and "Show in folder" stay with File Explorer.
Newer versions of Windows 11 (seen on build 26300) open File Explorer on Win+E whatever the registry says. There the taskbar answers the
keys itself and opens what is written here, so it has to be running; in a game Win+E stays with Windows.

`%LOCALAPPDATA%\WindowsShell\handback.txt` is the last place handed back to File Explorer, so that the two cannot hand it to
each other for ever.

## If something is wrong

Run `setup.exe --restore`. It does not need `WindowsShell.exe`, and works without `before.json` too (then it removes what carries
the `WindowsShell` value; what was there before is not known).

If Windows Shell was made the shell in the place of Explorer and the screen stays empty after signing in: press Ctrl+Shift+Esc, or
Ctrl+Alt+Del and *Task Manager*, choose *Run new task*, and type `cmd`. The first line below makes Explorer the shell again, the second starts it.

By hand, in a command prompt:

```bat
reg delete "HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v Shell /f
start explorer.exe
reg delete "HKCU\Software\Classes\Directory\shell\open" /f
reg delete "HKCU\Software\Classes\Drive\shell\open" /f
reg delete "HKCU\Software\Classes\Directory\shell" /ve /f
reg delete "HKCU\Software\Classes\Drive\shell" /ve /f
reg delete "HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}" /f
```

This also removes what another program may have put into these keys. Then sign out and in again.
