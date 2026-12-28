//! One thing in a folder, as it was when the folder was read.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Flags {
    pub dir: bool,
    pub hidden: bool,
    pub system: bool,
    pub readonly: bool,
    /// A link or junction to somewhere else.
    pub link: bool,
    /// Only in the cloud: opening it would download it, so nothing here may read it unasked.
    pub cloud: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name on the disk, always with its extension.
    pub name: String,
    pub flags: Flags,
    /// Bytes; 0 for a folder.
    pub size: u64,
    /// Seconds since 1970 in UTC.
    pub modified: i64,
    pub created: i64,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.flags.dir
    }
    /// The extension in lower case, without the dot. A folder has none, and neither has `.gitignore`.
    pub fn ext(&self) -> String {
        if self.flags.dir {
            return String::new();
        }
        match self.name.rfind('.') {
            Some(i) if i > 0 => self.name[i + 1..].to_lowercase(),
            _ => String::new(),
        }
    }
}
