//! Every word the window shows, in Vietnamese and in English.
use files_core::names::Invalid;
use files_core::text::Lang;

macro_rules! words {
    ($($name:ident: $vi:expr, $en:expr;)*) => {
        pub struct Words { $(pub $name: &'static str,)* }
        const VI: Words = Words { $($name: $vi,)* };
        const EN: Words = Words { $($name: $en,)* };
    };
}

words! {
    app: "Tệp", "Files";
    new_tab: "Thẻ mới", "New tab";
    close_tab: "Đóng thẻ", "Close tab";
    minimise: "Thu nhỏ", "Minimise";
    maximise: "Phóng to hoặc khôi phục", "Maximise or restore";
    close: "Đóng cửa sổ", "Close window";
    back: "Quay lại", "Back";
    forward: "Tiến tới", "Forward";
    up: "Lên một cấp", "Up one level";
    edit_path: "Sửa đường dẫn", "Edit path";
    search_in: "Tìm trong", "Search";
    clear_search: "Xóa tìm kiếm", "Clear search";
    search_deeper: "Nhấn Enter để tìm cả thư mục con", "Press Enter to search subfolders";
    searching: "Đang tìm trong thư mục con…", "Searching subfolders…";
    searched: "Kết quả trong cả thư mục con", "Results from subfolders";
    search_full: "Quá nhiều kết quả, chỉ hiện phần đầu", "Too many results, showing the first ones";
    list: "Danh sách", "List";
    grid: "Lưới", "Grid";
    sort: "Sắp xếp", "Sort";
    details: "Ngăn chi tiết", "Details pane";
    quick: "Truy cập nhanh", "Quick access";
    drives: "Ổ đĩa", "Drives";
    desktop: "Desktop", "Desktop";
    downloads: "Tải xuống", "Downloads";
    documents: "Tài liệu", "Documents";
    pictures: "Ảnh", "Pictures";
    music: "Nhạc", "Music";
    videos: "Video", "Videos";
    bin: "Thùng rác", "Recycle Bin";
    disk: "Ổ đĩa cục bộ", "Local disk";
    removable: "Ổ đĩa di động", "Removable disk";
    network: "Ổ đĩa mạng", "Network drive";
    cd: "Ổ CD", "CD drive";
    col_name: "Tên", "Name";
    col_date: "Ngày sửa", "Date modified";
    col_kind: "Loại", "Type";
    col_size: "Kích thước", "Size";
    ascending: "Tăng dần", "Ascending";
    descending: "Giảm dần", "Descending";
    folder: "Thư mục", "Folder";
    open: "Mở", "Open";
    open_tab: "Mở trong tab mới", "Open in new tab";
    open_with: "Mở bằng…", "Open with…";
    cut: "Cắt", "Cut";
    copy: "Sao chép", "Copy";
    paste: "Dán", "Paste";
    move_to: "Di chuyển", "Move";
    rename: "Đổi tên", "Rename";
    zip: "Nén thành ZIP", "Compress to ZIP";
    zip_short: "Nén", "Compress";
    unzip: "Giải nén", "Extract";
    delete: "Xóa", "Delete";
    properties: "Thuộc tính", "Properties";
    windows_menu: "Hiện menu của Windows", "Show Windows menu";
    terminal: "Mở Terminal ở đây", "Open Terminal here";
    copy_path: "Sao chép đường dẫn", "Copy path";
    copy_path_short: "Chép đường dẫn", "Copy path";
    new_folder: "Thư mục mới", "New folder";
    select_all: "Chọn tất cả", "Select all";
    show_hidden: "Hiện mục ẩn", "Show hidden items";
    refresh: "Tải lại", "Refresh";
    total_size: "Tổng kích thước", "Total size";
    folders: "Thư mục", "Folders";
    files: "Tệp", "Files";
    location: "Vị trí", "Location";
    item_count: "Số mục", "Items";
    file_size: "Kích thước tệp", "File size";
    free: "Còn trống", "Free";
    undo: "Hoàn tác", "Undo";
    dismiss: "Đóng thông báo", "Dismiss";
    recycled: "Đã chuyển vào Thùng rác", "Moved to the Recycle Bin";
    path_copied: "Đã sao chép đường dẫn", "Path copied";
    nothing_to_undo: "Không còn gì để hoàn tác", "Nothing to undo";
    nothing_to_paste: "Không có tệp nào để dán", "There are no files to paste";
    retry: "Thử lại", "Try again";
    empty_folder: "Thư mục này trống", "This folder is empty";
    empty_search: "Không tìm thấy gì", "Nothing found";
    loading: "Đang đọc…", "Reading…";
    no_access: "Không có quyền mở thư mục này", "You don't have access to this folder";
    not_found: "Không tìm thấy thư mục", "Folder not found";
    not_ready: "Ổ đĩa chưa sẵn sàng", "The drive is not ready";
    no_network: "Không kết nối được mạng", "Cannot reach the network";
    read_failed: "Không đọc được thư mục", "Cannot read the folder";
    bad_path: "Đường dẫn không hợp lệ", "That is not a valid path";
    open_failed: "Không mở được", "Could not open it";
    failed: "Không làm được", "That did not work";
    exists: "Đã có mục cùng tên", "Something with that name is already there";
    changed: "Đã thay đổi sau đó nên được giữ nguyên", "Changed since, so it was left alone";
    missing: "Không còn ở đó", "It is no longer there";
    no_recycle: "Không chuyển được vào Thùng rác", "It cannot go to the Recycle Bin";
    bad_name: "Tên không hợp lệ", "The name is not allowed";
    zip_failed: "Không nén hoặc giải nén được", "Compressing or extracting failed";
    zip_unsafe: "Tệp nén có đường dẫn không an toàn", "The archive holds an unsafe path";
    zipped: "Đã nén xong", "Compressed";
    unzipped: "Đã giải nén xong", "Extracted";
    busy: "Đang xử lý tệp — hãy đợi xong hoặc bấm hủy", "Files are being processed — wait or cancel first";
    job_copy: "Đang sao chép", "Copying";
    job_move: "Đang di chuyển", "Moving";
    job_delete: "Đang xóa", "Deleting";
    job_zip: "Đang nén", "Compressing";
    job_unzip: "Đang giải nén", "Extracting";
    pause: "Tạm dừng", "Pause";
    resume: "Tiếp tục", "Resume";
    cancel: "Hủy", "Cancel";
    more: "việc khác", "more";
    empty_name: "Hãy nhập tên", "Type a name";
    forbidden: "Tên không được chứa", "A name cannot contain";
    reserved: "Windows giữ tên này cho thiết bị", "Windows keeps this name for a device";
    trailing: "Tên không được kết thúc bằng dấu chấm hoặc khoảng trắng", "A name cannot end with a dot or a space";
    too_long: "Tên quá dài", "The name is too long";
}

pub fn w(lang: Lang) -> &'static Words {
    match lang {
        Lang::Vi => &VI,
        Lang::En => &EN,
    }
}

pub fn invalid(lang: Lang, why: Invalid) -> String {
    let w = w(lang);
    match why {
        Invalid::Empty => w.empty_name.into(),
        Invalid::Forbidden(c) => format!("{} \u{201c}{}\u{201d}", w.forbidden, c.escape_default()),
        Invalid::Reserved => w.reserved.into(),
        Invalid::TrailingDotOrSpace => w.trailing.into(),
        Invalid::TooLong => w.too_long.into(),
    }
}
