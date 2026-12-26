//! What each page of the installer shows and where: plain data, logical px. The painter, the mouse and the keyboard all read
//! the same `View`, so nothing can be drawn that cannot be clicked. Pure: tested on its own (`[[test]] installer-view`).

#![cfg_attr(test, allow(dead_code))] // as its own test target it has no painter to read every field

pub(crate) const WIN_W: f32 = 900.0;
pub(crate) const WIN_H: f32 = 600.0;
/// Left and right margin of the pages with rows.
pub(crate) const PAD: f32 = 40.0;
const ROW_H: f32 = 53.0;

pub(crate) type Box4 = [f32; 4]; // left, top, right, bottom

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Page { Welcome, Choose, Warn, Working, Installed, Trouble, AskRemove, Removed, WentBack }

/// Everything that can be pressed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Id { Close, Install, Choose, Try, Back, Part(usize), KeepSearch, Update, Changes, Tell, GoBack, Remove, RemoveYes, Security, Retry, CarryOn, Quit }

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Look { Primary, Quiet, Danger, Link, RedLink, Toggle(bool), Cross, Off }

pub(crate) struct Item { pub id: Id, pub b: Box4, pub label: String, pub look: Look }

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Font { Hero, Tagline, Title, Mid, Lead, Body, Card, Row, Small }
impl Font {
    /// (size, weight, letter spacing in px at 1x)
    pub(crate) const fn spec(self) -> (f32, i32, f32) {
        match self {
            Font::Hero => (64.0, 600, -2.6),
            Font::Mid => (40.0, 600, -1.4),
            Font::Title => (34.0, 600, -1.1), Font::Tagline => (25.0, 600, -0.6),
            Font::Lead => (17.0, 400, 0.0),
            Font::Body => (15.5, 400, 0.0),
            Font::Card => (18.0, 600, 0.0),
            Font::Row => (15.0, 600, 0.0),
            Font::Small => (13.0, 400, 0.0),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Tone { White, Peach, Grey }

pub(crate) struct Text { pub s: String, pub b: Box4, pub font: Font, pub tone: Tone, pub center: bool, pub wrap: bool }

#[derive(Default)]
pub(crate) struct View {
    /// Where the top of the shell stands. It travels there from where the last page had it; None: a card without one.
    pub sun: Option<f32>,
    pub texts: Vec<Text>,
    /// Grouped rows: the box and how many rows it has.
    pub groups: Vec<(Box4, usize)>,
    pub items: Vec<Item>,
    /// 0..1 of the progress bar.
    pub bar: Option<(Box4, f32)>,
}

/// What can be chosen. `names` are entries of the PLUGINS table.
pub(crate) struct Part { pub title: &'static str, pub sentence: &'static str, pub sub: &'static str, pub names: &'static [&'static str], pub replaces: bool, pub first: bool }
pub(crate) const PARTS: [Part; 6] = [
    Part { title: "Taskbar", sentence: "the taskbar", sub: "Instead of the Windows taskbar", names: &["topbar"], replaces: true, first: true },
    Part { title: "File manager and desktop", sentence: "the file manager", sub: "Instead of File Explorer. Needs the taskbar, and turns off a few background services", names: &["rust-explorer"], replaces: true, first: true },
    Part { title: "File search", sentence: "file search", sub: "Opens with Alt+Space. Turns off Windows Search, also in Outlook", names: &["rust-search"], replaces: true, first: false },
    Part { title: "Task Manager", sentence: "Task Manager", sub: "Opens with Ctrl+Shift+Esc", names: &["rtaskmgr-win32"], replaces: true, first: true },
    Part { title: "Settings", sentence: "Settings", sub: "Display, sound, network and more. Windows Settings stays too", names: &["rust-settings"], replaces: false, first: true },
    Part { title: "Photo viewer, disk map and shortcuts", sentence: "the three apps", sub: "Three apps in the Start menu", names: &["photoview", "wiztree", "rust-shortcuts"], replaces: false, first: true },
];
pub(crate) const TASKBAR: usize = 0;
pub(crate) const FILES: usize = 1;
pub(crate) const SEARCH: usize = 2;
pub(crate) type Picks = [bool; PARTS.len()];

/// Turns a part on or off. The file manager cannot run without the taskbar.
pub(crate) fn toggled(mut p: Picks, i: usize) -> Picks {
    p[i] = !p[i];
    if i == FILES && p[i] { p[TASKBAR] = true; }
    if i == TASKBAR && !p[i] { p[FILES] = false; }
    p
}

/// The names to (remove, install). A part that is there in any piece counts as installed: leaving it on touches nothing.
pub(crate) fn plan(picks: &Picks, installed: impl Fn(&str) -> bool) -> (Vec<&'static str>, Vec<&'static str>) {
    let (mut rm, mut add) = (vec![], vec![]);
    for (p, on) in PARTS.iter().zip(picks) {
        let has = p.names.iter().any(|n| installed(n));
        match (has, on) {
            (true, false) => rm.extend(p.names.iter().filter(|n| installed(n))),
            (false, true) => add.extend(p.names),
            _ => {}
        }
    }
    (rm, add)
}

/// The part a PLUGINS entry belongs to, as it reads in a sentence.
pub(crate) fn sentence(name: &str) -> &'static str {
    match name {
        "photoview" => "the photo viewer",
        "wiztree" => "the disk map",
        "rust-shortcuts" => "the shortcuts app",
        _ => PARTS.iter().find(|p| p.names.contains(&name)).map_or("a component", |p| p.sentence),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// "Taskbar, file manager and Task Manager"
pub(crate) fn listed(on: &Picks) -> String {
    let v: Vec<&str> = PARTS.iter().zip(on).filter(|(_, on)| **on).map(|(p, _)| p.sentence.trim_start_matches("the ")).collect();
    capital(&match v.as_slice() {
        [] => "nothing".into(),
        [one] => one.to_string(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    })
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Update {
    Looking,
    None,
    Failed(String),
    /// A signed release on GitHub.
    Online(String),
    /// This very installer carries newer files than the PC has.
    Here,
}

/// What was being done when it failed, which decides what the PC is left with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Did {
    Install,
    /// The copy from before is still there.
    Update,
    Remove,
    /// It works, but one of its helper programs was taken.
    Helper,
}

/// One thing that did not work.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Failed { pub name: String, pub what: &'static str, pub why: String, pub taken: bool, pub did: Did }

pub(crate) struct Model {
    pub page: Page,
    pub admin: bool,
    pub any: bool,           // something of WinRust is installed
    pub version: String,     // of what is installed, else of this installer
    pub own: String,         // of this installer
    pub based_on: &'static str,
    pub picks: Picks,
    pub have: Picks,
    pub keep_search: bool,   // Windows Search stays on next to ours
    pub update: Update,
    pub tell: bool,
    /// Updates install without asking (chosen in Settings).
    pub silent: bool,
    /// The installed version is one of ours: an update keeps it to go back to.
    pub keeps: bool,
    pub previous: Option<String>,
    pub warn: String,
    pub doing: String,
    pub progress: f32,
    pub failed: Vec<Failed>,
    pub defender: bool,      // Microsoft Defender is the antivirus here
    pub message: String,     // an error of something small, on the page it happened
}

/// The shell is up on the first page, rises with an install, only shows its edge under rows, and sets when Bareshell goes.
fn sun(m: &Model) -> f32 {
    match m.page {
        Page::Welcome => 322.0,
        Page::Working => 470.0 - 250.0 * m.progress.clamp(0.0, 1.0),
        Page::WentBack => 372.0,
        Page::AskRemove => 440.0,
        Page::Removed => DOWN,
        // a line of text stands between the buttons
        Page::Choose if !m.message.is_empty() => DOWN,
        Page::Choose | Page::Warn | Page::Installed | Page::Trouble => 562.0,
    }
}
/// Below the window, its glow too.
pub(crate) const DOWN: f32 = WIN_H + 90.0;

/// `width(text, font)` measures one line.
pub(crate) fn view(m: &Model, width: &dyn Fn(&str, Font) -> f32) -> View {
    let mut v = View { sun: Some(sun(m)), ..Default::default() };
    if m.page != Page::Working {
        v.items.push(Item { id: Id::Close, b: [WIN_W - 46.0, 0.0, WIN_W, 32.0], label: String::new(), look: Look::Cross });
    }
    let mut b = Build { v, w: width };
    match m.page {
        Page::Welcome => welcome(&mut b, m),
        Page::Choose => choose(&mut b, m),
        Page::Working => working(&mut b, m),
        Page::Installed => installed(&mut b, m),
        Page::Trouble => trouble(&mut b, m),
        Page::Warn => {
            b.head("Before you install", "");
            b.para(&m.warn, 96.0, WIN_H - 100.0);
            b.foot(Some((Id::Back, "Back", Look::Link)), (Id::Install, "Install anyway", Look::Primary));
        }
        Page::AskRemove => b.say("Remove Bareshell?", "The Windows taskbar, File Explorer, Task Manager and Windows Search come back, with the settings they had before.\n\nThe screen goes blank for a few seconds while they do.", (Id::RemoveYes, "Remove", Look::Danger), Some((Id::Back, "Keep Bareshell"))),
        Page::WentBack => b.say(&format!("You're back on version {}", m.version.trim_start_matches('v')), "The version you left won't install by itself. You can update again whenever you like.", (Id::Quit, "Close", Look::Primary), None),
        Page::Removed => b.say("Bareshell is removed", "Windows is back to its own taskbar, File Explorer and Task Manager.", (Id::Quit, "Close", Look::Primary), None),
    }
    b.v
}

struct Build<'a> { v: View, w: &'a dyn Fn(&str, Font) -> f32 }
impl Build<'_> {
    fn text(&mut self, s: &str, b: Box4, font: Font, tone: Tone, center: bool, wrap: bool) {
        self.v.texts.push(Text { s: s.into(), b, font, tone, center, wrap });
    }
    fn head(&mut self, title: &str, sub: &str) {
        self.text(title, [PAD, 32.0, WIN_W - 60.0, 78.0], Font::Title, Tone::White, false, false);
        if !sub.is_empty() {
            self.text(sub, [PAD, 80.0, WIN_W - PAD, 104.0], Font::Body, Tone::Grey, false, false);
        }
    }
    fn para(&mut self, s: &str, top: f32, bottom: f32) {
        self.text(s, [PAD, top, WIN_W - PAD - 100.0, bottom], Font::Body, Tone::Grey, false, true);
    }
    /// A page that says one thing: title, a few lines and its buttons in the middle.
    fn say(&mut self, title: &str, s: &str, main: (Id, &str, Look), other: Option<(Id, &str)>) {
        self.text(title, [40.0, 84.0, WIN_W - 40.0, 138.0], Font::Mid, Tone::White, true, false);
        const WIDE: f32 = 520.0;
        // a line may break early: count with less than the real width
        let lines: f32 = s.split('\n').map(|l| ((self.w)(l, Font::Lead) / (WIDE - 60.0)).ceil().max(1.0)).sum();
        let bottom = 152.0 + lines * 24.0;
        self.text(s, [(WIN_W - WIDE) / 2.0, 152.0, (WIN_W + WIDE) / 2.0, bottom], Font::Lead, Tone::Grey, true, true);
        self.middle(main, bottom + 44.0);
        if let Some((id, label)) = other {
            self.links(&[(id, label)], bottom + 92.0);
        }
    }
    /// The main button in the middle of the page.
    fn middle(&mut self, (id, label, look): (Id, &str, Look), mid: f32) {
        let half = (self.w)(label, Font::Row).ceil() / 2.0 + 34.0;
        self.v.items.push(Item { id, b: [WIN_W / 2.0 - half, mid - 23.0, WIN_W / 2.0 + half, mid + 23.0], label: label.into(), look });
    }
    /// Links next to each other in the middle of the page.
    fn links(&mut self, all: &[(Id, &str)], mid: f32) {
        const GAP: f32 = 36.0;
        let w: f32 = all.iter().map(|(_, s)| (self.w)(s, Font::Row).ceil() + 2.0).sum::<f32>() + GAP * (all.len() - 1) as f32;
        let mut x = (WIN_W - w) / 2.0;
        for (id, s) in all {
            x = self.link(*id, s, Look::Link, x, mid) + GAP;
        }
    }
    /// A pill as wide as its label, its right end at `right`.
    fn pill(&mut self, id: Id, label: &str, look: Look, right: f32, mid: f32, small: bool) -> f32 {
        let (h, side) = if small { (32.0, 17.0) } else { (44.0, 26.0) };
        let l = right - (self.w)(label, Font::Row).ceil() - 2.0 * side;
        self.v.items.push(Item { id, b: [l, mid - h / 2.0, right, mid + h / 2.0], label: label.into(), look });
        l
    }
    fn link(&mut self, id: Id, label: &str, look: Look, left: f32, mid: f32) -> f32 {
        let r = left + (self.w)(label, Font::Row).ceil() + 2.0;
        self.v.items.push(Item { id, b: [left, mid - 15.0, r, mid + 15.0], label: label.into(), look });
        r
    }
    fn foot(&mut self, left: Option<(Id, &str, Look)>, right: (Id, &str, Look)) {
        if let Some((id, s, look)) = left {
            self.link(id, s, look, PAD, WIN_H - 50.0);
        }
        self.pill(right.0, right.1, right.2, WIN_W - PAD, WIN_H - 50.0, false);
    }
    /// A group of rows; returns its top.
    fn group(&mut self, top: f32, rows: &[(&str, &str)]) -> f32 {
        self.v.groups.push(([PAD, top, WIN_W - PAD, top + ROW_H * rows.len() as f32], rows.len()));
        for (k, (title, sub)) in rows.iter().enumerate() {
            let t = top + ROW_H * k as f32;
            self.text(title, [PAD + 16.0, t + 7.0, WIN_W - PAD - 260.0, t + 28.0], Font::Row, Tone::White, false, false);
            self.text(sub, [PAD + 16.0, t + 28.0, WIN_W - PAD - 80.0, t + 48.0], Font::Small, Tone::Grey, false, false);
        }
        top
    }
    fn toggle(&mut self, id: Id, on: bool, top: f32, row: usize, label: &str) {
        let (r, mid) = (WIN_W - PAD - 16.0, top + ROW_H * (row as f32 + 0.5));
        self.v.items.push(Item { id, b: [r - 42.0, mid - 12.5, r, mid + 12.5], label: label.into(), look: Look::Toggle(on) });
    }
}

fn welcome(b: &mut Build, m: &Model) {
    b.text("Bareshell", [0.0, 34.0, WIN_W, 102.0], Font::Hero, Tone::White, true, false);
    b.text(winrust_common::project::TAGLINE, [0.0, 102.0, WIN_W, 136.0], Font::Tagline, Tone::Peach, true, false);
    let (line, last) = if !m.admin {
        ("This needs an administrator.", "Right-click the installer and choose Run as administrator.".to_string())
    } else if !m.message.is_empty() {
        ("That did not work.", m.message.clone())
    } else {
        ("A faster, lighter Windows desktop. Built on WinRust, with thanks to its authors.", "Replaces the taskbar, File Explorer and Task Manager. You can go back at any time.".to_string())
    };
    b.text(line, [40.0, 148.0, WIN_W - 40.0, 174.0], Font::Lead, Tone::White, true, false);
    b.text(&last, [40.0, 174.0, WIN_W - 40.0, 198.0], Font::Body, Tone::Grey, true, false);
    if m.admin {
        b.middle((Id::Install, "Install", Look::Primary), 238.0);
        b.links(&[(Id::Choose, "Choose what to install"), (Id::Try, "Try the taskbar for 15 minutes")], 284.0);
    } else {
        b.middle((Id::Quit, "Close", Look::Primary), 238.0);
    }
}

fn choose(b: &mut Build, m: &Model) {
    b.head(if m.any { "Change what's installed" } else { "Choose what to install" }, "");
    let (mut top, extra) = (84.0, m.picks[SEARCH]);
    for (replaces, cap) in [(true, "Replaces part of Windows"), (false, "Changes nothing in Windows")] {
        b.text(cap, [PAD, top, WIN_W - PAD, top + 20.0], Font::Small, Tone::Grey, false, false);
        top += 26.0;
        let mut rows = vec![];
        for (i, p) in PARTS.iter().enumerate().filter(|(_, p)| p.replaces == replaces) {
            let sub = if i == SEARCH && m.keep_search { "Opens with Alt+Space" } else { p.sub };
            rows.push((Id::Part(i), m.picks[i], p.title, sub));
            if i == SEARCH && extra {
                rows.push((Id::KeepSearch, m.keep_search, "Keep Windows Search too", "Search in Start, File Explorer and Outlook goes on working"));
            }
        }
        b.group(top, &rows.iter().map(|r| (r.2, r.3)).collect::<Vec<_>>());
        for (k, (id, on, title, _)) in rows.iter().enumerate() {
            b.toggle(*id, *on, top, k, title);
        }
        top += ROW_H * rows.len() as f32 + 14.0;
    }
    let same = m.picks == m.have;
    let nothing = m.picks.iter().all(|p| !p);
    let label = if m.any { "Apply" } else { "Install" };
    b.foot(Some((Id::Back, "Back", Look::Link)), (Id::Install, label, if same || (nothing && !m.any) { Look::Off } else { Look::Primary }));
    if !m.message.is_empty() {
        b.text(&m.message, [160.0, WIN_H - 64.0, WIN_W - 190.0, WIN_H - 36.0], Font::Small, Tone::Grey, true, false);
    }
}

fn working(b: &mut Build, m: &Model) {
    b.text(&m.doing, [30.0, 68.0, WIN_W - 30.0, 122.0], Font::Mid, Tone::White, true, false);
    b.v.bar = Some(([290.0, 146.0, 610.0, 150.0], m.progress.clamp(0.0, 1.0)));
    b.text("Your Windows settings are saved first, so you can go back.", [40.0, 170.0, WIN_W - 40.0, 194.0], Font::Body, Tone::Grey, true, false);
}

fn version_line(m: &Model) -> String {
    let v = m.version.trim_start_matches('v');
    // what this installer is built from says nothing about another version
    if m.version == m.own { format!("Version {v}, built on WinRust {} with thanks to its authors", m.based_on.trim_start_matches('v')) } else { format!("Version {v}") }
}

fn installed(b: &mut Build, m: &Model) {
    b.head("Bareshell is installed", &version_line(m));
    let bare = |v: &str| v.trim_start_matches('v').to_string();
    let (title, sub, buttons) = match &m.update {
        Update::Looking => ("Looking for updates".to_string(), String::new(), 0),
        Update::None => ("Bareshell is up to date".into(), "There is no newer version".into(), 0),
        Update::Failed(e) => ("Couldn't look for updates".into(), e.clone(), 0),
        Update::Online(v) => (format!("Bareshell {} is ready", bare(v)), if m.keeps && !m.silent { "Your current version is kept, so you can go back" } else { "Your settings stay as they are" }.into(), 2),
        Update::Here => (format!("This installer has version {}", bare(&m.own)), "Your settings stay as they are".into(), 1),
    };
    let (tell, told) = if m.silent { ("Update automatically", "New versions install by themselves") } else { ("Tell me about updates", "Nothing installs until you say so") };
    let top = b.group(126.0, &[(&title, &sub), (tell, told)]);
    if buttons > 0 {
        let l = b.pill(Id::Update, "Update", Look::Primary, WIN_W - PAD - 16.0, top + ROW_H / 2.0, true);
        if buttons > 1 {
            let w = (b.w)("What changed", Font::Row).ceil() + 2.0;
            b.link(Id::Changes, "What changed", Look::Link, l - 18.0 - w, top + ROW_H / 2.0);
        }
    }
    b.toggle(Id::Tell, m.tell, top, 1, tell);
    let missing: Vec<&str> = PARTS.iter().zip(&m.have).filter(|(_, on)| !**on).map(|(p, _)| p.sentence).collect();
    let sub = match missing.as_slice() {
        [] => "Everything is installed".to_string(),
        [one] => format!("{} {} not installed", capital(one), if *one == "the three apps" { "are" } else { "is" }),
        more => format!("{} parts are not installed", more.len()),
    };
    let list = listed(&m.have);
    // the list of everything is too long for the upper line
    let mut rows = vec![if missing.is_empty() { (sub.as_str(), list.as_str()) } else { (list.as_str(), sub.as_str()) }];
    let back = m.previous.as_deref().map(|p| format!("Go back to version {}", bare(p)));
    if let Some(s) = &back {
        rows.push((s, "The version you had before the last update"));
    }
    let top = b.group(126.0 + 2.0 * ROW_H + 16.0, &rows);
    for (k, (id, s)) in [(Id::Choose, "Change"), (Id::GoBack, "Go back")].into_iter().enumerate().take(rows.len()) {
        let w = (b.w)(s, Font::Row).ceil() + 2.0;
        b.link(id, s, Look::Link, WIN_W - PAD - 16.0 - w, top + ROW_H * (k as f32 + 0.5));
    }
    if !m.message.is_empty() {
        b.para(&m.message, top + ROW_H * rows.len() as f32 + 16.0, WIN_H - 90.0);
    }
    b.foot(Some((Id::Remove, "Remove Bareshell and restore Windows", Look::RedLink)), (Id::Quit, "Close", Look::Quiet));
}

/// How many failures the page has room for.
pub(crate) const SHOWN: usize = 4;

fn trouble(b: &mut Build, m: &Model) {
    let taken = m.failed.iter().filter(|f| f.taken).count();
    let who = if m.defender { "Microsoft Defender" } else { "Your antivirus" };
    let what = match m.failed.as_slice() {
        [one] => one.what.to_string(),
        many => format!("{} parts", many.len()),
    };
    let one = m.failed.len() == 1;
    let all = |d: Did| m.failed.iter().all(|f| f.did == d);
    let still = if all(Did::Install) {
        if one { "The Windows part it replaces is still in use." } else { "The Windows parts they replace are still in use." }
    } else if all(Did::Update) {
        "The version you had is still in use."
    } else if all(Did::Helper) {
        "It still works, without that file."
    } else {
        "Everything else is in place."
    };
    let (title, text) = if taken > 0 {
        (format!("{} removed a file", if m.defender { "Defender" } else { "Your antivirus" }), format!("{who} took {} {what} during the install. It does this with some new programs that few people have yet. {still}", if all(Did::Helper) { "a file from" } else { "out" }))
    } else {
        let verb = if all(Did::Install) { "did not install" } else if all(Did::Update) { "did not update" } else if all(Did::Remove) { "could not be removed" } else { "did not change" };
        ("Not everything worked".to_string(), format!("{} {verb}. {}", capital(&what), if all(Did::Remove) { "You can try again, or keep using it." } else { still }))
    };
    b.head(&title, "");
    b.para(&text, 86.0, 136.0);
    let rows: Vec<(&str, &str)> = m.failed.iter().take(SHOWN).map(|f| (f.name.as_str(), f.why.as_str())).collect();
    let top = b.group(150.0, &rows);
    if taken > 0 {
        let k = m.failed.iter().position(|f| f.taken).unwrap_or(0).min(SHOWN - 1);
        if m.defender {
            let s = "See it in Windows Security";
            let w = (b.w)(s, Font::Row).ceil() + 2.0;
            b.link(Id::Security, s, Look::Link, WIN_W - PAD - 16.0 - w, top + ROW_H * (k as f32 + 0.5));
        }
        b.para("If you want to keep it, restore it there and try again. We never turn your antivirus off or add exceptions for you.", top + ROW_H * rows.len() as f32 + 18.0, top + ROW_H * rows.len() as f32 + 66.0);
    }
    let without = format!("Carry on without {}", if m.failed.len() == 1 { what.as_str() } else { "them" });
    b.foot(Some((Id::CarryOn, &without, Look::Link)), (Id::Retry, "Try again", Look::Primary));
}

/// Files a component goes on working without. Any other one is needed: `installed` alone does not tell, since the file manager
/// and Task Manager count as installed by what they changed in Windows, with or without their exe.
pub(crate) fn helper(file: &str) -> bool {
    ["rs-du.exe", "reshell.exe", "oxid-settings.exe", "rs-wallpaper.exe"].contains(&file)
}

/// Steps in a safe order: removals first and backwards (the file manager before the taskbar, else the session is left with
/// neither), then installs in table order.
pub(crate) fn in_order(mut steps: Vec<(usize, bool)>) -> Vec<(usize, bool)> {
    steps.sort_by_key(|&(i, install)| if install { (1, i) } else { (0, usize::MAX - i) });
    steps.dedup();
    steps
}

pub(crate) const POPUP_W: f32 = 420.0;
pub(crate) const POPUP_H: f32 = 164.0;

/// The card in the corner of the screen when a new version is out.
pub(crate) fn popup(version: &str, width: &dyn Fn(&str, Font) -> f32) -> View {
    let mut b = Build { v: View::default(), w: width };
    b.text(&format!("Bareshell {} is ready", version.trim_start_matches('v')), [24.0, 20.0, POPUP_W - 24.0, 48.0], Font::Card, Tone::White, false, false);
    b.text("Your current version is kept, so you can go back.", [24.0, 52.0, POPUP_W - 24.0, 76.0], Font::Small, Tone::Grey, false, false);
    let mid = POPUP_H - 42.0;
    let mut x = 24.0;
    for (id, label, look) in [(Id::Install, "Install", Look::Primary), (Id::Back, "Not now", Look::Quiet)] {
        let w = width(label, Font::Row).ceil() + 40.0;
        b.v.items.push(Item { id, b: [x, mid - 18.0, x + w, mid + 18.0], label: label.into(), look });
        x += w + 10.0;
    }
    let s = "What changed";
    b.link(Id::Changes, s, Look::Link, POPUP_W - 24.0 - width(s, Font::Row).ceil() - 2.0, mid);
    b.v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(page: Page) -> Model {
        Model { page, admin: true, any: false, version: "v1.0.0".into(), own: "v1.0.0".into(), based_on: "v0.8.9", picks: PARTS.map(|p| p.first), have: [false; PARTS.len()], keep_search: false, update: Update::None, tell: true, silent: false, keeps: true, previous: None, warn: "One\nTwo".into(), doing: "Installing the file manager".into(), progress: 0.4, failed: vec![], defender: true, message: String::new() }
    }
    fn wide(s: &str, f: Font) -> f32 { s.chars().count() as f32 * f.spec().0 * 0.6 } // wider than the real letters
    fn failed(n: usize, taken: bool) -> Vec<Failed> {
        (0..n).map(|k| Failed { name: format!("file{k}.exe"), what: "the file manager", why: "gone".into(), taken, did: Did::Install }).collect()
    }
    #[test]
    fn a_lost_main_program_is_never_called_a_helper() {
        for f in ["topbar.exe", "rust-explorer.exe", "rs-shell.exe", "rtaskmgr-win32.exe", "rs.exe", "rs-launcher.exe", "wiztree.exe", "photoview.exe", "rust-settings.exe", "rust-shortcuts.exe"] {
            assert!(!helper(f), "{f}");
        }
        assert!(helper("rs-du.exe"));
    }
    #[test]
    fn removals_run_backwards_and_before_installs() {
        assert_eq!(in_order(vec![(2, false), (5, true), (3, false), (1, true), (5, true)]), [(3, false), (2, false), (1, true), (5, true)]);
    }
    #[test]
    fn a_failed_update_does_not_claim_windows_is_back() {
        let text = |did: Did, taken: bool| {
            let mut m = model(Page::Trouble);
            m.failed = failed(1, taken);
            m.failed[0].did = did;
            view(&m, &wide).texts.iter().map(|t| t.s.clone()).collect::<Vec<_>>().join(" ")
        };
        assert!(text(Did::Install, false).contains("The Windows part it replaces is still in use"));
        for did in [Did::Update, Did::Remove, Did::Helper] {
            assert!(!text(did, false).contains("Windows part"), "{did:?}");
            assert!(!text(did, true).contains("Windows part"), "{did:?}");
        }
    }
    #[test]
    fn the_popup_fits_its_card() {
        let v = popup("v1.10.12", &wide);
        assert_eq!(v.texts[0].s, "Bareshell 1.10.12 is ready");
        for w in v.items.windows(2) {
            assert!(w[0].b[2] < w[1].b[0], "{:?} {:?}", w[0].id, w[1].id);
        }
        assert!(v.items.iter().all(|i| i.b[0] >= 0.0 && i.b[2] <= POPUP_W && i.b[3] <= POPUP_H));
    }
    /// Every page in every shape that changes its layout.
    fn all() -> Vec<Model> {
        let mut v = vec![];
        for p in [Page::Welcome, Page::Choose, Page::Warn, Page::Working, Page::Installed, Page::AskRemove, Page::Removed, Page::WentBack] {
            v.push(model(p));
            v.push(Model { any: true, admin: false, have: [true; PARTS.len()], picks: [true; PARTS.len()], keep_search: true, previous: Some("v0.8.9".into()), update: Update::Online("v0.8.10.12".into()), message: "Something".into(), ..model(p) });
        }
        v.push(Model { update: Update::Here, ..model(Page::Installed) });
        for (n, t, d) in [(1, true, true), (1, false, true), (4, true, false), (9, true, true), (9, false, false)] {
            v.push(Model { failed: failed(n, t), defender: d, ..model(Page::Trouble) });
        }
        v
    }

    #[test]
    fn everything_stays_in_the_window_and_nothing_pressable_overlaps() {
        for m in all() {
            let v = view(&m, &wide);
            let boxes = v.items.iter().map(|i| i.b).chain(v.texts.iter().map(|t| t.b)).chain(v.groups.iter().map(|g| g.0));
            for b in boxes {
                assert!(b[0] >= 0.0 && b[1] >= 0.0 && b[2] <= WIN_W && b[3] <= WIN_H && b[0] < b[2] && b[1] < b[3], "{:?}: {b:?}", m.page);
            }
            for (k, a) in v.items.iter().enumerate() {
                for c in &v.items[k + 1..] {
                    let (p, q) = (a.b, c.b);
                    assert!(p[2] <= q[0] || q[2] <= p[0] || p[3] <= q[1] || q[3] <= p[1], "{:?}: {:?} covers {:?}", m.page, a.id, c.id);
                }
            }
            for (g, _) in &v.groups {
                assert!(g[3] <= WIN_H - 72.0, "{:?}: a group runs into the buttons", m.page);
            }
        }
    }

    #[test]
    fn the_shell_stays_clear_of_the_words() {
        for m in all() {
            let v = view(&m, &wide);
            let top = v.sun.unwrap();
            // under rows only its edge shows, between the two buttons
            if m.page == Page::Welcome || m.page == Page::Working || top >= DOWN {
                assert!(v.texts.iter().map(|t| t.b).chain(v.items.iter().map(|i| i.b)).all(|b| b[3] <= top), "{:?}", m.page);
            }
        }
        let at = |progress| view(&Model { progress, ..model(Page::Working) }, &wide).sun.unwrap();
        assert!(at(0.0) > at(0.5) && at(0.5) > at(1.0), "it rises");
    }

    #[test]
    fn every_page_but_the_working_one_can_be_left() {
        for m in all() {
            let v = view(&m, &wide);
            assert_eq!(v.items.iter().any(|i| i.id == Id::Close), m.page != Page::Working, "{:?}", m.page);
        }
    }

    #[test]
    fn first_install_leaves_windows_search_alone() {
        let (rm, add) = plan(&PARTS.map(|p| p.first), |_| false);
        assert!(rm.is_empty());
        assert!(!add.contains(&"rust-search"));
        assert!(add.contains(&"topbar") && add.contains(&"rust-explorer"));
    }

    #[test]
    fn cleanup_tools_and_extra_apps_are_never_offered() {
        for n in ["debloat", "purge", "wintools"] {
            assert!(PARTS.iter().all(|p| !p.names.contains(&n)));
            assert!(!include_str!("../../payload.txt").lines().any(|l| l.starts_with(n)), "{n} is in the payload");
        }
    }

    #[test]
    fn the_list_of_everything_fits_its_line() {
        let v = view(&Model { any: true, have: [true; PARTS.len()], ..model(Page::Installed) }, &wide);
        let t = v.texts.iter().find(|t| t.s.starts_with("Taskbar, ")).unwrap();
        assert!(wide(&t.s, t.font) <= t.b[2] - t.b[0]);
        assert!(v.texts.iter().any(|t| t.s == "Everything is installed"));
    }
    #[test]
    fn a_missing_settings_app_is_said_and_can_be_added() {
        let have = PARTS.map(|p| !p.names.contains(&"rust-settings"));
        let v = view(&Model { any: true, have, ..model(Page::Installed) }, &wide);
        assert!(v.texts.iter().any(|t| t.s == "Settings is not installed"));
        let on = |n: &str| n != "rust-settings";
        assert_eq!(plan(&[true; PARTS.len()], on), (vec![], vec!["rust-settings"]));
    }

    #[test]
    fn plan_touches_only_what_was_changed() {
        let have = |n: &str| ["topbar", "photoview"].contains(&n);
        assert_eq!(plan(&[true, false, false, false, false, true], have), (vec![], vec![])); // half of the apps are there: left as they are
        assert_eq!(plan(&[true, true, false, false, false, false], have), (vec!["photoview"], vec!["rust-explorer"]));
    }

    #[test]
    fn the_file_manager_and_the_taskbar_go_together() {
        assert_eq!(toggled([false; PARTS.len()], FILES), [true, true, false, false, false, false]);
        assert_eq!(toggled([true, true, false, true, false, false], TASKBAR), [false, false, false, true, false, false]);
    }

    #[test]
    fn nothing_to_do_is_not_a_live_button() {
        let look = |m: &Model| view(m, &wide).items.iter().find(|i| i.id == Id::Install).unwrap().look;
        assert_eq!(look(&Model { any: true, have: [true; PARTS.len()], picks: [true; PARTS.len()], ..model(Page::Choose) }), Look::Off);
        assert_eq!(look(&Model { picks: [false; PARTS.len()], ..model(Page::Choose) }), Look::Off);
        assert_eq!(look(&model(Page::Choose)), Look::Primary);
    }

    #[test]
    fn lists_read_like_a_sentence() {
        assert_eq!(listed(&[true, true, false, true, false, false]), "Taskbar, file manager and Task Manager");
        assert_eq!(listed(&[false, false, true, false, false, false]), "File search");
    }
}
