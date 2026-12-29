# The task manager

`WindowsShell.exe --tasks`, "Tác vụ". Seven pages: **processes** (by app, in the background, of Windows), **performance** (processor, memory,
disks, network, graphics cards, the last 60 seconds), **app history**, **startup apps**, **users**, **details** (every process with
its number, user, threads, priority and command line) and **services**. "Run new" (Ctrl+N) starts a program, on request as administrator.
Vietnamese or English. It runs without administrator rights and says where those would be needed. When the taskbar of Windows Shell is
running, it runs on a thread of its own in the same process (and a panic in it ends only that window); otherwise it runs alone in its own
process, and started again as administrator it is always a process of its own. Minimise, zoom and close are three round buttons at the right
of the title bar, coloured as on a Mac.

- Ending a single ordinary process happens at once; a group, a process of Windows or one that Windows cannot run without is asked
  about first.
- Startup apps are switched the way the Task Manager of Windows does it, so they can always be switched on again.
- The same goes for a process tree, for another priority of a process of Windows, for Realtime, and for stopping or restarting a service.
- App history counts from when the window was opened. Windows keeps a longer one, but lets no other program read it.
- What a single process sends over the network is not shown: Windows tells that only to administrators, and not in full.
- Graphics cards come from the performance counters of Windows. A process counts by the busiest part of a card, not by their sum.
- Only what the open page shows is read.
- Numbers are read once a second on a worker thread, and not at all while the window is minimised or cannot be seen.
- No network, no telemetry. It keeps nothing. The language is that of Windows.

Keyboard: arrows choose a row, Left and Right close and open a group, Delete ends, Ctrl+F or typing searches, Ctrl+1 to 7 change
pages, F5 reads again. A right click or Shift+F10 opens the menu of a row; a double click on a process shows it among the details.

`WindowsShell.exe --tasks --page processes|performance|history|startup|users|details|services`,
`WindowsShell.exe --tasks --render <page> out.png [light] [vi|en] [scale=2]` draws invented data into a picture,
`WindowsShell.exe --tasks --version`, `--help`.

Logic that needs no Windows is in `crates/tasks-core`; `crates/tasks` is a library called by `crates/app`, and the window is shared with the
settings, in `crates/window`.
