# Round buttons for every window

`buttons.exe` lays three round buttons, as on a Mac, over the buttons of other programs' windows. It is off until it is
switched on in *Settings → Appearance* (*Giao diện*), and then starts with Windows (`HKCU\…\Run`, *Windows Shell Buttons*).

- They stay at the right, where the original ones are: the left corner of browsers and File Explorer has tabs in it. Closing is in the corner.
- Nothing is loaded into other programs and nothing of their windows is changed. A small window of ours stays right above each of theirs, follows
  it, continues the title bar it sees beside the buttons, and sends on what is pressed (`WM_SYSCOMMAND`). When `buttons.exe` ends, in
  whatever way, the original ones are there again.
- The right mouse button on them offers to keep the original ones of a program. The list is `%LOCALAPPDATA%\WindowsShell\buttons-skip.txt`,
  one name in a line; *Reset* in the settings empties it.

Left alone: programs that run as administrator (Windows does not pass our clicks on), windows whose buttons Windows does not know
of because the program draws them itself (Zalo and the Claude app do), windows laid out from right to left, everything while high
contrast is on, and what is in full screen. While a window is moved fast the buttons can be a frame behind, and a window taken
right beside the buttons does not snap to the edges. The choice of layouts that Windows shows over the maximise button does not
come up; <kbd>Win</kbd>+<kbd>Z</kbd> opens it.

`buttons.exe --quit` ends it, `--version` says which one it is.
