# Round buttons for every window

Windows Shell can lay three round buttons, as on a Mac, over the buttons of other programs' windows. They are off until switched on in
*Settings → Appearance* (*Giao diện*), and run inside the same process as the taskbar of Windows Shell, or on their own with
`WindowsShell.exe --buttons`.

- They stay at the right, where the original ones are: the left corner of browsers and File Explorer has tabs in it. Closing is in the corner.
- Nothing is loaded into other programs and nothing of their windows is changed. A small window of ours stays right above each of theirs, follows
  it, continues the title bar it sees beside the buttons, and sends on what is pressed (`WM_SYSCOMMAND`). When the round buttons end, in
  whatever way, the original ones are there again.
- The right mouse button on them offers to keep the original ones of a program. The list is `%LOCALAPPDATA%\WindowsShell\buttons-skip.txt`,
  one name in a line; *Reset* in the settings empties it.

Left alone: programs that run as administrator (Windows does not pass our clicks on), windows whose buttons Windows does not know
of because the program draws them itself (Zalo and the Claude app do), windows laid out from right to left, everything while high
contrast is on, and what is in full screen. While a window is moved fast the buttons can be a frame behind, and a window taken
right beside the buttons does not snap to the edges. The choice of layouts that Windows shows over the maximise button does not
come up; <kbd>Win</kbd>+<kbd>Z</kbd> opens it.

`WindowsShell.exe --buttons` starts only the round buttons, `WindowsShell.exe --buttons --quit` ends them, and `WindowsShell.exe --version`
says which version it is. The code is a library in `crates/buttons`, called by `crates/app`.
