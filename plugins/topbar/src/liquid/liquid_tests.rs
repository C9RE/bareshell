use super::*;
use super::capture::{Area, CACHE, take_look};
use super::fade::{Cache, fade_frame_with};

/// The dock's frame over new glass: shown once more as it was, then on its way, then the new frame.
#[test]
fn a_frame_over_new_glass_is_blended_in() {
    let hwnd = 0x7777usize as HWND; // no such window: nothing is shown, the frames are what is looked at
    let (w, h) = (4, 2);
    let (old, new) = (vec![0xFF20_2020u32; 8], vec![0xFF60_6060u32; 8]);
    CACHE.with_borrow_mut(|c| {
        let e = c.entry(hwnd as isize).or_default();
        (e.live, e.shown, e.baked, e.last, e.was) = (true, true, new.clone(), old.clone(), old.clone());
    });
    let mut frame = new.clone();
    unsafe {
        assert!(fade_frame_with(hwnd, &mut frame, w, h, false, true));
        assert_eq!(frame, old, "no jump: the way starts at what is on screen");
        // half a second later the dock is painted again (the same picture)
        let back = |ms| CACHE.with_borrow_mut(|c| {
            let f = c.get_mut(&(hwnd as isize)).unwrap().fade.as_mut().unwrap();
            f.t0 -= Duration::from_millis(ms);
        });
        back(500);
        frame.copy_from_slice(&new);
        assert!(fade_frame_with(hwnd, &mut frame, w, h, false, true));
        let grey = frame[0] & 255;
        assert!((0x38..=0x48).contains(&grey), "half way after half the time: {grey:#x}");
        back(600);
        frame.copy_from_slice(&new);
        fade_frame_with(hwnd, &mut frame, w, h, false, true);
        assert_eq!(frame, new, "there after a second");
        // the same glass again: nothing to go over to
        CACHE.with_borrow_mut(|c| {
            let e = c.get_mut(&(hwnd as isize)).unwrap();
            (e.fade, e.was) = (None, new.clone());
        });
        assert!(!fade_frame_with(hwnd, &mut frame, w, h, false, true));
        // a dock that lies down is shown as it is
        CACHE.with_borrow_mut(|c| c.get_mut(&(hwnd as isize)).unwrap().was = old.clone());
        assert!(!fade_frame_with(hwnd, &mut frame, w, h, true, true));
        assert_eq!(frame, new);
        // with Windows' animation effects off the new glass is there at once, nothing kept for a way
        CACHE.with_borrow_mut(|c| {
            let e = c.get_mut(&(hwnd as isize)).unwrap();
            (e.fade, e.was) = (None, old.clone());
        });
        frame.copy_from_slice(&new);
        assert!(!fade_frame_with(hwnd, &mut frame, w, h, false, false));
        assert_eq!(frame, new);
        assert!(CACHE.with_borrow(|c| c.get(&(hwnd as isize)).is_some_and(|e| e.fade.is_none() && e.was.is_empty())));
    }
    forget(hwnd);
}

/// The copy made on a thread: the old one stays until it is there, and the same picture makes no new glass.
#[test]
fn a_copy_from_the_thread_replaces_the_old_one_only_when_it_differs() {
    let at = Area { left: 0, top: 0, right: 2, bottom: 1 };
    let mut e = Cache { cap: at, cap_px: vec![1, 2], serial: 7, ..Default::default() };
    let (tx, got) = sync_channel(1);
    e.look = Some((at, got));
    take_look(&mut e);
    assert!(e.look.is_some() && e.cap_px == [1, 2], "not there yet: still waited for");
    tx.send(vec![1, 2]).unwrap();
    take_look(&mut e);
    assert!(e.look.is_none() && e.serial == 7);
    let (tx, got) = sync_channel(1);
    e.look = Some((at, got));
    tx.send(vec![3, 4]).unwrap();
    take_look(&mut e);
    assert!(e.serial != 7 && e.cap_px == [3, 4]);
}

/// A window is left out of screen copies from another thread than its own (`look_again` does that).
#[test]
fn a_window_is_hidden_from_copies_by_another_thread() {
    unsafe {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let w = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 8, 8, null_mut(), null_mut(), null_mut(), std::ptr::null());
        assert!(!w.is_null());
        let id = w as isize;
        let ok = std::thread::spawn(move || SetWindowDisplayAffinity(id as HWND, 0x11)).join().unwrap();
        let mut now = 0;
        GetWindowDisplayAffinity(w, &mut now);
        DestroyWindow(w);
        assert!(ok != 0 && now == 0x11, "{ok} {now:#x}");
    }
}

/// A panel is a new window each time it opens: the pictures of the closed ones must not pile up.
#[test]
fn closed_windows_leave_no_pictures() {
    let mut px = vec![0u32; 8 * 4];
    for id in [0x7771usize, 0x7772, 0x7773] {
        // no such windows; a label needs no GPU
        unsafe { base(id as HWND, px.as_mut_ptr(), 8, 4, 0, Mat::Label, false) };
    }
    assert_eq!(CACHE.with_borrow(|c| c.keys().copied().collect::<Vec<_>>()), [0x7773]);
    stop();
    assert!(CACHE.with_borrow(|c| c.is_empty()));
}

#[test]
fn gpu_miss_policy_prevents_wm_paint_storms_and_pauses_wedged_worker() {
    use super::gpu::{GpuMiss, miss_action};
    // Queue full or bad/empty pixels (e.g. lost device or wedged worker): never trigger tight WM_PAINT retry, pause quickly.
    let mut fails = 0;
    for step in 0..4 {
        let (next, pause, retry) = miss_action(GpuMiss::QueueFull, fails, true, true);
        assert!(!retry, "queue-full must never immediately re-invalidate inside WM_PAINT");
        assert_eq!(pause, step == 3);
        fails = next;
    }
    assert_eq!(fails, 0);

    let (next, pause, retry) = miss_action(GpuMiss::BadReply, 750, true, true);
    assert_eq!((next, pause, retry), (0, true, false));

    // Pending job: wait for worker's own InvalidateRect; pause once hung.
    assert_eq!(miss_action(GpuMiss::Pending { hung: false, waited_ms: 150 }, 0, true, true), (151, false, false));
    assert_eq!(miss_action(GpuMiss::Pending { hung: true, waited_ms: 0 }, 0, true, true), (0, true, false));

    // Superseded job: retries once only when worker is healthy, visible, and not paused.
    assert_eq!(miss_action(GpuMiss::Superseded, 0, true, true), (1, false, true));
    assert_eq!(miss_action(GpuMiss::Superseded, 0, true, false), (1, false, false));
    assert_eq!(miss_action(GpuMiss::Superseded, 0, false, true), (1, false, false));
    assert_eq!(miss_action(GpuMiss::Superseded, 999, true, true), (0, true, false));

    // Disconnected/unavailable worker pauses immediately without retrying.
    assert_eq!(miss_action(GpuMiss::Unavailable, 0, true, true), (0, true, false));
}

/// Needs a graphics adapter: `cargo test -p topbar --bin topbar gpu_ -- --ignored`
#[test]
#[ignore]
fn gpu_can_be_let_go_and_started_again() {
    let wait = || {
        let t0 = std::time::Instant::now();
        while !ready() {
            assert!(t0.elapsed() < Duration::from_secs(60), "no GPU");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    warm();
    wait();
    stop();
    assert!(!ready());
    warm();
    wait();
    stop();
}
