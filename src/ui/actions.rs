//! What the buttons do. Everything slow runs on its own thread and reports through state.rs.
use super::*;

/// Runs `job` with the progress page on screen; it returns the page to show next.
fn start(hwnd: HWND, doing: &str, job: impl FnOnce(isize) -> Page + Send + 'static) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    *JOB.lock().unwrap() = Job { doing: doing.into(), done: 0.05 };
    MESSAGE.lock().unwrap().clear();
    SHOWN_PROGRESS.set(0.0);
    go(hwnd, Page::Working);
    unsafe { SetTimer(hwnd, 1, 16, None) };
    let h = hwnd as isize;
    thread::spawn(move || {
        let next = job(h);
        *NEXT.lock().unwrap() = next;
        refresh();
        look_around();
        BUSY.store(false, Relaxed);
        unsafe { PostMessageW(h as HWND, WM_DONE, 0, 0) };
    });
}

pub(super) fn go(hwnd: HWND, page: Page) {
    PAGE.set(page);
    HOVER.set(None);
    FOCUS.set(None);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// The job ended (WM_DONE).
pub(super) unsafe fn finished(hwnd: HWND) {
    KillTimer(hwnd, 1);
    reset_picks();
    go(hwnd, *NEXT.lock().unwrap());
}

/// A small change that needs no page of its own: an error shows up where the click was.
fn quick(hwnd: HWND, job: impl FnOnce() -> Result<(), String> + Send + 'static) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let h = hwnd as isize;
    thread::spawn(move || {
        let problem = job().err().unwrap_or_default();
        *MESSAGE.lock().unwrap() = problem;
        look_around();
        BUSY.store(false, Relaxed);
        unsafe { InvalidateRect(h as HWND, null(), 0) };
    });
}

fn steps(names: (Vec<&'static str>, Vec<&'static str>)) -> Vec<(usize, bool)> {
    let at = |v: Vec<&str>, install| v.into_iter().filter_map(index).map(move |i| (i, install)).collect::<Vec<_>>();
    in_order([at(names.0, false), at(names.1, true)].concat())
}

fn run_steps(hwnd: HWND, steps: Vec<(usize, bool)>) {
    start(hwnd, "Getting ready", move |_| {
        FAILED.lock().unwrap().clear();
        let total = steps.len() as f32 + 0.5;
        let (mut added, mut notes) = (vec![], vec![]);
        for (k, &(i, install)) in steps.iter().enumerate() {
            let name = PLUGINS[i].name;
            *JOB.lock().unwrap() = Job { doing: format!("{} {}", if install { "Installing" } else { "Removing" }, sentence(name)), done: (k as f32 + 0.5) / total };
            TAKEN.lock().unwrap().clear();
            let pinned = install && name == RUST_EXPLORER && winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy());
            let stuck = !install && name == "topbar" && FAILED.lock().unwrap().iter().any(|f| !f.install && PLUGINS[f.i].name == RUST_EXPLORER);
            let done = if stuck {
                Err("The file manager is still there and needs it".to_string()) // without the bar its session has no taskbar at all
            } else if pinned {
                Err("The person who manages this PC has fixed which desktop it uses".to_string())
            } else if install {
                install_plugin(i)
            } else {
                uninstall_plugin(i)
            };
            match done {
                Ok(_) if install => {
                    added.push(i);
                    notes.extend(WARN.lock().unwrap().iter().cloned());
                }
                Ok(_) => {}
                Err(why) => {
                    let gone = TAKEN.lock().unwrap().first().cloned();
                    let did = match install { false => Did::Remove, true if (PLUGINS[i].installed)() => Did::Update, true => Did::Install };
                    fail(i, install, did, gone, why);
                }
            }
            refresh();
        }
        *JOB.lock().unwrap() = Job { doing: "Checking everything is in place".into(), done: steps.len() as f32 / total };
        let update = !added.is_empty() || newer_here();
        check_again(added);
        if !FAILED.lock().unwrap().is_empty() {
            return Page::Trouble;
        }
        let next = after(if update { finish_by_hand() } else { Ok(()) });
        let mut message = MESSAGE.lock().unwrap();
        if message.is_empty() && !notes.is_empty() {
            notes.dedup();
            *message = format!("It works, but: {}", notes.join(". "));
        }
        next
    });
}

fn fail(i: usize, install: bool, did: Did, gone: Option<String>, why: String) {
    let what = sentence(PLUGINS[i].name);
    let shown = match gone {
        Some(file) => Failed { name: file, what, why: "Removed while it was being installed".into(), taken: true, did },
        None => Failed { name: PLUGINS[i].title.1.into(), what, why, taken: false, did },
    };
    FAILED.lock().unwrap().push(Again { i, install, shown });
}

/// An antivirus often acts a few seconds after a file appears, when the install has already said yes. A component that cannot
/// work without the lost file is taken out again, so Windows' own part comes back instead of nothing.
fn check_again(added: Vec<usize>) {
    if added.is_empty() {
        return;
    }
    thread::sleep(std::time::Duration::from_secs(4));
    for &i in added.iter().rev() {
        let name = PLUGINS[i].name;
        let Some(file) = missing_file(name) else { continue };
        log(&format!("{name}: {file} is gone after the install"));
        if helper(&file) {
            fail(i, true, Did::Helper, Some(file), String::new()); // a helper: the rest goes on working
            continue;
        }
        let undo = |i: usize| uninstall_plugin(i).map(drop).inspect_err(|e| log(&format!("{}: {e}", PLUGINS[i].name)));
        // without the bar the file manager's session has no taskbar: it goes first
        if let Some(x) = index(RUST_EXPLORER).filter(|&x| name == "topbar" && (PLUGINS[x].installed)()) {
            match undo(x) {
                Ok(()) => fail(x, true, Did::Install, None, "It needs the taskbar".to_string()),
                Err(e) => {
                    // still there: taking out the rest of the bar too would leave its session with nothing
                    fail(x, true, Did::Update, None, e);
                    fail(i, true, Did::Install, Some(file), String::new());
                    continue;
                }
            }
        }
        match undo(i) {
            Ok(()) => fail(i, true, Did::Install, Some(file), String::new()),
            Err(e) => {
                fail(i, true, Did::Install, Some(file), String::new());
                if let Some(f) = FAILED.lock().unwrap().last_mut() {
                    f.shown.why = format!("Removed, and Windows' own part did not come back: {e}");
                    f.shown.did = Did::Remove;
                }
            }
        }
    }
}

/// Looks for a newer release off the UI thread.
pub(super) fn look(hwnd: HWND) {
    let h = hwnd as isize;
    thread::spawn(move || {
        let found = match look_for_update() {
            Ok(Some(v)) => Update::Online(v),
            Ok(None) => Update::None,
            Err(e) => Update::Failed(e),
        };
        *UPDATE.lock().unwrap() = found;
        unsafe { InvalidateRect(h as HWND, null(), 0) };
    });
}

fn install_picks(hwnd: HWND, asked: bool) {
    let todo = view::plan(&PICKS.get(), has);
    // programs that build on Explorer stop working without it: say which before anything changes
    if !asked && todo.1.contains(&RUST_EXPLORER) {
        if let Some(note) = rx_guests_note() {
            *WARNING.lock().unwrap() = note;
            return go(hwnd, Page::Warn);
        }
    }
    let todo = steps(todo);
    if !todo.is_empty() {
        run_steps(hwnd, todo);
    }
}

pub(super) unsafe fn press(hwnd: HWND, id: Id) {
    let page = PAGE.get();
    if BUSY.load(Relaxed) && !matches!(id, Id::Close | Id::Quit) {
        return;
    }
    match id {
        Id::Close | Id::Quit => { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
        Id::Install => install_picks(hwnd, page == Page::Warn),
        Id::Choose => go(hwnd, Page::Choose),
        Id::Back if page == Page::Warn => go(hwnd, Page::Choose),
        Id::Back => {
            reset_picks();
            MESSAGE.lock().unwrap().clear();
            go(hwnd, home_page());
        }
        Id::Try => {
            // its own process: the trial outlives this window and always puts the taskbar back
            match env::current_exe().and_then(|e| Command::new(e).arg("try").spawn()) {
                Ok(_) => { ShowWindow(hwnd, SW_MINIMIZE); }
                Err(e) => *MESSAGE.lock().unwrap() = e.to_string(),
            }
        }
        Id::Part(i) => PICKS.set(toggled(PICKS.get(), i)),
        Id::KeepSearch => quick(hwnd, || set_keep_windows_search(!keep_windows_search())),
        Id::Tell => quick(hwnd, || set_autoupdate(!i18n::install::autoupdate_enabled()).map(drop)),
        Id::Update => {
            let online = UPDATE.lock().unwrap().clone();
            match online {
                Update::Online(v) => start(hwnd, &format!("Updating to {}", v.trim_start_matches('v')), move |_| {
                    JOB.lock().unwrap().done = 0.8;
                    after(autoupdate(Some(&v)).map(|_| *UPDATE.lock().unwrap() = Update::None))
                }),
                _ => run_steps(hwnd, stale().into_iter().map(|i| (i, true)).collect()),
            }
        }
        Id::GoBack => start(hwnd, "Going back", |_| {
            WENT_BACK.store(true, Relaxed);
            JOB.lock().unwrap().done = 0.8;
            match go_back(None) {
                // this window still carries the version just left: nothing in it applies any more
                Ok(()) => { let _ = updater_ui::restart_all_stale(); Page::WentBack }
                Err(e) => after(Err(e)),
            }
        }),
        Id::Changes => { winrust_common::project::Link::News.open(); },
        Id::Security => open_as_user("windowsdefender://threat"),
        Id::Remove => go(hwnd, Page::AskRemove),
        Id::RemoveYes => start(hwnd, "Removing Bareshell", |_| {
            JOB.lock().unwrap().done = 0.8;
            match rollback() {
                Ok(_) => Page::Removed,
                Err(e) => { *MESSAGE.lock().unwrap() = e; refresh(); home_page() }
            }
        }),
        Id::Retry => {
            let again = FAILED.lock().unwrap().iter().map(|f| (f.i, f.install)).collect();
            run_steps(hwnd, in_order(again));
        }
        Id::CarryOn => go(hwnd, home_page()),
    }
    InvalidateRect(hwnd, null(), 0);
}

/// The new files are in place; programs that still run their old copy are started again.
fn after(r: Result<(), String>) -> Page {
    if let Err(e) = r.and_then(|_| updater_ui::restart_all_stale().map(drop)) {
        *MESSAGE.lock().unwrap() = e;
    }
    refresh();
    home_page()
}

/// A page of a Windows app (not a web page: `project::open`), opened as the person at the desktop.
fn open_as_user(address: &str) {
    winrust_common::launch::executable_args(Path::new(&winrust_common::launch::system_program("explorer.exe")), &[address]);
}
