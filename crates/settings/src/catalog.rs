//! Every setting there is: its page, its names, and other words people look for it with.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Overview,
    Taskbar,
    Files,
    Look,
    Sound,
    System,
    About,
}

impl Page {
    pub const ALL: [Page; 7] = [Page::Overview, Page::Taskbar, Page::Files, Page::Look, Page::Sound, Page::System, Page::About];

    /// The name on the command line.
    pub fn id(self) -> &'static str {
        match self {
            Page::Overview => "overview",
            Page::Taskbar => "taskbar",
            Page::Files => "files",
            Page::Look => "look",
            Page::Sound => "sound",
            Page::System => "system",
            Page::About => "about",
        }
    }
    pub fn from_id(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }
    /// Vietnamese and English.
    pub fn names(self) -> [&'static str; 2] {
        match self {
            Page::Overview => ["Tổng quan", "Overview"],
            Page::Taskbar => ["Thanh tác vụ", "Taskbar"],
            Page::Files => ["Tệp", "Files"],
            Page::Look => ["Giao diện", "Appearance"],
            Page::Sound => ["Âm thanh", "Sound"],
            Page::System => ["Hệ thống", "System"],
            Page::About => ["Giới thiệu", "About"],
        }
    }
    /// A glyph of the system icon font.
    pub fn icon(self) -> char {
        match self {
            Page::Overview => '\u{E80F}',
            Page::Taskbar => '\u{E90E}',
            Page::Files => '\u{E8B7}',
            Page::Look => '\u{E790}',
            Page::Sound => '\u{E767}',
            Page::System => '\u{E770}',
            Page::About => '\u{E946}',
        }
    }
}

/// A setting of our own pages.
pub struct Entry {
    pub key: &'static str,
    pub page: Page,
    pub names: [&'static str; 2],
    /// More words to find it by, in both languages.
    pub words: &'static str,
}

const fn e(key: &'static str, page: Page, vi: &'static str, en: &'static str, words: &'static str) -> Entry {
    Entry { key, page, names: [vi, en], words }
}

pub const ENTRIES: &[Entry] = &[
    e("overview.device", Page::Overview, "Tên thiết bị", "Device name", "máy tính computer"),
    e("overview.windows", Page::Overview, "Phiên bản Windows", "Windows version", "build"),
    e("overview.processor", Page::Overview, "Bộ xử lý", "Processor", "cpu chip"),
    e("overview.memory", Page::Overview, "Bộ nhớ", "Memory", "ram"),
    e("overview.disk", Page::Overview, "Ổ đĩa hệ thống", "System drive", "dung lượng còn trống disk free space storage"),
    e("overview.shell", Page::Overview, "Thanh tác vụ và Start", "Taskbar and Start", "thanh tác vụ taskbar trạng thái status smooth"),
    e("overview.files", Page::Overview, "Trình quản lý tệp Tệp", "Files, the file manager", "explorer mặc định default"),
    e("overview.tasks", Page::Overview, "Trình quản lý Tác vụ", "Task Manager", "tiến trình processes"),
    e("taskbar.running", Page::Taskbar, "Trạng thái", "Status", "đang chạy running thanh tác vụ taskbar bật tắt khởi động start quit thoát"),
    e("taskbar.settings", Page::Taskbar, "Cài đặt của thanh tác vụ", "Taskbar settings", "thanh tác vụ taskbar menu start đảo islands"),
    e("taskbar.autostart", Page::Taskbar, "Khởi động cùng Windows", "Start with Windows", "autostart startup tự chạy"),
    e("files.default", Page::Files, "Mở thư mục bằng Tệp", "Open folders with Files", "mặc định default explorer"),
    e("files.win-e", Page::Files, "Win+E mở Tệp", "Win+E opens Files", "phím tắt mặc định default explorer keys"),
    e("files.instead", Page::Files, "Dùng Windows Shell thay Explorer", "Windows Shell in place of Explorer", "shell màn hình nền desktop nhẹ ram thử nghiệm experimental"),
    e("files.explorer", Page::Files, "Trở lại Explorer", "Back to Explorer", "shell màn hình nền desktop khôi phục"),
    e("files.restore", Page::Files, "Khôi phục cách mở thư mục", "Restore how folders open", "undo hoàn tác explorer"),
    e("files.view", Page::Files, "Kiểu hiển thị tệp", "File view", "danh sách lưới list grid"),
    e("files.details", Page::Files, "Khung chi tiết", "Details pane", "thông tin xem trước preview"),
    e("files.hidden", Page::Files, "Tệp ẩn", "Hidden files", "hiện show"),
    e("look.apps", Page::Look, "Chế độ tối cho ứng dụng", "Dark mode for apps", "màu colours sáng tối light theme nền"),
    e("look.system", Page::Look, "Chế độ tối cho Windows", "Dark mode for Windows", "màu colours sáng tối light theme thanh tác vụ"),
    e("look.transparency", Page::Look, "Hiệu ứng trong suốt", "Transparency effects", "mờ kính glass acrylic"),
    e("look.buttons", Page::Look, "Nút tròn kiểu Mac cho mọi cửa sổ", "Round buttons, as on a Mac, for every window", "macbook thu nhỏ phóng to đóng minimise maximise close"),
    e("look.skip", Page::Look, "Chương trình giữ nút gốc", "Programs that keep their own buttons", "bỏ qua ngoại lệ mac skip exceptions"),
    e("sound.volume", Page::Sound, "Âm lượng", "Volume", "loa speaker to nhỏ"),
    e("sound.mute", Page::Sound, "Tắt tiếng", "Mute", "im lặng silent"),
    e("sound.device", Page::Sound, "Thiết bị phát", "Output device", "loa tai nghe speaker headphones"),
    e("about.version", Page::About, "Phiên bản", "Version", "cập nhật"),
    e("about.licence", Page::About, "Giấy phép", "Licence", "license gpl bản quyền"),
    e("about.credit", Page::About, "Ghi công", "Credits", "tác giả fursonek smooth"),
    e("about.source", Page::About, "Mã nguồn", "Source code", "github dzxje liên kết link"),
    e("about.restore", Page::About, "Khôi phục Windows như cũ", "Put Windows back as it was", "hoàn tác undo explorer"),
    e("about.uninstall", Page::About, "Gỡ cài đặt", "Uninstall", "xóa remove gỡ bỏ"),
    e("about.language", Page::About, "Ngôn ngữ", "Language", "tiếng việt english tự động automatic"),
];

/// A page of the Settings of Windows. The addresses are those of Microsoft's list "Launch Windows Settings".
pub struct Link {
    pub uri: &'static str,
    pub group: usize,
    pub names: [&'static str; 2],
    pub words: &'static str,
}

pub const GROUPS: [[&str; 2]; 8] = [
    ["Màn hình và âm thanh", "Display and sound"],
    ["Máy tính", "Computer"],
    ["Mạng và thiết bị", "Network and devices"],
    ["Cá nhân hóa", "Personalisation"],
    ["Ứng dụng", "Apps"],
    ["Tài khoản, giờ và cập nhật", "Accounts, time and updates"],
    ["Quyền riêng tư", "Privacy"],
    ["Trợ năng", "Accessibility"],
];

const fn l(group: usize, uri: &'static str, vi: &'static str, en: &'static str, words: &'static str) -> Link {
    Link { uri, group, names: [vi, en], words }
}

pub const LINKS: &[Link] = &[
    l(0, "ms-settings:display", "Màn hình", "Display", "độ phân giải tỉ lệ resolution scale độ sáng brightness"),
    l(0, "ms-settings:nightlight", "Ánh sáng ban đêm", "Night light", "mắt ấm"),
    l(0, "ms-settings:sound", "Âm thanh của Windows", "Windows sound settings", "loa micro speaker microphone"),
    l(0, "ms-settings:notifications", "Thông báo", "Notifications", "không làm phiền do not disturb"),
    l(1, "ms-settings:powersleep", "Nguồn và ngủ", "Power and sleep", "pin battery màn hình tắt"),
    l(1, "ms-settings:batterysaver", "Pin", "Battery", "tiết kiệm saver"),
    l(1, "ms-settings:storagesense", "Bộ lưu trữ", "Storage", "ổ đĩa dung lượng dọn disk"),
    l(1, "ms-settings:multitasking", "Đa nhiệm", "Multitasking", "snap ghép cửa sổ"),
    l(1, "ms-settings:about", "Giới thiệu về máy", "About this PC", "cấu hình specs tên máy"),
    l(2, "ms-settings:network-status", "Mạng", "Network", "internet ethernet"),
    l(2, "ms-settings:network-wifi", "Wi-Fi", "Wi-Fi", "mạng không dây wireless"),
    l(2, "ms-settings:network-vpn", "VPN", "VPN", "mạng riêng"),
    l(2, "ms-settings:bluetooth", "Bluetooth", "Bluetooth", "ghép đôi pair thiết bị"),
    l(2, "ms-settings:printers", "Máy in và máy quét", "Printers and scanners", "in print"),
    l(2, "ms-settings:mousetouchpad", "Chuột", "Mouse", "con trỏ pointer"),
    l(2, "ms-settings:devices-touchpad", "Bàn di chuột", "Touchpad", "cử chỉ gesture"),
    l(3, "ms-settings:personalization-colors", "Màu sắc", "Colours", "màu nhấn accent theme"),
    l(3, "ms-settings:personalization-background", "Hình nền", "Background", "wallpaper ảnh nền"),
    l(3, "ms-settings:lockscreen", "Màn hình khóa", "Lock screen", ""),
    l(3, "ms-settings:themes", "Chủ đề", "Themes", ""),
    l(3, "ms-settings:fonts", "Phông chữ", "Fonts", "font"),
    l(4, "ms-settings:appsfeatures", "Ứng dụng đã cài", "Installed apps", "gỡ uninstall chương trình programs"),
    l(4, "ms-settings:defaultapps", "Ứng dụng mặc định", "Default apps", "trình duyệt browser mở bằng"),
    l(4, "ms-settings:startupapps", "Ứng dụng khởi động", "Startup apps", "autostart tự chạy"),
    l(5, "ms-settings:yourinfo", "Tài khoản", "Accounts", "thông tin của bạn your info"),
    l(5, "ms-settings:signinoptions", "Tùy chọn đăng nhập", "Sign-in options", "mật khẩu password pin hello vân tay"),
    l(5, "ms-settings:dateandtime", "Ngày và giờ", "Date and time", "múi giờ time zone đồng hồ clock"),
    l(5, "ms-settings:regionlanguage", "Ngôn ngữ và vùng", "Language and region", "bàn phím keyboard tiếng việt"),
    l(5, "ms-settings:windowsupdate", "Cập nhật Windows", "Windows Update", "bản vá"),
    l(6, "ms-settings:privacy-microphone", "Quyền dùng micro", "Microphone privacy", "microphone ghi âm"),
    l(6, "ms-settings:privacy-webcam", "Quyền dùng camera", "Camera privacy", "webcam máy ảnh"),
    l(6, "ms-settings:privacy-location", "Vị trí", "Location privacy", "định vị gps"),
    l(7, "ms-settings:easeofaccess-display", "Cỡ chữ và trợ năng hiển thị", "Accessibility: text size and display", "accessibility chữ to"),
    l(7, "ms-settings:easeofaccess-mousepointer", "Con trỏ chuột dễ thấy", "Accessibility: mouse pointer", "accessibility pointer"),
    l(7, "ms-settings:easeofaccess-magnifier", "Kính lúp", "Magnifier", "accessibility phóng to zoom"),
    l(7, "ms-settings:easeofaccess-narrator", "Trình tường thuật", "Narrator", "accessibility đọc màn hình screen reader"),
];

pub fn entry(key: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_addresses_are_single_and_well_formed() {
        for (i, e) in ENTRIES.iter().enumerate() {
            assert!(!ENTRIES[..i].iter().any(|o| o.key == e.key), "{}", e.key);
            assert!(e.key.starts_with(e.page.id()), "{}", e.key);
        }
        for (i, l) in LINKS.iter().enumerate() {
            assert!(!LINKS[..i].iter().any(|o| o.uri == l.uri), "{}", l.uri);
            assert!(l.uri.strip_prefix("ms-settings:").is_some_and(|p| p.chars().all(|c| c.is_ascii_lowercase() || c == '-')), "{}", l.uri);
            assert!(l.group < GROUPS.len());
        }
        for p in Page::ALL {
            assert_eq!(Page::from_id(p.id()), Some(p));
        }
    }
}
