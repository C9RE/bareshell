//! Adding a video of the user's own. A thread copies it: videos can be gigabytes, and the window must keep answering.

use super::*;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering::SeqCst}};

static COPYING: AtomicBool = AtomicBool::new(false);
/// A finished copy: the display it was added for (`SCREEN`) and the file, until the window's thread takes it.
static DONE: Mutex<Option<(usize, Result<PathBuf, String>)>> = Mutex::new(None);

pub fn copying() -> bool { COPYING.load(SeqCst) }

/// Starts copying the user's video, one at a time; `finish` plays it.
pub fn add(src: &Path) -> Result<(), String> {
    if !is_video(src) {
        return Err(t!("Нужно видео: mp4, m4v, mov или wmv", "A video is needed: mp4, m4v, mov or wmv", ja: "動画が必要です: mp4、m4v、mov、wmv", pt: "É preciso um vídeo: mp4, m4v, mov ou wmv", zh: "需要视频文件：mp4、m4v、mov 或 wmv", es: "Se necesita un vídeo: mp4, m4v, mov o wmv", de: "Ein Video wird benötigt: mp4, m4v, mov oder wmv", fr: "Il faut une vidéo : mp4, m4v, mov ou wmv", tr: "Video gerekli: mp4, m4v, mov veya wmv", tw: "需要影片：mp4、m4v、mov 或 wmv", ko: "동영상이 필요합니다: mp4, m4v, mov, wmv", uk: "Потрібне відео: mp4, m4v, mov або wmv").into());
    }
    let dir = own_dir().ok_or_else(|| "Videos?".to_string())?;
    if COPYING.swap(true, SeqCst) { return Ok(()); }
    let (src, screen) = (src.to_path_buf(), SCREEN.get());
    std::thread::spawn(move || {
        let kept = keep(&src, &dir).map_err(|e| e.to_string());
        *DONE.lock().unwrap() = Some((screen, kept));
        ping();
    });
    Ok(())
}

/// On the window's thread after a `ping`: plays the video whose copy is done, on the display it was added for.
/// None = no copy has finished.
pub fn finish() -> Option<Result<(), String>> {
    let (screen, kept) = DONE.lock().unwrap().take()?;
    COPYING.store(false, SeqCst);
    Some(kept.and_then(|file| {
        let now = SCREEN.replace(screen);
        let played = play(Some(&file.to_string_lossy()));
        SCREEN.set(now);
        played
    }))
}

/// What the "Add a video" row says on the right.
pub(super) fn status() -> String {
    if !copying() { return String::new(); }
    t!("Копирование…", "Copying…", ja: "コピー中…", pt: "Copiando…", zh: "正在复制…", es: "Copiando…", de: "Wird kopiert …", fr: "Copie en cours…", tr: "Kopyalanıyor…", tw: "正在複製…", ko: "복사 중…", uk: "Копіювання…").into()
}
