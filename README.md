# Windows Shell

Windows Shell là một giao diện mới cho Windows 11, gồm bốn chương trình. Cả bốn chạy bằng quyền của người dùng thường, và không cái nào bắt buộc phải có cái khác.

| Chương trình | Làm gì | Trạng thái |
|---|---|---|
| Smooth (`smooth.exe`) | thanh tác vụ, menu Start, cài đặt nhanh; lấy từ dự án Smooth | Dùng được |
| Tệp (`files.exe`) | trình quản lý tệp ([docs/FILES.md](docs/FILES.md)) | Mới, đang dùng thử |
| Tác vụ (`tasks.exe`) | trình quản lý tác vụ ([docs/TASKS.md](docs/TASKS.md)) | Mới, đang dùng thử |
| Cài đặt (`settings.exe`) | cài đặt của các phần trên và lối vào Cài đặt của Windows ([docs/SETTINGS.md](docs/SETTINGS.md)) | Mới, chưa được thử trên máy thật |

Đây chưa phải bản thay thế đầy đủ cho Windows: phần lớn cài đặt hệ thống vẫn nằm trong Cài đặt của Windows.

![Tệp](docs/images/files/list-dark.png)
![Tác vụ](docs/images/tasks/processes-dark.png)

**Cài đặt.** Lấy tệp zip (gói `windows-shell-x64` trong tab *Actions*), giải nén toàn bộ, rồi chạy `setup.exe`. Chỉ cài cho tài khoản của bạn, không cần quyền quản trị. Nếu Smooth đã được cài riêng thì bản đó được giữ nguyên. Chi tiết: [docs/INSTALL.md](docs/INSTALL.md).

**Hoàn tác.**

- Thư mục mở lại như cũ: trong Cài đặt, trang *Giới thiệu*, bấm *Khôi phục*; hoặc chạy `setup.exe --restore`.
- Đưa thanh tác vụ Windows trở lại: thoát Smooth, hoặc chạy `smooth.exe --restore`.
- Gỡ tất cả: *Cài đặt → Giới thiệu → Gỡ cài đặt*, hoặc mục *Ứng dụng đã cài* của Windows. Cài đặt riêng của bạn được giữ lại.

**Tự build.** Cần [Rust](https://rustup.rs) và Visual Studio C++ build tools (mục *Desktop development with C++*):

```powershell
cargo build --release -p smooth-shell -p files -p tasks -p settings -p setup
```

Các file nằm trong `target\release`. Muốn thử thanh tác vụ mà không ẩn gì của Windows: `.\smooth.exe --try`, tắt bằng `.\smooth.exe --quit`.

**Ghi công.** Dựa trên Smooth của fursonek và những người đóng góp cho dự án đó (https://github.com/fursonek/smooth), được dzxje chỉnh sửa từ
ngày 26 tháng 12 năm 2026. Phần mềm theo giấy phép GPL-3.0. Danh sách đầy đủ người đóng góp xem trong [docs/SMOOTH.md](docs/SMOOTH.md).

---

# Windows Shell

Windows Shell is a new interface for Windows 11, made of four programs. All of them run with the rights of an ordinary user, and none requires another.

| Program | What it does | Status |
|---|---|---|
| Smooth (`smooth.exe`) | taskbar, Start menu, quick settings; from the Smooth project | Working |
| Files (`files.exe`) | file manager ([docs/FILES.md](docs/FILES.md)) | New, being tried out |
| Task Manager (`tasks.exe`) | task manager ([docs/TASKS.md](docs/TASKS.md)) | New, being tried out |
| Settings (`settings.exe`) | the settings of the parts above and the way into those of Windows ([docs/SETTINGS.md](docs/SETTINGS.md)) | New, not yet tried on a real computer |

This is not a complete replacement for Windows: most system settings are still in the Settings of Windows.

![Files](docs/images/files/list-dark.png)
![Task Manager](docs/images/tasks/processes-dark.png)

**Installing.** Get the zip (the `windows-shell-x64` artifact in the *Actions* tab), extract all of it, and run `setup.exe`. It installs for your account only and needs no administrator. A separately installed Smooth is left as it is. Details: [docs/INSTALL.md](docs/INSTALL.md).

**Undoing.**

- Folders open as before: in Settings, page *About*, press *Restore*; or run `setup.exe --restore`.
- The Windows taskbar back: quit Smooth, or run `smooth.exe --restore`.
- Remove everything: *Settings → About → Uninstall*, or *Installed apps* in Windows. Your own settings are kept.

**Building.** You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools (the *Desktop development with C++* workload):

```powershell
cargo build --release -p smooth-shell -p files -p tasks -p settings -p setup
```

The programs are written to `target\release`. To try the taskbar without hiding anything of Windows: `.\smooth.exe --try`, and `.\smooth.exe --quit` to stop.

**Credits.** Based on Smooth by fursonek and its contributors (https://github.com/fursonek/smooth), changed by dzxje since 26 December 2026.
Licensed under GPL-3.0. For the full list of contributors, see [docs/SMOOTH.md](docs/SMOOTH.md).
