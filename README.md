# Windows Shell

Windows Shell là một giao diện mới cho Windows 11, gói trong một chương trình (`WindowsShell.exe`). Tất cả chạy trong một tiến trình bằng
quyền của người dùng thường, mỗi cửa sổ một luồng riêng; không phần nào bắt buộc phải có phần khác.

| Phần | Làm gì | Trạng thái |
|---|---|---|
| Thanh tác vụ (`WindowsShell.exe`) | thanh tác vụ, menu Start, cài đặt nhanh; phát triển từ dự án Smooth ([docs/BARELY.md](docs/BARELY.md)) | Dùng được |
| Tệp (`--files`) | trình quản lý tệp ([docs/FILES.md](docs/FILES.md)) | Mới, đang dùng thử |
| Tác vụ (`--tasks`) | trình quản lý tác vụ ([docs/TASKS.md](docs/TASKS.md)) | Mới, đang dùng thử |
| Cài đặt (`--settings`) | cài đặt của các phần trên và lối vào Cài đặt của Windows ([docs/SETTINGS.md](docs/SETTINGS.md)) | Mới, đang dùng thử |
| Nút tròn (`--buttons`) | ba nút tròn kiểu Mac cho cửa sổ của mọi chương trình, tắt sẵn ([docs/BUTTONS.md](docs/BUTTONS.md)) | Mới, đang dùng thử |

Đây chưa phải bản thay thế đầy đủ cho Windows: phần lớn cài đặt hệ thống vẫn nằm trong Cài đặt của Windows.

![Tệp](docs/images/files/list-dark.png)
![Tác vụ](docs/images/tasks/processes-dark.png)

**Cài đặt.** Tải `WindowsShell.exe` và `setup.exe` từ bản phát hành (hoặc lấy tệp zip `windows-shell-x64` trong tab *Actions* rồi giải nén
toàn bộ), sau đó chạy `setup.exe`. Chỉ cài cho tài khoản của bạn, không cần quyền quản trị. Chi tiết: [docs/INSTALL.md](docs/INSTALL.md).

**Hoàn tác.**

- Thư mục mở lại như cũ: trong Cài đặt, trang *Giới thiệu*, bấm *Khôi phục*; hoặc chạy `setup.exe --restore`.
- Đưa thanh tác vụ Windows trở lại: thoát thanh tác vụ của Windows Shell (`WindowsShell.exe --leave` hoặc `--quit`), hoặc chạy
  `WindowsShell.exe --restore`.
- Gỡ tất cả: *Cài đặt → Giới thiệu → Gỡ cài đặt*, chạy `setup.exe --uninstall`, hoặc mục *Ứng dụng đã cài* của Windows. Cài đặt riêng của
  bạn được giữ lại.

**Tự build.** Cần [Rust](https://rustup.rs) và Visual Studio C++ build tools (mục *Desktop development with C++*):

```powershell
cargo build --release -p windows-shell -p setup
```

Các file (`WindowsShell.exe` và `setup.exe`) nằm trong `target\release`. Muốn thử thanh tác vụ mà không ẩn gì của Windows:
`.\WindowsShell.exe --try`, tắt thanh tác vụ bằng `.\WindowsShell.exe --leave` hoặc tắt tất cả bằng `.\WindowsShell.exe --quit`.

**Ghi công.** Dựa trên Smooth của fursonek và những người đóng góp cho dự án đó (https://github.com/fursonek/smooth), được dzxje chỉnh sửa từ
ngày 26 tháng 12 năm 2026. Phần mềm theo giấy phép GPL-3.0. Danh sách đầy đủ người đóng góp và thư viện: [CREDITS.md](CREDITS.md).

---

# Windows Shell

Windows Shell is a new interface for Windows 11, in one program (`WindowsShell.exe`). Everything runs in one process with the rights of an
ordinary user, each window on a thread of its own; none of the parts requires another.

| Part | What it does | Status |
|---|---|---|
| Taskbar (`WindowsShell.exe`) | taskbar, Start menu, quick settings; made from the Smooth project ([docs/BARELY.md](docs/BARELY.md)) | Working |
| Files (`--files`) | file manager ([docs/FILES.md](docs/FILES.md)) | New, being tried out |
| Task Manager (`--tasks`) | task manager ([docs/TASKS.md](docs/TASKS.md)) | New, being tried out |
| Settings (`--settings`) | the settings of the parts above and the way into those of Windows ([docs/SETTINGS.md](docs/SETTINGS.md)) | New, being tried out |
| Buttons (`--buttons`) | three round buttons, as on a Mac, on the windows of every program; off at first ([docs/BUTTONS.md](docs/BUTTONS.md)) | New, being tried out |

This is not a complete replacement for Windows: most system settings are still in the Settings of Windows.

![Files](docs/images/files/list-dark.png)
![Task Manager](docs/images/tasks/processes-dark.png)

**Installing.** Download `WindowsShell.exe` and `setup.exe` from the release (or get the `windows-shell-x64` zip in the *Actions* tab and
extract all of it), then run `setup.exe`. It installs for your account only and needs no administrator. Details:
[docs/INSTALL.md](docs/INSTALL.md).

**Undoing.**

- Folders open as before: in Settings, page *About*, press *Restore*; or run `setup.exe --restore`.
- The Windows taskbar back: quit the taskbar of Windows Shell (`WindowsShell.exe --leave` or `--quit`), or run `WindowsShell.exe --restore`.
- Remove everything: *Settings → About → Uninstall*, run `setup.exe --uninstall`, or *Installed apps* in Windows. Your own settings are kept.

**Building.** You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools (the *Desktop development with C++* workload):

```powershell
cargo build --release -p windows-shell -p setup
```

The programs (`WindowsShell.exe` and `setup.exe`) are written to `target\release`. To try the taskbar without hiding anything of Windows:
`.\WindowsShell.exe --try`, `.\WindowsShell.exe --leave` to stop the taskbar, or `.\WindowsShell.exe --quit` to stop everything.

**Credits.** Based on Smooth by fursonek and its contributors (https://github.com/fursonek/smooth), changed by dzxje since 26 December 2026.
Licensed under GPL-3.0. All contributors and libraries: [CREDITS.md](CREDITS.md).
