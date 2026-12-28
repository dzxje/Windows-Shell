//! Copying, moving, renaming and deleting, all through Windows' own engine, each job on a thread of its own, and what
//! is needed to take each back.
use super::read::read;
use super::util::{hwnd, take, wide, worker, Com};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    Copy {
        from: Vec<String>,
        to: String,
    },
    Move {
        from: Vec<String>,
        to: String,
    },
    /// To the Recycle Bin. For deleting for good there is [`delete_forever`].
    Recycle(Vec<String>),
    Rename {
        item: String,
        name: String,
    },
    NewFolder {
        parent: String,
        name: String,
    },
    Undo(Done),
}

/// Something as it was when a job left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp(u64);

/// An item in the Recycle Bin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binned {
    pub at: String,
    pub was: String,
}

/// What a job did, as far as it can be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// Where each item is now, and where it was. Renaming is this too.
    Moved(Vec<(String, String)>),
    /// What appeared: copies, new folders, things restored.
    Made(Vec<(String, Stamp)>),
    Recycled(Vec<Binned>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Something is already there, and nothing is ever written over unasked.
    Exists,
    /// Changed since the job made it, so it is left alone.
    Changed,
    Missing,
    /// It cannot go to the Recycle Bin.
    NoRecycle,
    BadName,
    /// The `HRESULT` from Windows.
    Windows(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: String,
    pub why: Why,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// For the undo list; none if nothing can be taken back.
    pub done: Option<Done>,
    /// The paths of what was created, under the names Windows gave.
    pub made: Vec<String>,
    pub failed: Vec<Failure>,
    /// Cancelled, or given up in one of Windows' dialogs.
    pub aborted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// In units of work that only mean something against each other.
    Progress {
        done: u32,
        total: u32,
    },
    Failed(Failure),
    /// The last one.
    Finished(Report),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct How {
    /// The window Windows' dialogs belong to.
    pub owner: isize,
    /// Never ask anything: what would need an answer is reported and left alone.
    pub silent: bool,
}

/// Pausing and cancelling a job. Both take effect between items and at progress reports.
#[derive(Clone, Default)]
pub struct Control(Arc<(Mutex<(bool, bool)>, Condvar)>);
impl Control {
    fn state(&self) -> MutexGuard<'_, (bool, bool)> {
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn pause(&self) {
        self.state().0 = true;
    }
    pub fn resume(&self) {
        self.state().0 = false;
        self.0 .1.notify_all();
    }
    pub fn cancel(&self) {
        self.state().1 = true;
        self.0 .1.notify_all();
    }
    pub fn cancelled(&self) -> bool {
        self.state().1
    }
    /// Wait while paused; an error once cancelled, which stops the engine.
    fn gate(&self) -> Result<()> {
        loop {
            let s = self.state();
            if s.1 {
                return Err(COPYENGINE_E_USER_CANCELLED.into());
            }
            if !s.0 {
                return Ok(());
            }
            drop(self.0 .1.wait_timeout(s, Duration::from_millis(50)));
            // An apartment has to keep answering while it waits.
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
        }
    }
}

enum Task {
    Work(Work),
    Forever(Vec<String>),
}

fn spawn(task: Task, how: How, control: Control, tell: impl FnMut(Event) + Send + 'static) -> std::io::Result<()> {
    worker("file job", Com::Apartment, move || {
        let tell: Tell = Arc::new(Mutex::new(Box::new(tell)));
        let report = run(task, how, control, &tell);
        say(&tell, Event::Finished(report));
    })
    .map(drop)
}

/// Starts a job. `tell` is called on the job's thread and should only pass the news on.
pub fn start(work: Work, how: How, control: Control, tell: impl FnMut(Event) + Send + 'static) -> std::io::Result<()> {
    spawn(Task::Work(work), how, control, tell)
}

/// Deletes for good, past the Recycle Bin. There is no undo. Unless `how` is silent Windows asks first.
pub fn delete_forever(items: Vec<String>, how: How, control: Control, tell: impl FnMut(Event) + Send + 'static) -> std::io::Result<()> {
    spawn(Task::Forever(items), how, control, tell)
}

type Tell = Arc<Mutex<Box<dyn FnMut(Event) + Send>>>;
fn say(tell: &Tell, e: Event) {
    (tell.lock().unwrap_or_else(PoisonError::into_inner))(e);
}

/// Whether anything is at a path; what cannot be looked at counts as there.
fn there(path: &str) -> bool {
    !matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}
fn name_of(path: &str) -> String {
    Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()
}
fn parent_of(path: &str) -> String {
    Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}
fn join(dir: &str, name: &str) -> String {
    Path::new(dir).join(name).to_string_lossy().into_owned()
}
fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\').to_lowercase() == b.trim_end_matches('\\').to_lowercase()
}
fn good_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
}

/// Size and time of a file, or of everything in a folder. Links are not followed. None if it cannot be told.
pub fn stamp(path: &str) -> Option<Stamp> {
    fn walk(p: &Path, h: &mut DefaultHasher) -> std::io::Result<()> {
        use std::os::windows::fs::MetadataExt;
        let m = std::fs::symlink_metadata(p)?;
        m.is_dir().hash(h);
        if !m.is_dir() {
            (m.file_size(), m.last_write_time()).hash(h);
            return Ok(());
        }
        let mut names = std::fs::read_dir(p)?.map(|e| e.map(|e| e.file_name())).collect::<std::io::Result<Vec<_>>>()?;
        names.sort();
        names.len().hash(h);
        for n in names {
            n.hash(h);
            walk(&p.join(n), h)?;
        }
        Ok(())
    }
    let mut h = DefaultHasher::new();
    walk(Path::new(path), &mut h).ok()?;
    Some(Stamp(h.finish()))
}

/// The names in a folder before the job, in small letters.
fn names_in(dir: &str) -> Option<HashSet<String>> {
    let mut all = HashSet::new();
    read(dir, &AtomicBool::new(false), |b| all.extend(b.into_iter().map(|e| e.name.to_lowercase()))).ok()?;
    Some(all)
}

fn item(path: &str) -> Result<IShellItem> {
    let path = wide(path.replace('/', "\\"));
    unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None) }
}
fn path_of(i: &IShellItem) -> Option<String> {
    unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.ok().map(take)
}

/// What a queued item is expected to do, found again by its path in the engine's reports.
struct Expect {
    was: String,
    /// The names that were already where the result goes; none if that could not be told, and then nothing is remembered.
    before: Option<Arc<HashSet<String>>>,
}

#[derive(Default)]
struct Record {
    /// By the source's path in small letters; for a new folder, by the folder it goes in.
    expect: HashMap<String, Expect>,
    moved: Vec<(String, String)>,
    made: Vec<String>,
    /// Of those made, the ones that are new, which undo may remove.
    new: Vec<String>,
    binned: Vec<Binned>,
    failed: Vec<Failure>,
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    record: Arc<Mutex<Record>>,
    control: Control,
    tell: Tell,
    /// Deleting may only mean the Recycle Bin, and nobody can be asked.
    must_recycle: bool,
}
impl Sink {
    fn record(&self) -> MutexGuard<'_, Record> {
        self.record.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn fail(&self, path: String, why: Why) {
        let f = Failure { path, why };
        self.record().failed.push(f.clone());
        say(&self.tell, Event::Failed(f));
    }
    /// The item that was made, if the step went well and it is one that was asked for.
    fn finished(&self, source: Ref<IShellItem>, result: HRESULT, made: Ref<IShellItem>) -> Option<(Expect, Option<String>)> {
        let path = source.as_ref().and_then(path_of)?;
        let expected = {
            let r = self.record();
            r.expect.get(&path.to_lowercase()).map(|e| Expect { was: e.was.clone(), before: e.before.clone() })
        };
        if result.is_err() {
            if !self.control.cancelled() {
                self.fail(path, Why::Windows(result.0));
            }
            return None;
        }
        Some((expected?, made.as_ref().and_then(path_of)))
    }
    fn appeared(&self, e: &Expect, at: &str) -> bool {
        let new = e.before.as_ref().is_some_and(|b| !b.contains(&name_of(at).to_lowercase()));
        let mut r = self.record();
        if r.made.iter().any(|m| same(m, at)) {
            // Two arrived under one name, so the later one replaced the earlier: neither can be taken back.
            r.moved.retain(|m| !same(&m.0, at));
            r.new.retain(|n| !same(n, at));
            return false;
        }
        r.made.push(at.into());
        new
    }
}
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.control.gate()
    }
    fn PostRenameItem(&self, _: u32, source: Ref<IShellItem>, _: &PCWSTR, result: HRESULT, made: Ref<IShellItem>) -> Result<()> {
        if let Some((e, Some(at))) = self.finished(source, result, made) {
            // Only a change of case finds its own name there.
            let new = self.appeared(&e, &at);
            if new || same(&at, &e.was) {
                self.record().moved.push((at, e.was));
            }
        }
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.control.gate()
    }
    fn PostMoveItem(&self, _: u32, source: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, result: HRESULT, made: Ref<IShellItem>) -> Result<()> {
        if let Some((e, Some(at))) = self.finished(source, result, made) {
            // Merged into or put over something that was there, it cannot be taken back.
            if self.appeared(&e, &at) {
                self.record().moved.push((at, e.was));
            }
        }
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.control.gate()
    }
    fn PostCopyItem(&self, _: u32, source: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, result: HRESULT, made: Ref<IShellItem>) -> Result<()> {
        if let Some((e, Some(at))) = self.finished(source, result, made) {
            if self.appeared(&e, &at) {
                self.record().new.push(at);
            }
        }
        Ok(())
    }
    fn PreDeleteItem(&self, flags: u32, source: Ref<IShellItem>) -> Result<()> {
        self.control.gate()?;
        if self.must_recycle && flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.fail(source.as_ref().and_then(path_of).unwrap_or_default(), Why::NoRecycle);
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, source: Ref<IShellItem>, result: HRESULT, made: Ref<IShellItem>) -> Result<()> {
        // Something made is the item in the Recycle Bin; nothing means it is gone for good.
        if let Some((e, Some(at))) = self.finished(source, result, made) {
            self.record().binned.push(Binned { at, was: e.was });
        }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.control.gate()
    }
    fn PostNewItem(&self, _: u32, parent: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, result: HRESULT, made: Ref<IShellItem>) -> Result<()> {
        if let Some((e, Some(at))) = self.finished(parent, result, made) {
            if self.appeared(&e, &at) {
                self.record().new.push(at);
            }
        }
        Ok(())
    }
    fn UpdateProgress(&self, total: u32, done: u32) -> Result<()> {
        say(&self.tell, Event::Progress { done, total });
        self.control.gate()
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// One step for the engine.
enum Step {
    Copy(String, String),
    Move { from: String, to: String, name: Option<String> },
    Rename(String, String),
    Recycle(String),
    Delete(String),
    Folder(String, String),
}

/// The steps of a job, what has to be refused beforehand, and the flags.
fn plan(task: Task, silent: bool) -> (Vec<Step>, Vec<Failure>, FILEOPERATION_FLAGS) {
    let mut steps = vec![];
    let mut refused = vec![];
    let mut refuse = |path: &str, why| refused.push(Failure { path: path.into(), why });
    // Asking nothing means saying yes to all; a name that turns up late is then numbered, never written over.
    let quiet = if silent { FOF_NO_UI | FOF_RENAMEONCOLLISION } else { FILEOPERATION_FLAGS(0) };
    let bin = FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING;
    let mut flags = quiet | FOF_NOCONFIRMMKDIR;
    match task {
        Task::Forever(items) => {
            steps.extend(items.into_iter().map(Step::Delete));
            if silent {
                flags = FOF_NO_UI;
            }
        }
        Task::Work(Work::Copy { from, to }) => {
            flags |= FOF_ALLOWUNDO;
            // Copying where it already is makes a numbered copy.
            if !from.is_empty() && from.iter().all(|f| same(&parent_of(f), &to)) {
                flags |= FOF_RENAMEONCOLLISION;
            }
            for f in from {
                if silent && !same(&parent_of(&f), &to) && there(&join(&to, &name_of(&f))) {
                    refuse(&f, Why::Exists);
                } else {
                    steps.push(Step::Copy(f, to.clone()));
                }
            }
        }
        Task::Work(Work::Move { from, to }) => {
            flags |= FOF_ALLOWUNDO;
            for f in from {
                if same(&parent_of(&f), &to) {
                    continue;
                }
                if silent && there(&join(&to, &name_of(&f))) {
                    refuse(&f, Why::Exists);
                } else {
                    steps.push(Step::Move { from: f, to: to.clone(), name: None });
                }
            }
        }
        Task::Work(Work::Recycle(items)) => {
            flags |= bin;
            steps.extend(items.into_iter().map(Step::Recycle));
        }
        Task::Work(Work::Rename { item, name }) => {
            flags |= FOF_ALLOWUNDO;
            let to = join(&parent_of(&item), &name);
            if same(&item, &to) {
                flags &= !FOF_RENAMEONCOLLISION;
            }
            if !good_name(&name) {
                refuse(&item, Why::BadName);
            } else if silent && !same(&item, &to) && there(&to) {
                refuse(&to, Why::Exists);
            } else {
                steps.push(Step::Rename(item, name));
            }
        }
        Task::Work(Work::NewFolder { parent, name }) => {
            flags |= FOF_ALLOWUNDO | FOF_RENAMEONCOLLISION;
            let to = join(&parent, &name);
            if !good_name(&name) {
                refuse(&to, Why::BadName);
            } else if silent && there(&to) {
                refuse(&to, Why::Exists);
            } else {
                steps.push(Step::Folder(parent, name));
            }
        }
        Task::Work(Work::Undo(done)) => match done {
            Done::Moved(pairs) => {
                flags |= FOF_ALLOWUNDO | FOF_RENAMEONCOLLISION;
                for (now, was) in pairs {
                    let case_only = same(&now, &was);
                    if case_only {
                        flags &= !FOF_RENAMEONCOLLISION;
                    }
                    if !there(&now) {
                        refuse(&now, Why::Missing);
                    } else if !case_only && there(&was) {
                        refuse(&was, Why::Exists);
                    } else if same(&parent_of(&now), &parent_of(&was)) {
                        steps.push(Step::Rename(now, name_of(&was)));
                    } else {
                        steps.push(Step::Move { from: now, to: parent_of(&was), name: Some(name_of(&was)) });
                    }
                }
            }
            Done::Made(made) => {
                flags |= bin;
                for (path, then) in made {
                    match stamp(&path) {
                        Some(now) if now == then => steps.push(Step::Recycle(path)),
                        None if !there(&path) => refuse(&path, Why::Missing),
                        _ => refuse(&path, Why::Changed),
                    }
                }
            }
            Done::Recycled(items) => {
                flags |= FOF_RENAMEONCOLLISION;
                for b in items {
                    if !there(&b.at) {
                        refuse(&b.was, Why::Missing);
                    } else if there(&b.was) {
                        refuse(&b.was, Why::Exists);
                    } else {
                        steps.push(Step::Move { to: parent_of(&b.was), name: Some(name_of(&b.was)), from: b.at });
                    }
                }
            }
        },
    }
    (steps, refused, flags)
}

/// Hand one step to the engine and note what to expect of it.
fn queue(op: &IFileOperation, step: &Step, record: &mut Record, folders: &mut HashMap<String, Option<Arc<HashSet<String>>>>) -> Result<()> {
    let mut before = |dir: &str| folders.entry(dir.to_lowercase()).or_insert_with(|| names_in(dir).map(Arc::new)).clone();
    let mut expect = |source: &IShellItem, before| {
        if let Some(path) = path_of(source) {
            record.expect.insert(path.to_lowercase(), Expect { was: path, before });
        }
    };
    unsafe {
        match step {
            Step::Copy(from, to) => {
                let (source, dest) = (item(from)?, item(to)?);
                expect(&source, before(to));
                op.CopyItem(&source, &dest, PCWSTR::null(), None)
            }
            Step::Move { from, to, name } => {
                let (source, dest) = (item(from)?, item(to)?);
                expect(&source, before(to));
                match name {
                    Some(n) => op.MoveItem(&source, &dest, PCWSTR(wide(n).as_ptr()), None),
                    None => op.MoveItem(&source, &dest, PCWSTR::null(), None),
                }
            }
            Step::Rename(from, name) => {
                let source = item(from)?;
                expect(&source, before(&parent_of(from)));
                op.RenameItem(&source, PCWSTR(wide(name).as_ptr()), None)
            }
            Step::Recycle(path) | Step::Delete(path) => {
                let source = item(path)?;
                expect(&source, None);
                op.DeleteItem(&source, None)
            }
            Step::Folder(parent, name) => {
                let dest = item(parent)?;
                expect(&dest, before(parent));
                op.NewItem(&dest, FILE_ATTRIBUTE_DIRECTORY.0, PCWSTR(wide(name).as_ptr()), PCWSTR::null(), None)
            }
        }
    }
}

fn run(task: Task, how: How, control: Control, tell: &Tell) -> Report {
    #[derive(PartialEq)]
    enum Kind {
        Other,
        Recycle,
        /// Restoring: what arrives is remembered as made, so that taking it back recycles it.
        Restore,
    }
    let kind = match &task {
        Task::Work(Work::Recycle(_) | Work::Undo(Done::Made(_))) => Kind::Recycle,
        Task::Work(Work::Undo(Done::Recycled(_))) => Kind::Restore,
        _ => Kind::Other,
    };
    let (steps, refused, mut flags) = plan(task, how.silent);
    // The window shows the progress itself. Windows still asks what to do about names that are taken.
    flags |= FOF_SILENT;
    refused.iter().for_each(|f| say(tell, Event::Failed(f.clone())));
    let record = Arc::new(Mutex::new(Record { failed: refused, ..Default::default() }));
    let lock = || record.lock().unwrap_or_else(PoisonError::into_inner);
    let mut aborted = control.cancelled();
    if !steps.is_empty() && !aborted {
        let sink: IFileOperationProgressSink = Sink { record: record.clone(), control: control.clone(), tell: tell.clone(), must_recycle: how.silent && kind == Kind::Recycle }.into();
        let done = (|| -> Result<bool> {
            unsafe {
                let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                op.SetOperationFlags(flags)?;
                if how.owner != 0 {
                    op.SetOwnerWindow(hwnd(how.owner))?;
                }
                let cookie = op.Advise(&sink)?;
                let mut folders = HashMap::new();
                let mut queued = 0;
                for step in &steps {
                    let result = queue(&op, step, &mut lock(), &mut folders);
                    match result {
                        Ok(()) => queued += 1,
                        Err(e) => {
                            let path = match step {
                                Step::Copy(p, _) | Step::Move { from: p, .. } | Step::Rename(p, _) | Step::Recycle(p) | Step::Delete(p) | Step::Folder(p, _) => p.clone(),
                            };
                            let why = if there(&path) { Why::Windows(e.code().0) } else { Why::Missing };
                            let f = Failure { path, why };
                            lock().failed.push(f.clone());
                            say(tell, Event::Failed(f));
                        }
                    }
                }
                let mut aborted = false;
                if queued > 0 {
                    let performed = op.PerformOperations();
                    aborted = op.GetAnyOperationsAborted()?.as_bool();
                    if let Err(e) = performed {
                        aborted = true;
                        if !control.cancelled() && lock().failed.is_empty() {
                            lock().failed.push(Failure { path: String::new(), why: Why::Windows(e.code().0) });
                        }
                    }
                }
                let _ = op.Unadvise(cookie);
                Ok(aborted)
            }
        })();
        match done {
            Ok(a) => aborted = a || control.cancelled(),
            Err(e) => {
                let f = Failure { path: String::new(), why: Why::Windows(e.code().0) };
                lock().failed.push(f.clone());
                say(tell, Event::Failed(f));
            }
        }
    }
    let r = std::mem::take(&mut *lock());
    let stamped = |paths: Vec<String>| paths.into_iter().filter_map(|p| stamp(&p).map(|s| (p, s))).collect::<Vec<_>>();
    let done = if !r.binned.is_empty() {
        Some(Done::Recycled(r.binned))
    } else if kind == Kind::Restore {
        Some(Done::Made(stamped(r.moved.into_iter().map(|m| m.0).collect()))).filter(|d| *d != Done::Made(vec![]))
    } else if !r.moved.is_empty() {
        Some(Done::Moved(r.moved))
    } else {
        Some(Done::Made(stamped(r.new))).filter(|d| *d != Done::Made(vec![]))
    };
    Report { done, made: r.made, failed: r.failed, aborted }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::Temp;
    use std::sync::mpsc::{channel, Receiver};

    const PATIENCE: Duration = Duration::from_secs(60);
    const QUIET: How = How { owner: 0, silent: true };

    fn finish(rx: &Receiver<Event>) -> Report {
        loop {
            if let Event::Finished(r) = rx.recv_timeout(PATIENCE).expect("the job ends") {
                return r;
            }
        }
    }
    fn begin(work: Work, control: Control) -> Receiver<Event> {
        let (tx, rx) = channel();
        start(work, QUIET, control, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        rx
    }
    fn job(work: Work) -> Report {
        finish(&begin(work, Control::default()))
    }
    fn well(work: Work) -> Report {
        let r = job(work);
        assert_eq!((&r.failed[..], r.aborted), (&[][..], false), "{r:?}");
        r
    }
    fn undo(r: &Report) -> Report {
        well(Work::Undo(r.done.clone().expect("can be taken back")))
    }
    fn refused(r: &Report) -> Vec<Why> {
        let done = r.done.clone().expect("can be taken back");
        job(Work::Undo(done)).failed.into_iter().map(|f| f.why).collect()
    }
    fn says(path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn folder(t: &Temp, name: &str) -> String {
        std::fs::create_dir(t.0.join(name)).unwrap();
        t.path(name)
    }

    #[test]
    fn a_copy_is_taken_back_only_if_unchanged() {
        let t = Temp::new("copy");
        let (a, tree, to) = (t.file("a.txt", "one"), folder(&t, "tree"), folder(&t, "to"));
        t.file(r"tree\deep\x", "x");
        let r = well(Work::Copy { from: vec![a.clone(), tree], to });
        assert_eq!(r.made.len(), 2);
        assert_eq!((says(&t.path(r"to\a.txt")).as_deref(), says(&t.path(r"to\tree\deep\x")).as_deref()), (Some("one"), Some("x")));
        // Something added deep inside the folder keeps all of it.
        t.file(r"to\tree\deep\new", "mine");
        let back = job(Work::Undo(r.done.unwrap()));
        assert_eq!(back.failed.iter().map(|f| f.why).collect::<Vec<_>>(), [Why::Changed]);
        assert!(!Path::new(&t.path(r"to\a.txt")).exists() && says(&t.path(r"to\tree\deep\new")).is_some());
        assert_eq!(says(&a).as_deref(), Some("one"));
        // Bring the recycled copy back, which also leaves the bin as it was.
        undo(&back);
        assert_eq!(says(&t.path(r"to\a.txt")).as_deref(), Some("one"));
    }
    #[test]
    fn a_copy_beside_itself_gets_another_name() {
        let t = Temp::new("beside");
        let a = t.file("a.txt", "one");
        let r = well(Work::Copy { from: vec![a.clone()], to: t.root() });
        assert_eq!(r.made.len(), 1);
        assert!(!same(&r.made[0], &a) && says(&r.made[0]).as_deref() == Some("one"));
    }
    #[test]
    fn nothing_is_written_over_unasked() {
        let t = Temp::new("clash");
        let (a, to) = (t.file("a.txt", "new"), folder(&t, "to"));
        t.file(r"to\a.txt", "old");
        for work in [Work::Copy { from: vec![a.clone()], to: to.clone() }, Work::Move { from: vec![a.clone()], to }] {
            let r = job(work);
            assert_eq!(r.failed, [Failure { path: a.clone(), why: Why::Exists }]);
            assert_eq!(r.done, None);
            assert_eq!((says(&a).as_deref(), says(&t.path(r"to\a.txt")).as_deref()), (Some("new"), Some("old")));
        }
    }
    #[test]
    fn a_move_is_taken_back() {
        let t = Temp::new("move");
        let (a, to) = (t.file("a.txt", "one"), folder(&t, "to"));
        let r = well(Work::Move { from: vec![a.clone()], to });
        assert!(!Path::new(&a).exists() && says(&t.path(r"to\a.txt")).is_some());
        t.file("a.txt", "newcomer");
        assert_eq!(refused(&r), [Why::Exists]);
        assert_eq!(says(&a).as_deref(), Some("newcomer"));
        std::fs::remove_file(&a).unwrap();
        let back = undo(&r);
        assert_eq!(says(&a).as_deref(), Some("one"));
        undo(&back);
        assert_eq!(says(&t.path(r"to\a.txt")).as_deref(), Some("one"));
    }
    #[test]
    fn a_rename_is_taken_back() {
        let t = Temp::new("renaming");
        let a = t.file("a.txt", "one");
        let other = t.file("other", "two");
        assert_eq!(job(Work::Rename { item: a.clone(), name: "other".into() }).failed[0].why, Why::Exists);
        assert_eq!(job(Work::Rename { item: a.clone(), name: r"..\x".into() }).failed[0].why, Why::BadName);
        assert_eq!((says(&a).as_deref(), says(&other).as_deref()), (Some("one"), Some("two")));
        let r = well(Work::Rename { item: a.clone(), name: "Tên mới.txt".into() });
        assert_eq!(says(&t.path("Tên mới.txt")).as_deref(), Some("one"));
        undo(&r);
        assert_eq!(says(&a).as_deref(), Some("one"));
        // Only the case of the letters.
        let r = well(Work::Rename { item: a.clone(), name: "A.txt".into() });
        let names = || names_in(&t.root()).unwrap();
        assert!(std::fs::read_dir(&t.0).unwrap().any(|e| e.unwrap().file_name() == "A.txt"), "{:?}", names());
        undo(&r);
        assert!(std::fs::read_dir(&t.0).unwrap().any(|e| e.unwrap().file_name() == "a.txt"));
    }
    #[test]
    fn a_new_folder_is_taken_back_only_while_empty() {
        let t = Temp::new("new");
        let r = well(Work::NewFolder { parent: t.root(), name: "Mới".into() });
        assert_eq!(r.made, [t.path("Mới")]);
        assert_eq!(job(Work::NewFolder { parent: t.root(), name: "Mới".into() }).failed[0].why, Why::Exists);
        t.file(r"Mới\kept", "k");
        assert_eq!(refused(&r), [Why::Changed]);
        std::fs::remove_file(t.path(r"Mới\kept")).unwrap();
        let back = undo(&r);
        assert!(!Path::new(&t.path("Mới")).exists());
        undo(&back);
        assert!(Path::new(&t.path("Mới")).is_dir());
    }
    #[test]
    fn what_is_recycled_comes_back_under_its_name() {
        let t = Temp::new("bin");
        let a = t.file("a.txt", "one");
        t.file(r"tree\x", "x");
        let r = well(Work::Recycle(vec![a.clone(), t.path("tree")]));
        assert!(!Path::new(&a).exists() && !Path::new(&t.path("tree")).exists());
        let Some(Done::Recycled(items)) = &r.done else { panic!("{r:?}") };
        assert_eq!(items.len(), 2);
        // Something new in the old place is not written over.
        t.file("a.txt", "newcomer");
        let partly = job(Work::Undo(r.done.clone().unwrap()));
        assert_eq!(partly.failed, [Failure { path: a.clone(), why: Why::Exists }]);
        assert_eq!((says(&a).as_deref(), says(&t.path(r"tree\x")).as_deref()), (Some("newcomer"), Some("x")));
        std::fs::remove_file(&a).unwrap();
        let rest = job(Work::Undo(r.done.clone().unwrap()));
        assert_eq!(rest.failed.iter().map(|f| f.why).collect::<Vec<_>>(), [Why::Missing], "the folder is back already");
        assert_eq!(says(&a).as_deref(), Some("one"));
    }
    #[test]
    fn deleting_for_good_leaves_nothing_to_undo() {
        let t = Temp::new("forever");
        let a = t.file("a.txt", "one");
        let (tx, rx) = channel();
        delete_forever(vec![a.clone()], QUIET, Control::default(), move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        let r = finish(&rx);
        assert_eq!((r.done, r.failed, Path::new(&a).exists()), (None, vec![], false));
    }
    #[test]
    fn a_missing_item_is_reported_and_the_rest_done() {
        let t = Temp::new("missing");
        let (a, to) = (t.file("a", "1"), folder(&t, "to"));
        let r = job(Work::Copy { from: vec![t.path("nothing"), a], to });
        assert_eq!(r.failed, [Failure { path: t.path("nothing"), why: Why::Missing }]);
        assert_eq!(r.made, [t.path(r"to\a")]);
    }
    #[test]
    fn a_job_waits_while_paused_and_stops_when_cancelled() {
        let t = Temp::new("control");
        let (a, to) = (t.file("a", "1"), folder(&t, "to"));
        let copy = Work::Copy { from: vec![a], to };
        let control = Control::default();
        control.pause();
        let rx = begin(copy.clone(), control.clone());
        std::thread::sleep(Duration::from_millis(700));
        assert!(!rx.try_iter().any(|e| matches!(e, Event::Finished(_))) && !Path::new(&t.path(r"to\a")).exists());
        control.cancel();
        let r = finish(&rx);
        assert!(r.aborted && !Path::new(&t.path(r"to\a")).exists(), "{r:?}");

        let control = Control::default();
        control.pause();
        let rx = begin(copy, control.clone());
        std::thread::sleep(Duration::from_millis(200));
        control.resume();
        let r = finish(&rx);
        assert!(!r.aborted && Path::new(&t.path(r"to\a")).exists(), "{r:?}");
    }
}
