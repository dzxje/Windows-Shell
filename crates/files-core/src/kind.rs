//! What sort of thing an entry is, judged by its extension alone.
use crate::{entry::Entry, text::Lang};

/// The order here is the order of sorting by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Pdf,
    Word,
    Sheet,
    Slides,
    Text,
    Code,
    Archive,
    App,
    Font,
    DiskImage,
    Shortcut,
    Other,
}

impl Kind {
    /// From an extension without its dot, in any case.
    pub fn of_ext(ext: &str) -> Kind {
        match ext.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "ico" | "heic" | "heif" | "avif" | "psd" | "raw" | "cr2" | "nef" | "arw" | "dng" => Kind::Image,
            "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" | "mpg" | "mpeg" | "3gp" => Kind::Video,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "mid" | "midi" => Kind::Audio,
            "pdf" => Kind::Pdf,
            "doc" | "docx" | "docm" | "dot" | "dotx" | "odt" | "rtf" => Kind::Word,
            "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" => Kind::Sheet,
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" => Kind::Slides,
            "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "srt" => Kind::Text,
            "rs" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "kt" | "py" | "js" | "ts" | "jsx" | "tsx" | "go" | "rb" | "php" | "swift" | "lua" | "sql" | "sh" | "bat" | "cmd" | "ps1" | "html"
            | "htm" | "css" | "scss" | "json" | "xml" | "yaml" | "yml" | "toml" => Kind::Code,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" => Kind::Archive,
            "exe" | "msi" | "msix" | "appx" | "msixbundle" | "appxbundle" | "com" | "scr" => Kind::App,
            "ttf" | "otf" | "ttc" | "woff" | "woff2" | "fon" => Kind::Font,
            "iso" | "img" | "vhd" | "vhdx" | "dmg" => Kind::DiskImage,
            "lnk" | "url" => Kind::Shortcut,
            _ => Kind::Other,
        }
    }
    pub fn of(entry: &Entry) -> Kind {
        if entry.is_dir() {
            Kind::Folder
        } else {
            Kind::of_ext(&entry.ext())
        }
    }
    /// The name a person reads: "Ảnh PNG", "PDF document". The extension is only worn where it says something.
    pub fn name(self, ext: &str, lang: Lang) -> String {
        let ext = ext.to_uppercase();
        let (vi, en) = match self {
            Kind::Folder => ("Thư mục", "Folder"),
            Kind::Image => ("Ảnh", "image"),
            Kind::Video => ("Video", "video"),
            Kind::Audio => ("Âm thanh", "audio"),
            Kind::Pdf => ("Tài liệu PDF", "PDF document"),
            Kind::Word => ("Tài liệu Word", "Word document"),
            Kind::Sheet => ("Bảng tính", "spreadsheet"),
            Kind::Slides => ("Bản trình chiếu", "presentation"),
            Kind::Text => ("Tệp văn bản", "Text file"),
            Kind::Code => ("Mã nguồn", "source file"),
            Kind::Archive => ("Tệp nén", "archive"),
            Kind::App => ("Ứng dụng", "Application"),
            Kind::Font => ("Phông chữ", "font"),
            Kind::DiskImage => ("Ảnh đĩa", "disk image"),
            Kind::Shortcut => ("Lối tắt", "Shortcut"),
            Kind::Other => ("Tệp", "file"),
        };
        match self {
            Kind::Folder | Kind::Pdf | Kind::Word | Kind::Text | Kind::App | Kind::Shortcut => match lang {
                Lang::Vi => vi.to_string(),
                Lang::En => en.to_string(),
            },
            Kind::Other if ext.is_empty() => match lang {
                Lang::Vi => "Tệp".to_string(),
                Lang::En => "File".to_string(),
            },
            _ => match lang {
                Lang::Vi => format!("{vi} {ext}"),
                Lang::En => format!("{ext} {en}"),
            },
        }
    }
}

/// The readable kind of an entry.
pub fn describe(entry: &Entry, lang: Lang) -> String {
    Kind::of(entry).name(&entry.ext(), lang)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::Flags;

    fn entry(name: &str, dir: bool) -> Entry {
        Entry { name: name.into(), flags: Flags { dir, ..Flags::default() }, size: 0, modified: 0, created: 0 }
    }

    #[test]
    fn readable_names_in_both_languages() {
        assert_eq!(describe(&entry("a.PDF", false), Lang::Vi), "Tài liệu PDF");
        assert_eq!(describe(&entry("a.png", false), Lang::Vi), "Ảnh PNG");
        assert_eq!(describe(&entry("a.png", false), Lang::En), "PNG image");
        assert_eq!(describe(&entry("a.xyz", false), Lang::Vi), "Tệp XYZ");
        assert_eq!(describe(&entry("a.xyz", false), Lang::En), "XYZ file");
        assert_eq!(describe(&entry("photos.png", true), Lang::Vi), "Thư mục");
    }
    #[test]
    fn a_file_without_an_extension_is_just_a_file() {
        for name in ["README", ".gitignore", "a."] {
            assert_eq!(describe(&entry(name, false), Lang::Vi), "Tệp");
            assert_eq!(describe(&entry(name, false), Lang::En), "File");
        }
    }
}
