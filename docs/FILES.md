# The file manager

`WindowsShell.exe --files [folder]` opens the file manager, in the look of the bar. When the taskbar of Windows Shell is running, the window
runs on a thread of its own in the same process (and a panic in it ends only that window); otherwise it runs alone in its own process.
`WindowsShell.exe --quit` closes it too, except while a copy is running, when it stays until it is done. It shares the crates `motion`,
`shapes`, `compose`, and does not need the bar to run.

Its window buttons are three round ones at the right, coloured as on a Mac (`crates/window`, `lights`, shared with Tasks and Settings); the
green one still offers Windows' snap layouts. The look is quiet: what is chosen has a soft tint of the accent, and hairlines stand
where there were boxes.

Files can be dragged onto a folder in the list, a place at the side, a part of the path or a tab, in the same window or another, and to and
from other programs. As in Explorer they move within a drive and are copied across drives; Ctrl copies, Shift moves, Esc gives up.

## Rules

1. **Never lose a file.** Copying, moving, deleting and renaming go through Windows' own engine (`IFileOperation`), with undo. Nothing here
   overwrites or deletes with `std::fs`. Deleting means the Recycle Bin, unless the person asks for more and confirms it.
2. **The window never waits for a disk.** Folders, icons, thumbnails, sizes and file jobs live on other threads and answer with messages. An
   answer carries the number of the request; one that is no longer wanted is dropped.
3. **Nothing runs when the window is closed**, and nothing runs when nothing happens. No service, no index, no start with Windows.
4. **What can be decided without Windows is decided in `files-core`** and has tests.
5. Goals: a window in under 100 ms, under 40 MB of private memory with one folder of 1,000 files open.

## Parts

| Where | What |
|---|---|
| `crates/files-core` | Entries, sorting, grouping, searching, selection, tabs with their history, paths and breadcrumbs, names, sizes and dates as text. No Windows, no drawing. |
| `crates/files/src/os` | Reading folders, watching them, drives, known folders, icons, thumbnails, file jobs, clipboard, the menu of Windows. No drawing. |
| `crates/files/src` | Library called by `crates/app`: the window, the views, input. |

In `crates/files/src`: `win` is the window and its messages, `app` takes them and the workers' answers, `state` is what is shown, `views`
paint it and say what can be clicked, `screen` holds the visuals. `WindowsShell.exe --files --render <view> out.png [light] [vi|en]` draws
the window with invented folders into a picture, without opening it. Settings are in `config.txt` under `%LOCALAPPDATA%\Smooth\Files`.
