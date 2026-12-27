//! What the window knows: the page, the choices, and what the worker threads report.
use super::*;

thread_local! {
    pub(super) static PAGE: Cell<Page> = const { Cell::new(Page::Welcome) };
    pub(super) static PICKS: Cell<Picks> = const { Cell::new([false; PARTS.len()]) };
    pub(super) static HOVER: Cell<Option<Id>> = const { Cell::new(None) };
    pub(super) static FOCUS: Cell<Option<Id>> = const { Cell::new(None) };
    /// The bar as drawn: it glides towards `Job::done`.
    pub(super) static SHOWN_PROGRESS: Cell<f32> = const { Cell::new(0.0) };
}

/// The running job, written by its thread.
pub(super) struct Job { pub doing: String, pub done: f32 }
pub(super) static JOB: Mutex<Job> = Mutex::new(Job { doing: String::new(), done: 0.0 });
pub(super) static BUSY: AtomicBool = AtomicBool::new(false);
/// Going back was tried from this window: it carries the version being left, so it must not offer its own files.
pub(super) static WENT_BACK: AtomicBool = AtomicBool::new(false);
/// Where the window goes when the job is over.
pub(super) static NEXT: Mutex<Page> = Mutex::new(Page::Installed);
/// A step that failed, as "Try again" repeats it.
pub(super) struct Again { pub i: usize, pub install: bool, pub shown: Failed }
pub(super) static FAILED: Mutex<Vec<Again>> = Mutex::new(Vec::new());
pub(super) static MESSAGE: Mutex<String> = Mutex::new(String::new());
pub(super) static WARNING: Mutex<String> = Mutex::new(String::new());
pub(super) static UPDATE: Mutex<Update> = Mutex::new(Update::Looking);

/// Components of "install all", in install order (topbar comes before rust-explorer, which needs it).
pub(crate) fn ready() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && PLUGINS[i].bulk)
}

pub(super) fn index(name: &str) -> Option<usize> {
    PLUGINS.iter().position(|p| p.name == name)
}

pub(super) fn has(name: &str) -> bool {
    index(name).is_some_and(|i| INSTALLED[i].load(Relaxed))
}

pub(super) fn have() -> Picks {
    PARTS.map(|p| p.names.iter().any(|n| has(n)))
}

/// Anything at all, also a component this window does not offer: it must stay removable.
pub(super) fn any() -> bool {
    INSTALLED.iter().any(|i| i.load(Relaxed))
}

/// Installed components whose files differ from the ones in this installer, in install order.
pub(super) fn stale() -> Vec<usize> {
    if WENT_BACK.load(Relaxed) {
        return vec![];
    }
    ready().filter(|&i| STALE[i].load(Relaxed)).collect()
}

/// This installer is a later version than the one installed, also when every program in it is the same.
pub(super) fn newer_here() -> bool {
    !WENT_BACK.load(Relaxed) && any() && outdated_by_us()
}

/// The choices as the system is; on a PC without WinRust, what we suggest. Settings in any case.
pub(super) fn reset_picks() {
    PICKS.set(first_picks(any().then(have)));
}

pub(super) fn home_page() -> Page {
    if any() { Page::Installed } else { Page::Welcome }
}

/// What a page needs from the disk, the registry and the process list: read when something may have changed, not on every
/// paint (60 a second while the bar moves).
#[derive(Clone)]
struct Facts { admin: bool, version: String, keep_search: bool, tell: bool, silent: bool, keeps: bool, previous: Option<String>, defender: bool, outdated: bool }
static FACTS: Mutex<Option<Facts>> = Mutex::new(None);

fn facts() -> Facts {
    Facts {
        admin: winrust_common::proc::elevated(),
        version: if any() { tracked_version() } else { current().into() },
        keep_search: keep_windows_search(),
        tell: i18n::install::autoupdate_enabled(),
        silent: !i18n::install::notify_only_enabled(),
        keeps: keeps_installed(),
        previous: previous_version(),
        defender: !winrust_common::proc::pids("MsMpEng.exe").is_empty(),
        outdated: newer_here(),
    }
}

/// Reads them again. Off the UI thread, except before the window opens.
pub(super) fn look_around() {
    let f = facts();
    *FACTS.lock().unwrap() = Some(f);
}

pub(super) fn model() -> Model {
    let mut update = UPDATE.lock().unwrap().clone();
    let f = FACTS.lock().unwrap().clone().unwrap_or_else(facts);
    if (!stale().is_empty() || f.outdated) && !matches!(&update, Update::Online(v) if v != current()) {
        update = Update::Here;
    }
    let (doing, warn) = (JOB.lock().unwrap().doing.clone(), WARNING.lock().unwrap().clone());
    Model {
        page: PAGE.get(),
        admin: f.admin,
        any: any(),
        version: f.version,
        own: current().into(),
        based_on: based_on(),
        picks: PICKS.get(),
        have: have(),
        keep_search: f.keep_search,
        update,
        tell: f.tell,
        silent: f.silent,
        keeps: f.keeps,
        previous: f.previous,
        warn,
        doing,
        progress: SHOWN_PROGRESS.get(),
        failed: FAILED.lock().unwrap().iter().map(|f| f.shown.clone()).collect(),
        defender: f.defender,
        message: MESSAGE.lock().unwrap().clone(),
    }
}
