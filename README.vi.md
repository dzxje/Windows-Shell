<h1 align="center">Windows Shell</h1>
<p align="center">Giao diện nhẹ nhàng hơn cho Windows 11: thanh tác vụ, menu Start, quản lý tệp, quản lý tác vụ và cài đặt trong một chương trình nhỏ.</p>
<p align="center">
  <a href="https://github.com/dzxje/Windows-Shell/releases/latest"><b>Tải về</b></a> ·
  <a href="#cài-trong-hai-phút"><b>Cài đặt</b></a> ·
  <a href="#có-những-gì"><b>Có những gì</b></a> ·
  <a href="#hỏi-đáp"><b>Hỏi đáp</b></a> ·
  <a href="README.md"><b>English</b></a>
</p>

![Thanh tác vụ của Windows Shell cùng cửa sổ Tệp và Tác vụ](docs/images/hero-vi.png)

> [!NOTE]
> Thanh tác vụ ở đây được làm từ [Smooth của fursonek](https://github.com/fursonek/smooth), bản 0.6.0, và trước đây có tên Barely. Ý tưởng và phần
> lớn mã của phần đó là của tác giả gốc: xem [Nguồn và ghi công](#nguồn-và-ghi-công). Windows Shell là dự án cá nhân, không phải bản chính
> thức của Smooth và không liên quan tới Microsoft.

## Vì sao có Windows Shell

- **Windows giống như nhiều chương trình do nhiều người làm.** Ở đây thanh tác vụ, quản lý tệp, quản lý tác vụ và cài đặt dùng chung một giao diện,
  một ngôn ngữ và một kiểu nút cửa sổ.
- **Phải nhẹ.** Tất cả chạy trong một tiến trình. Một cửa sổ thư mục chỉ tốn khoảng một phần mười bộ nhớ so với File Explorer
  ([số đo](#tốn-bao-nhiêu-bộ-nhớ)).
- **Phải dễ gỡ.** Chỉ cài cho tài khoản của bạn, không cần quyền quản trị, và bấm một lần là mọi thứ trở lại như cũ.

## Có hợp với bạn không?

| Hợp nếu bạn… | Chưa nên dùng nếu bạn… |
|---|---|
| muốn màn hình gọn hơn và thích tự sắp xếp | cần phần mềm hoàn chỉnh, có công ty hỗ trợ |
| hay mở nhiều thư mục và muốn có thẻ trong một cửa sổ nhẹ | dùng Windows 10 hoặc máy chạy chip ARM |
| dùng Claude Code, Codex hay Antigravity và muốn theo dõi giới hạn | muốn Explorer biến mất hẳn: nó vẫn chạy phía sau |
| muốn thanh tác vụ và các cửa sổ bằng tiếng Việt hoặc tiếng Anh | cần phần mềm có chữ ký của hãng quen thuộc ở chỗ làm |

## Có những gì

Mỗi phần chạy được riêng. Bạn có thể chỉ dùng thanh tác vụ, hoặc chỉ dùng Tệp.

### Thanh tác vụ và menu Start

![Bảng chính, cài đặt nhanh và menu Start phía trên thanh tác vụ](docs/images/bar-vi.png)

Ứng dụng, giờ, nhạc, Wi-Fi, âm thanh và pin, mỗi thứ nằm trong một viên nhỏ. Viên ở giữa cho thấy điều đang cần: bài hát, hẹn giờ, sự kiện sắp
tới, mã đăng nhập để chép. Bấm vào là mở bảng chính với trình phát nhạc, việc cần làm, thông báo và lịch, có cả ngày âm lịch.

- **Cài đặt nhanh**: âm lượng từng ứng dụng, độ sáng từng màn hình, tắt mọi micro, giữ máy thức và truyền màn hình.
- **Tìm kiếm**: nhấn <kbd>Win</kbd> rồi gõ để tìm ứng dụng, tệp, cài đặt, tính toán hoặc tìm trên web.
- **Những gì bạn đã chép** với <kbd>Win</kbd>+<kbd>V</kbd>, kể cả hình ảnh.
- **Giới hạn AI**: gói Claude, Codex và Antigravity còn bao nhiêu, và báo khi Claude Code đang chờ bạn.
- **Dự án và pull request** trong một bảng. Bảng này chỉ xem, không bao giờ commit hay push.
- Cửa sổ thu nhỏ sẽ co lại vào biểu tượng của nó trên thanh.

Xem thêm: [thanh tác vụ của Windows Shell](docs/BARELY.md) (tiếng Anh).

### Tệp

![Tệp với vài mục đang chọn trong danh sách](docs/images/files-list-vi.png)

Trình quản lý tệp có thẻ, xem dạng danh sách hoặc lưới, nhóm theo ngày, tìm ngay khi gõ, ngăn chi tiết, nén và giải nén zip bằng một lần bấm. Kéo
thả được giữa các cửa sổ, các thẻ và chương trình khác.

Sao chép, di chuyển và xóa đều do chính Windows thực hiện, nên <kbd>Ctrl</kbd>+<kbd>Z</kbd> hoàn tác được và thứ bạn xóa sẽ vào Thùng rác. Mở
mọi thư mục bằng Tệp là một công tắc, tắt sẵn cho tới khi bạn muốn. Xem thêm: [docs/FILES.md](docs/FILES.md).

![Tệp xem dạng lưới, nền sáng](docs/images/files-grid-vi.png)

### Tác vụ

![Trang tiến trình của Tác vụ](docs/images/tasks-processes-vi.png)

Tiến trình xếp theo ứng dụng, kèm bộ xử lý, bộ nhớ, ổ đĩa và card đồ họa; hiệu năng trong một phút gần nhất; ứng dụng khởi động cùng máy, người dùng,
chi tiết và dịch vụ. Có thể kết thúc một tác vụ hoặc cả cây tiến trình, đặt mức ưu tiên, chạy chương trình mới, và luôn hỏi trước khi việc đó có thể
ảnh hưởng tới Windows. Khi thu nhỏ, nó không đo gì cả. Xem thêm: [docs/TASKS.md](docs/TASKS.md).

![Trang hiệu năng của Tác vụ, nền sáng](docs/images/tasks-performance-vi.png)

### Cài đặt

![Cài đặt của Windows Shell](docs/images/settings-vi.png)

Một cửa sổ cho mọi thứ Windows Shell thay đổi được, và ô tìm kiếm tìm ra cả các trang trong Cài đặt của Windows, gõ có dấu hay không dấu đều được. Công
tắc luôn cho thấy trạng thái thật: sau khi đổi, nó đọc lại giá trị từ hệ thống. Xem thêm: [docs/SETTINGS.md](docs/SETTINGS.md).

### Nút cửa sổ hình tròn

![Nút tròn trên cửa sổ của chương trình khác](docs/images/buttons.png)

Ba nút tròn màu như trên máy Mac, có trên cả cửa sổ của những chương trình khác. Nút vẫn nằm bên phải như bạn đã quen, và không có gì được nạp vào chương
trình khác. Tắt sẵn; bật trong *Cài đặt → Giao diện*. Xem thêm: [docs/BUTTONS.md](docs/BUTTONS.md).

<sub>Ảnh các cửa sổ của Windows Shell do chính nó vẽ ra với tệp, tiến trình và tên mẫu. Hai ảnh đầu được ghép từ nhiều cửa sổ; các bảng của thanh tác
vụ không mở cùng lúc. Ảnh nút tròn là ảnh chụp thật với cửa sổ trống; nút có màu xám ở những cửa sổ không nằm phía trước.</sub>

## Cài trong hai phút

Bạn cần **Windows 11, 64-bit**. Không cần quyền quản trị.

1. Tải **`WindowsShell-x64.zip`** từ [bản phát hành mới nhất](https://github.com/dzxje/Windows-Shell/releases/latest) và giải nén toàn bộ.
2. Chạy `setup.exe` rồi bấm *Cài đặt*. Windows có thể cảnh báo vì chương trình chưa có chữ ký số:
   [lý do và cách kiểm tra](#hỏi-đáp).
3. Windows Shell, Tệp, Tác vụ và Cài đặt giờ đã có trong menu Start.

**Chỉ muốn xem thử?** Mở cửa sổ dòng lệnh trong thư mục đó và chạy bên cạnh thanh tác vụ của Windows. Không ẩn gì, không cài gì:

```powershell
.\WindowsShell.exe --try      # thanh tác vụ, nằm cạnh thanh của Windows
.\WindowsShell.exe --files    # chỉ mở Tệp; có cả --tasks và --settings
.\WindowsShell.exe --quit     # tắt tất cả
```

**Đang dùng Barely?** `setup.exe` sẽ thay vào chỗ của nó và giữ nguyên cài đặt, danh sách, lịch và việc khởi động cùng Windows. Từng bước có trong
[Getting started](docs/GETTING-STARTED.md), còn [docs/INSTALL.md](docs/INSTALL.md) liệt kê mọi thứ được đặt vào máy.

## Hoàn tác

| Bạn muốn | Làm như sau |
|---|---|
| thanh tác vụ Windows trở lại | thoát thanh từ menu của nó, hoặc chạy `WindowsShell.exe --restore` |
| thư mục mở lại bằng File Explorer | *Cài đặt → Giới thiệu → Khôi phục*, hoặc `setup.exe --restore` |
| gỡ tất cả | *Ứng dụng đã cài* của Windows, hoặc `setup.exe --uninstall`. Cài đặt riêng được giữ lại, trừ khi thêm `--forget-settings` |

Nếu thanh gặp lỗi và tắt, một tiến trình nhỏ canh bên cạnh sẽ đưa thanh tác vụ Windows trở lại.

## Tốn bao nhiêu bộ nhớ

Bộ nhớ riêng, đo tháng 12 năm 2026 trên một laptop hai màn hình chạy Windows 11 bản dựng 26300:

| | Windows Shell | Windows |
|---|---|---|
| Thanh tác vụ, vừa khởi động | 17 MB, khoảng 25 MB sau khi dùng một lúc | nằm trong Explorer |
| Một cửa sổ thư mục | 9 MB | 94 MB trong File Explorer |
| Quản lý tác vụ | 20 MB | 80 MB |
| Thanh cùng Tệp, Tác vụ và Cài đặt đang mở | 46 MB | |

Phần của thanh tác vụ là **cộng thêm** vào Windows: Explorer vẫn chạy phía sau, vì Cài đặt của Windows, ứng dụng từ Store và thông báo cần nó. Phần tiết
kiệm được nằm ở các cửa sổ bạn mở. Có sẵn một chế độ thử nghiệm bỏ hẳn Explorer, tắt mặc định; [docs/SHELL.md](docs/SHELL.md) ghi rõ những gì không
chạy được khi đó.

## Phím tắt

| Trên thanh tác vụ | |
|---|---|
| <kbd>Win</kbd> | menu Start và tìm kiếm |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | ứng dụng ở vị trí đó trên thanh |
| <kbd>Win</kbd>+<kbd>A</kbd>, <kbd>Win</kbd>+<kbd>N</kbd> | cài đặt nhanh, thông báo |
| <kbd>Win</kbd>+<kbd>V</kbd> | những gì bạn đã chép |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | đổi cửa sổ; gõ chữ để lọc |

| Trong Tệp | |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>T</kbd>, <kbd>Ctrl</kbd>+<kbd>W</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | thẻ mới, đóng thẻ, mở lại thẻ vừa đóng |
| <kbd>Ctrl</kbd>+<kbd>L</kbd>, <kbd>Ctrl</kbd>+<kbd>F</kbd> | gõ đường dẫn, tìm kiếm |
| <kbd>F2</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | đổi tên, thư mục mới |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | hoàn tác |

## Hỏi đáp

**Sao Windows lại cảnh báo?** Chương trình chưa có chữ ký số, vì chứng chỉ tốn tiền. Toàn bộ mã nguồn nằm ở đây. Mỗi bản phát hành ghi mã SHA-256 của từng
tệp, và GitHub chứng nhận chính nó đã build từ mã này: `gh attestation verify WindowsShell.exe -R dzxje/Windows-Shell`.

**Có tự cập nhật không?** Có. Nó hỏi GitHub vài lần mỗi ngày, kiểm tra tệp tải về và thay vào lúc bạn rời máy. Nếu bản mới không chạy được, bản cũ
tự trở lại. Công tắc nằm trong cài đặt của thanh, mục *Giới thiệu*.

**Có những ngôn ngữ nào?** Thanh tác vụ có 16 ngôn ngữ, các cửa sổ có tiếng Việt và tiếng Anh. Tất cả theo ngôn ngữ của Windows.

**Có gửi thông tin gì của tôi đi không?** Không cần tài khoản và không thu thập thống kê. Thanh chỉ lên mạng cho những thứ bạn dùng, như thời tiết hay lịch,
và hỏi giới hạn của các chương trình AI nếu máy bạn có. [Danh sách đầy đủ](docs/BARELY.md#privacy) ghi rõ gửi gì và gửi tới đâu.

**Dùng hằng ngày được chưa?** Thanh tác vụ được dùng hằng ngày lâu nhất. Tệp, Tác vụ, Cài đặt và nút tròn còn mới, và tới giờ tất cả mới chạy trên một máy.
Chưa thử: màn hình cảm ứng, chip ARM, chế độ tương phản cao trong thời gian dài.

**Gặp lỗi thì sao?** Hãy [mở một issue](https://github.com/dzxje/Windows-Shell/issues), ghi bản dựng Windows (`winver`), số màn hình và tỉ lệ phóng.

## Dành cho người viết mã

Viết bằng Rust, do chính bộ dựng hình của Windows vẽ, không có trình duyệt nào bên trong. Cần [Rust](https://rustup.rs) và Visual Studio C++ build tools
(*Desktop development with C++*):

```powershell
cargo build --release -p windows-shell -p setup
.\target\release\WindowsShell.exe --try
```

[docs/DESIGN.md](docs/DESIGN.md) giải thích cách hoạt động, [CONTRIBUTING.md](CONTRIBUTING.md) hướng dẫn cách sửa, và [CHANGELOG.md](CHANGELOG.md) ghi những
gì mới.

## Nguồn và ghi công

Thanh tác vụ, menu Start và các bảng nhanh được làm từ **Smooth**, do **[fursonek](https://github.com/fursonek)** tạo ra và phát triển cùng những người đóng
góp. Ý tưởng, thiết kế và phần lớn mã của phần đó là của họ. Nếu bạn thích, hãy tặng sao và ủng hộ
[dự án gốc](https://github.com/fursonek/smooth).

| | |
|---|---|
| Dự án gốc | <https://github.com/fursonek/smooth>, bản 0.6.0, commit [`f8599a8`](https://github.com/fursonek/smooth/commit/f8599a83c7216d11eca02cb884f4af203839281f) |
| Người sửa | [dzxje](https://github.com/dzxje), từ ngày 26 tháng 12 năm 2026; [những điểm khác](docs/BARELY.md#what-differs-from-the-original) |
| Viết riêng cho dự án này | Tệp, Tác vụ, Cài đặt, nút tròn và bộ cài |
| Mọi người đóng góp và các thư viện | [CREDITS.md](CREDITS.md) |

Lịch sử git của bản gốc được giữ nguyên, nên mỗi thay đổi vẫn mang tên tác giả của nó. Phần sửa ở đây được viết với sự trợ giúp của Claude Code (Anthropic)
và Antigravity (Google).

## Giấy phép

Phần mềm tự do theo [GNU GPL, phiên bản 3](LICENSE), giống bản gốc, và không kèm bảo hành nào. Bạn được dùng, sửa và chia sẻ. Khi chia sẻ, hãy kèm mã nguồn, giữ
phần ghi công, nói rõ bạn đã sửa gì và giữ nguyên giấy phép này.
