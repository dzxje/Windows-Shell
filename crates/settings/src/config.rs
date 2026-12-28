//! The file in which Tệp keeps its choices, `config.txt`: `key=value` lines. Read as Tệp reads it, and changed one line
//! at a time, so that lines this program does not know stay as they are.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilesConfig {
    pub english: bool,
    pub grid: bool,
    pub details: bool,
    pub hidden: bool,
}

impl Default for FilesConfig {
    fn default() -> Self {
        FilesConfig { english: false, grid: false, details: true, hidden: false }
    }
}

impl FilesConfig {
    pub fn parse(text: &str) -> FilesConfig {
        let mut c = FilesConfig::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match (k.trim(), v.trim()) {
                ("lang", "en") => c.english = true,
                ("lang", "vi") => c.english = false,
                ("view", "grid") => c.grid = true,
                ("view", "list") => c.grid = false,
                ("details", v) => c.details = v != "0",
                ("hidden", v) => c.hidden = v == "1",
                _ => {}
            }
        }
        c
    }
}

/// One choice to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    English(bool),
    Grid(bool),
    Details(bool),
    Hidden(bool),
}

impl Change {
    fn line(self) -> (&'static str, &'static str) {
        let flag = |on| if on { "1" } else { "0" };
        match self {
            Change::English(on) => ("lang", if on { "en" } else { "vi" }),
            Change::Grid(on) => ("view", if on { "grid" } else { "list" }),
            Change::Details(on) => ("details", flag(on)),
            Change::Hidden(on) => ("hidden", flag(on)),
        }
    }
    /// Whether the file says what was wanted.
    pub fn holds(self, c: FilesConfig) -> bool {
        match self {
            Change::English(v) => c.english == v,
            Change::Grid(v) => c.grid == v,
            Change::Details(v) => c.details == v,
            Change::Hidden(v) => c.hidden == v,
        }
    }
    /// The text with this choice in it. Every line of that key is replaced, since the last one counts.
    pub fn apply(self, text: &str) -> String {
        let (key, value) = self.line();
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut found = false;
        let mut lines: Vec<String> = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(|l| match l.split_once('=') {
                Some((k, _)) if k.trim() == key => {
                    found = true;
                    format!("{key}={value}")
                }
                _ => l.to_string(),
            })
            .collect();
        if !found {
            lines.push(format!("{key}={value}"));
        }
        lines.join(newline) + newline
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_lines_stay() {
        let text = "lang=vi\nfuture=7\n# a note\nview=list\n";
        let new = Change::Grid(true).apply(text);
        assert_eq!(new, "lang=vi\nfuture=7\n# a note\nview=grid\n");
        assert!(Change::Grid(true).holds(FilesConfig::parse(&new)));
    }
    #[test]
    fn a_missing_key_is_added_and_every_copy_of_one_is_changed() {
        assert_eq!(Change::Hidden(true).apply(""), "hidden=1\n");
        assert_eq!(Change::Details(false).apply("x=1"), "x=1\ndetails=0\n");
        assert_eq!(Change::English(true).apply("lang=vi\r\n lang = vi \r\n"), "lang=en\r\nlang=en\r\n");
        assert_eq!(Change::English(true).apply("\u{feff}lang=vi\n"), "lang=en\n");
    }
    #[test]
    fn read_as_the_file_manager_reads_it() {
        assert_eq!(FilesConfig::parse("nonsense\nview=42"), FilesConfig::default());
        assert_eq!(FilesConfig::parse("lang=en\nview=grid\ndetails=0\nhidden=1\n"), FilesConfig { english: true, grid: true, details: false, hidden: true });
    }
}
