# Getting started

The taskbar of Windows Shell is a personal copy of [Smooth](https://github.com/fursonek/smooth), changed by [dzxje](https://github.com/dzxje),
and lives in `WindowsShell.exe` together with Files, Task Manager, Settings and the round buttons. It needs **Windows 11, 64-bit**, and no
administrator rights.

## 1. Download

Get `WindowsShell.exe` and `setup.exe` from the [latest release](https://github.com/dzxje/Windows-Shell/releases/latest) and put them in a
folder where they can stay, such as `Documents\WindowsShell`. To try `WindowsShell.exe` without installing, that file alone is enough.

The file is not signed, so Windows may say that it protected your PC. If you got the file from the page above and trust it, choose *More
info*, then *Run anyway*. The release page also shows its SHA-256, which you can compare with:

```powershell
Get-FileHash .\WindowsShell.exe
```

## 2. Try it safely

Open the folder in File Explorer, right-click an empty place, choose *Open in Terminal*, and run:

```powershell
.\WindowsShell.exe --try
```

The taskbar of Windows Shell now runs beside the Windows taskbar. Nothing is hidden, and it takes only the Windows key. It is in the
language of Windows; to change that, click the gear in the home panel, then *General* → *Language*.

From the same program you can open Files (`--files [folder]`), Task Manager (`--tasks`), Settings (`--settings`) or only the round buttons
(`--buttons`).

## 3. Quit

```powershell
.\WindowsShell.exe --leave
```

That ends only the taskbar. `.\WindowsShell.exe --quit` ends the taskbar, the round buttons and any open windows (a Files window that is
copying stays until it is done).

## 4. Use it for real

Without an option it takes the place of the Windows taskbar (or opens the settings of the running one):

```powershell
.\WindowsShell.exe
```

If you like it, run `setup.exe` (or `.\WindowsShell.exe --install`, which starts the `setup.exe` lying beside it) to install it for your
account; see [INSTALL.md](INSTALL.md). *Settings → General* has a switch to start it with Windows.

## If the taskbar is missing

A small guard process stays beside the program and gives the Windows taskbar back if it ends in any way. If it is still missing:

1. Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> to open Task Manager.
2. Choose *Run new task*, then *Browse*, and pick `WindowsShell.exe`.
3. Add ` --restore` after the path and press *OK*.

Restarting the computer helps too, unless the taskbar of Windows Shell is set to start with Windows.

## Remove it

Quit it first. Use *Installed apps* in Windows, run `setup.exe --uninstall`, or run `.\WindowsShell.exe --uninstall` (which starts the
`setup.exe` lying beside it); see [INSTALL.md](INSTALL.md). If you never installed it, delete the files. Your settings are in
`%LOCALAPPDATA%\Barely`, or in `%LOCALAPPDATA%\Smooth` if you had it under that name; delete that folder if you do not want to keep them.

## Good to know

- It has only run on one computer so far, so expect rough edges on others.
- From 0.5.0-vi.3 on, the taskbar of Windows Shell updates itself while you are away. *Settings → About* turns that off.
- If `claude` or `agy` is on your computer, the taskbar of Windows Shell asks them for your AI limits. Turn that off under *Settings → AI limits*.
