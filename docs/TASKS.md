# The task manager

`tasks.exe`, "Tác vụ". Three pages: **processes** (by app, in the background, of Windows), **performance** (processor, memory,
disks, network, the last 60 seconds) and **startup apps**. Vietnamese or English. It runs without administrator rights and says
where those would be needed. Minimise, zoom and close are three round buttons at the right of the title bar, coloured as on a Mac.

- Ending a single ordinary process happens at once; a group, a process of Windows or one that Windows cannot run without is asked
  about first.
- Startup apps are switched the way the Task Manager of Windows does it, so they can always be switched on again.
- Numbers are read once a second on a worker thread, and not at all while the window is minimised or cannot be seen.
- No network, no telemetry. The only thing it keeps is the chosen language, in `%LOCALAPPDATA%\WindowsShell\tasks-language.txt`.

Keyboard: arrows choose a row, Left and Right close and open a group, Delete ends, Ctrl+F or typing searches, Ctrl+1 to 3 change
pages, F5 reads again.

`tasks --page processes|performance|startup`, `tasks --render <page> out.png [light] [vi|en] [scale=2]` draws invented data into
a picture, `--version`, `--help`.

Logic that needs no Windows is in `crates/tasks-core`; the window is shared with the settings, in `crates/window`.
