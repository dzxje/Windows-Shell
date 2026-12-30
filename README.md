<h1 align="center">Windows Shell</h1>
<p align="center">A calmer face for Windows 11: taskbar, Start menu, file manager, task manager and settings in one small program.</p>
<p align="center">
  <a href="https://github.com/dzxje/Windows-Shell/releases/latest"><b>Download</b></a> ·
  <a href="#get-it-in-two-minutes"><b>Install</b></a> ·
  <a href="#what-is-in-it"><b>What is in it</b></a> ·
  <a href="#questions"><b>Questions</b></a> ·
  <a href="README.vi.md"><b>Tiếng Việt</b></a>
</p>

![The bar of Windows Shell with Files and Task Manager open](docs/images/hero-en.png)

> [!NOTE]
> The taskbar in it is made from [Smooth by fursonek](https://github.com/fursonek/smooth), version 0.6.0, and was called Barely before. The idea
> and most of the code of that part are the original author's: see [Sources and credits](#sources-and-credits). Windows Shell is a
> personal project, not an official build of Smooth, and has nothing to do with Microsoft.

## Why it exists

- **Windows feels like many programs by many hands.** Here the bar, the file manager, the task manager and the settings share one look, one language
  and one set of window buttons.
- **It should be light.** Everything runs in one process. A folder window takes about a tenth of the memory of one in File Explorer
  ([measured](#how-much-memory-it-takes)).
- **It should be easy to leave.** It installs for your account only, asks for no administrator, and one click brings everything back.

## Is it for you?

| It fits if you… | Better not if you… |
|---|---|
| want a cleaner desktop and like to arrange it your way | need something finished and supported by a company |
| open many folders and want tabs in a light window | use Windows 10, or a PC with an ARM processor |
| use Claude Code, Codex or Antigravity and keep an eye on limits | expect Explorer to go away: it keeps running behind it |
| want your bar and windows in Vietnamese or English | need software signed by a known publisher at work |

## What is in it

Every part works without the others. Take the bar alone, or only Files.

### The bar and the Start menu

![Home panel, quick settings and Start menu above the bar](docs/images/bar-en.png)

Your apps, the time, music, Wi-Fi, sound and battery, each in a small island of its own. The pill in the middle shows what matters now: the
song, a timer, the next event, a login code to copy. A click opens the home panel with player, to-dos, notifications and calendar.

- **Quick settings** with a volume for each app, the brightness of every screen, a switch for all microphones, keep awake and casting.
- **Search**: press <kbd>Win</kbd> and type for apps, files, settings, sums or the web.
- **Everything you copied** with <kbd>Win</kbd>+<kbd>V</kbd>, pictures included.
- **AI limits**: how much of your Claude, Codex and Antigravity plans is left, and a sign when Claude Code waits for you.
- **Your projects and pull requests** in one panel, which only looks and never commits or pushes.
- A window you minimise shrinks into its icon on the bar.

More about it: [the taskbar of Windows Shell](docs/BARELY.md).

### Files

![Files with a selection in the list](docs/images/files-list-en.png)

A file manager with tabs, a list and a grid, groups by date, search as you type, a pane with details, and zip files made and opened with one
click. Files can be dragged between windows, tabs and other programs.

Copying, moving and deleting go through Windows' own engine, so <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes them back and what you delete goes to
the Recycle Bin. Opening every folder with Files is a switch, off until you want it. More: [docs/FILES.md](docs/FILES.md).

![Files with the grid, light](docs/images/files-grid-en.png)

### Task Manager

![Processes in Task Manager](docs/images/tasks-processes-en.png)

Processes by app, with processor, memory, disk and graphics card; performance over the last minute; startup apps, users, details and services.
It ends tasks and trees, sets priorities and starts programs, and asks first where Windows itself could suffer. While it is minimised it
measures nothing. More: [docs/TASKS.md](docs/TASKS.md).

![Performance in Task Manager, light](docs/images/tasks-performance-en.png)

### Settings

![The settings of Windows Shell](docs/images/settings-en.png)

One window for what Windows Shell can change, with a search that also finds the pages of the Settings of Windows. Every switch shows what is really
so: after a change it reads the value back. More: [docs/SETTINGS.md](docs/SETTINGS.md).

### Round window buttons

![Round buttons on the windows of other programs](docs/images/buttons.png)

Three round buttons, coloured as on a Mac, on the windows of your other programs too. They stay at the right, where you expect them, and nothing is
loaded into the other programs. Off until you switch them on under *Settings → Appearance*. More: [docs/BUTTONS.md](docs/BUTTONS.md).

<sub>Windows Shell drew the pictures of its own windows itself, with invented files, processes and names. In the first two, several of them were put
together; the panels of the bar do not open all at once. The round buttons are a real screenshot, with empty windows; they are grey on windows
that are not in front.</sub>

## Get it in two minutes

You need **Windows 11, 64-bit**. No administrator rights.

1. Download **`WindowsShell-x64.zip`** from the [latest release](https://github.com/dzxje/Windows-Shell/releases/latest) and extract all of it.
2. Run `setup.exe` and press *Install*. Windows may warn you, because the program is not signed:
   [why, and how to check it](#questions).
3. Windows Shell, Files, Task Manager and Settings are now in your Start menu.

**Only want to look?** Open a terminal in the folder and run it beside your taskbar. Nothing is hidden and nothing is installed:

```powershell
.\WindowsShell.exe --try      # the bar, beside the Windows taskbar
.\WindowsShell.exe --files    # only Files; also --tasks and --settings
.\WindowsShell.exe --quit     # end all of it
```

**Coming from Barely?** `setup.exe` takes its place and keeps your settings, lists, calendars and what starts with Windows.
[Getting started](docs/GETTING-STARTED.md) shows every step, and [docs/INSTALL.md](docs/INSTALL.md) lists everything that is put on the PC.

## How to undo it

| You want | Do this |
|---|---|
| the Windows taskbar back | quit the bar from its menu, or run `WindowsShell.exe --restore` |
| folders to open in File Explorer again | *Settings → About → Restore*, or `setup.exe --restore` |
| to remove everything | *Installed apps* in Windows, or `setup.exe --uninstall`. Your settings stay, unless you add `--forget-settings` |

If the bar ever crashes, a small guard process beside it brings the Windows taskbar back.

## How much memory it takes

Private memory, measured in December 2026 on one laptop with two screens and Windows 11 build 26300:

| | Windows Shell | Windows |
|---|---|---|
| Bar, just started | 17 MB, about 25 MB after some use | the taskbar is part of Explorer |
| One folder window | 9 MB | 94 MB in File Explorer |
| Task manager | 20 MB | 80 MB |
| Bar with Files, Task Manager and Settings open | 46 MB | |

The bar comes **on top of** Windows: Explorer keeps running behind it, because Windows Settings, apps from the Store and notifications need it.
What you save is in the windows you open. An experiment that leaves Explorer out is included and off;
[docs/SHELL.md](docs/SHELL.md) says what does not work then.

## Shortcuts

| On the bar | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar |
| <kbd>Win</kbd>+<kbd>A</kbd>, <kbd>Win</kbd>+<kbd>N</kbd> | quick settings, notifications |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | switch windows; type to filter |

| In Files | |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>T</kbd>, <kbd>Ctrl</kbd>+<kbd>W</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | new tab, close it, bring it back |
| <kbd>Ctrl</kbd>+<kbd>L</kbd>, <kbd>Ctrl</kbd>+<kbd>F</kbd> | type a path, search |
| <kbd>F2</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | rename, new folder |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | undo |

## Questions

**Why does Windows warn me?** The program is not signed, as a certificate costs money. The source is all here. Each release lists the SHA-256 of its
files, and GitHub proves that it built them from this code: `gh attestation verify WindowsShell.exe -R dzxje/Windows-Shell`.

**Does it update itself?** Yes. It asks GitHub a few times a day, checks what it downloads and puts it in place while you are away. If the new
version does not start, the old one comes back. The switch is in the settings of the bar, under *About*.

**Which languages does it speak?** The bar speaks 16, the windows Vietnamese and English. All of them follow the language of Windows.

**Does it send anything about me?** There is no account and no statistics. The bar goes online for what you use in it, such as weather or
calendars, and asks for the limits of your AI programs if you have them. The [full list](docs/BARELY.md#privacy) says what goes where.

**Is it ready for everyday use?** The bar has been in daily use the longest. Files, Task Manager, Settings and the round buttons are new, and so far
all of it has run on one computer. Not tried: touch screens, ARM, high contrast over a long time.

**Something is wrong.** Please [open an issue](https://github.com/dzxje/Windows-Shell/issues) with your build of Windows (`winver`), your screens and
their scaling.

## For developers

Written in Rust, drawn by the compositor of Windows itself, with no browser engine inside. You need [Rust](https://rustup.rs) and the Visual Studio C++
build tools (*Desktop development with C++*):

```powershell
cargo build --release -p windows-shell -p setup
.\target\release\WindowsShell.exe --try
```

[docs/DESIGN.md](docs/DESIGN.md) explains how it works, [CONTRIBUTING.md](CONTRIBUTING.md) how to change it, and [CHANGELOG.md](CHANGELOG.md) what
is new.

## Sources and credits

The taskbar, the Start menu and the quick panels are made from **Smooth**, created by **[fursonek](https://github.com/fursonek)** and developed with its
contributors. The idea, the design and most of the code of that part are theirs. If you like it, please star and support
[the original project](https://github.com/fursonek/smooth).

| | |
|---|---|
| Original project | <https://github.com/fursonek/smooth>, version 0.6.0, commit [`f8599a8`](https://github.com/fursonek/smooth/commit/f8599a83c7216d11eca02cb884f4af203839281f) |
| Changed by | [dzxje](https://github.com/dzxje), since 26 December 2026; [what differs](docs/BARELY.md#what-differs-from-the-original) |
| Written for this project | Files, Task Manager, Settings, the round buttons and the installer |
| Everybody who took part, and the libraries | [CREDITS.md](CREDITS.md) |

The git history of the original is kept, so each change still carries the name of its author. The changes here were written with the help of Claude
Code (Anthropic) and Antigravity (Google).

## Licence

Free software under the [GNU GPL, version 3](LICENSE), like the original, and without any warranty. You may use, change and share it. If you share
it, include the source, keep the credits, say what you changed, and keep this licence.
