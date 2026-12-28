# Windows Shell

Windows Shell là một giao diện mới cho Windows 11, làm từng phần một. Phần đầu tiên là thanh tác vụ, lấy từ dự án Smooth. Các phần còn lại,
gồm trình quản lý tệp, cài đặt và trình quản lý tác vụ, đang được làm.

| Phần | Trạng thái |
|---|---|
| Thanh tác vụ (Taskbar) | Có sẵn, lấy từ Smooth, đang dùng được |
| Menu Start | Có sẵn, lấy từ Smooth, đang dùng được |
| Cài đặt nhanh (Quick settings) | Có sẵn, lấy từ Smooth, đang dùng được |
| Trình quản lý tệp (File manager) | Đang làm |
| Cài đặt (Settings) | Dự kiến |
| Trình quản lý tác vụ (Task Manager) | Dự kiến |

**Cách build.** Cần cài [Rust](https://rustup.rs) và Visual Studio C++ build tools (mục *Desktop development with C++*). Sau đó chạy:

```powershell
cargo build --release -p smooth-shell
```

File chạy nằm ở `target\release\smooth.exe`.

**Cách thử an toàn.** Chạy thử bên cạnh thanh tác vụ Windows, không ẩn gì cả:

```powershell
.\smooth.exe --try
```

Muốn tắt thì chạy `.\smooth.exe --quit`. Muốn đưa thanh tác vụ Windows trở lại thì chạy `.\smooth.exe --restore`.

**Ghi công.** Dựa trên Smooth của fursonek và những người đóng góp cho dự án đó (https://github.com/fursonek/smooth), được dzxje chỉnh sửa từ
ngày 26 tháng 12 năm 2026. Phần mềm theo giấy phép GPL-3.0. Danh sách đầy đủ người đóng góp xem trong [docs/SMOOTH.md](docs/SMOOTH.md).

---

# Windows Shell

Windows Shell is a new interface for Windows 11, built in parts. The first part is the taskbar, taken from the Smooth project. The other
parts, a file manager, settings and a task manager, are still being built.

| Part | Status |
|---|---|
| Taskbar | Available, from Smooth, working |
| Start menu | Available, from Smooth, working |
| Quick settings | Available, from Smooth, working |
| File manager | In progress |
| Settings | Planned |
| Task Manager | Planned |

**How to build.** You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools (the *Desktop development with C++* workload).
Then run:

```powershell
cargo build --release -p smooth-shell
```

The program is written to `target\release\smooth.exe`.

**How to try it safely.** Run it beside the Windows taskbar. Nothing is hidden:

```powershell
.\smooth.exe --try
```

To stop it, run `.\smooth.exe --quit`. To bring the Windows taskbar back, run `.\smooth.exe --restore`.

**Credits.** Based on Smooth by fursonek and its contributors (https://github.com/fursonek/smooth), changed by dzxje since 26 December 2026.
Licensed under GPL-3.0. For the full list of contributors, see [docs/SMOOTH.md](docs/SMOOTH.md).
