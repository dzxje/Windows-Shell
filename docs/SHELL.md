# Windows Shell in place of Explorer

An experiment, off by default. Explorer is two things: the program for folders, and the shell, which draws the desktop and the taskbar and
runs all the time. With *Settings → Files → Windows Shell in place of Explorer* the second one is done by `WindowsShell.exe --shell`, from the
next sign-in on and for this user alone. Windows still opens a folder with Explorer where a program asks for exactly that.

## What it does itself

- **Desktop** (`crates/desktop`): the wallpaper on every screen, the icons of the user's and the public desktop, the Recycle Bin. Opening,
  menus, renaming, copying and dropping are done by the shell folder of Windows, which works in any process. The places of the icons are kept in
  `desktop\places.json` in the data folder; those of Explorer are not taken over. The wallpaper lies in a mapped file, so it takes no memory
  of its own.
- **Notification area** (`platform/tray.rs`) and bars of other programs at the edges of the screens (`core/appbar.rs`).
- **What starts with Windows**, once after signing in: the registry, the startup folders, and what Task Manager has switched off stays off.
- **Shortcuts**: Win alone, Win+1…9, A, B, D, E, I, K, L, M, N, P, Q, R, S, U, V, X, the arrows, Pause, Win+Shift+S, and the volume keys.

## What is missing

- Startup tasks of apps from the Store, slideshows as a wallpaper, Win+Tab and virtual desktops, the menu *View* of the desktop.
- Screen readers find nothing on the desktop yet.
- **The Settings of Windows and apps from the Store do not open** (error 0x80040900), and notifications, the emoji panel and the touch keyboard do
  not show. Tried by signing in with it on Windows 11 Home, build 26300, which has no way of its own for a shell that is not Explorer. So
  this is not for everyday use yet.
- Not known: Win+V, Win+E, Win+R and Win+X in this mode, dragging on the desktop, and desktop programs that come as a package.

## The way back

- *Settings → Files → Back to Explorer*, or *Quit* in the menu of the bar: Explorer is there at once, and stays.
- A second process watches. If the program ends or does not answer for a minute, it is started again; after three times within two minutes, or when it hangs twice in half an hour,
  Explorer takes over and the switch is off.
- By hand: Ctrl+Shift+Esc, *Run new task*, and
  `reg delete "HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v Shell /f`, then `explorer.exe`.
