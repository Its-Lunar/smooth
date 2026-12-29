//! The desktop picture: which it is, what it looks like, and changing it.
use crate::image::{self, Pixels};
use crate::util::{take, thread};
use crate::Post;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT, WAIT_OBJECT_0};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::*;

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The screen at a point of the desktop, by the name this interface has for it.
fn monitor(d: &IDesktopWallpaper, x: i32, y: i32) -> Option<HSTRING> {
    unsafe {
        let all: Vec<HSTRING> = (0..d.GetMonitorDevicePathCount().ok()?).filter_map(|i| Some(HSTRING::from(take(d.GetMonitorDevicePathAt(i).ok()?)))).collect();
        let rects: Vec<RECT> = all.iter().map(|m| d.GetMonitorRECT(m).unwrap_or_default()).collect();
        rects.iter().position(|r| holds(r, x, y)).map(|i| all[i].clone())
    }
}
fn holds(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// The picture shown at a point of the desktop, or a plain colour if there is none.
pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}
/// Reject UNC (`\\server\...`), device prefixes (`\\.\`, `\\?\`), relative paths, `..` traversal,
/// and symlinks/reparse points so untrusted registry/JSON paths cannot coerce SMB auth or traverse.
fn safe_local_file(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\") {
        return false;
    }
    let mut has_disk = false;
    for comp in path.components() {
        match comp {
            Component::Prefix(p) if matches!(p.kind(), std::path::Prefix::Disk(_)) => has_disk = true,
            Component::Prefix(_) | Component::ParentDir => return false,
            _ => {}
        }
    }
    if !has_disk || !path.is_absolute() {
        return false;
    }
    matches!(std::fs::symlink_metadata(path), Ok(m) if !m.file_type().is_symlink() && m.is_file())
}

const MAX_WE_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
static WE_WATCHING: AtomicBool = AtomicBool::new(false);

struct KeyGuard(HKEY);
impl Drop for KeyGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Read Wallpaper Engine's `config.json` path via `HKCU\Software\WallpaperEngine\installPath`.
fn we_config() -> Option<PathBuf> {
    unsafe {
        let mut buf = [0u16; 520];
        let mut size = (buf.len() * 2) as u32;
        let ok = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\WallpaperEngine"),
            w!("installPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .is_ok();
        if !ok || size < 4 {
            return None;
        }
        let len = (size as usize / 2).min(buf.len());
        let exe_s = String::from_utf16_lossy(&buf[..len]);
        let exe_p = Path::new(exe_s.trim_end_matches('\0'));
        if !safe_local_file(exe_p) {
            return None;
        }
        let p = exe_p.parent()?.join("config.json");
        safe_local_file(&p).then_some(p)
    }
}

/// Extract the active Wallpaper Engine preview image path (jpg/png/webp/gif) using strict JSON parsing.
fn we_preview() -> Option<String> {
    let cfg = we_config()?;
    let meta = std::fs::symlink_metadata(&cfg).ok()?;
    if meta.file_type().is_symlink() || meta.len() > MAX_WE_CONFIG_BYTES {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(&cfg).ok()?.take(MAX_WE_CONFIG_BYTES).read_to_string(&mut text).ok()?;
    let root: serde_json::Value = serde_json::from_str(&text).ok()?;
    let obj = root.as_object()?;
    let mut raw: Option<&str> = None;
    for (_, val) in obj {
        if let Some(selected) = val
            .get("general")
            .and_then(|g| g.get("wallpaperconfig"))
            .and_then(|w| w.get("selectedwallpapers"))
            .and_then(|s| s.as_object())
        {
            raw = selected
                .get("Monitor0")
                .and_then(|m| m.get("file"))
                .and_then(|f| f.as_str())
                .or_else(|| selected.values().find_map(|m| m.get("file").and_then(|f| f.as_str())));
            if raw.is_some() {
                break;
            }
        }
    }
    let wall = Path::new(raw?);
    if !safe_local_file(wall) {
        return None;
    }
    let dir = wall.parent()?;
    for name in ["preview.jpg", "preview.jpeg", "preview.png", "preview.webp", "preview.gif"] {
        let cand = dir.join(name);
        if safe_local_file(&cand) {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    let ext = wall.extension()?.to_string_lossy().to_lowercase();
    if ["jpg", "jpeg", "png", "webp", "bmp", "gif"].contains(&ext.as_str()) {
        return Some(wall.to_string_lossy().into_owned());
    }
    None
}

pub fn current(x: i32, y: i32) -> Picture {
    // Prefer Wallpaper Engine's active preview so theme accent and glass match live wallpapers.
    if let Some(preview) = we_preview() {
        return Picture::File(preview);
    }
    let read = || -> Result<Picture> {
        unsafe {
            let d = desktop()?;
            let mut path = monitor(&d, x, y).and_then(|m| d.GetWallpaper(&m).ok()).map(take).unwrap_or_default();
            if path.is_empty() {
                path = d.GetWallpaper(PCWSTR::null()).map(take).unwrap_or_default();
            }
            if !path.is_empty() && std::path::Path::new(&path).is_file() {
                return Ok(Picture::File(path));
            }
            // Live wallpapers leave a copy of a frame here, and so does Windows itself.
            if let Some(a) = std::env::var_os("APPDATA") {
                let p = std::path::Path::new(&a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
                if !path.is_empty() && p.is_file() {
                    return Ok(Picture::File(p.to_string_lossy().into_owned()));
                }
            }
            let c = d.GetBackgroundColor()?.0;
            Ok(Picture::Colour(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        }
    };
    read().unwrap_or(Picture::Colour(20, 22, 30))
}

/// The desktop at `w`×`h`, cropped the way Windows fills the screen.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            Err(_) => plain(20, 22, 30),
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let cap = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4));
    let expected = (i.w as usize).checked_mul(i.h as usize).and_then(|n| n.checked_mul(4));
    if i.w == 0 || i.h == 0 || w == 0 || h == 0 || cap.is_none() || expected.is_none_or(|n| i.bgra.len() < n) {
        return Pixels { w, h, bgra: [20, 22, 30, 255].repeat((w as usize).saturating_mul(h as usize)) };
    }
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity(cap.unwrap_or(0));
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

/// Reports possible wallpaper changes. Slideshow changes are not broadcast reliably, but Windows writes
/// them to this registry key.
pub fn watch(post: Post<()>) {
    // Watch Wallpaper Engine's active preview path (debounced, single watcher thread) so unrelated
    // config.json edits never trigger wallpaper reloads or blur rebuilds.
    if !WE_WATCHING.swap(true, Ordering::SeqCst) {
        let we_post = post.clone();
        thread("we-desktop", move || {
            let mut last_mtime = we_config().and_then(|p| std::fs::metadata(p).ok()?.modified().ok());
            let mut last_preview = we_preview();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let mtime = we_config().and_then(|p| std::fs::metadata(p).ok()?.modified().ok());
                if mtime == last_mtime {
                    continue;
                }
                last_mtime = mtime;
                if let Some(preview) = we_preview() {
                    if last_preview.as_deref() != Some(preview.as_str()) {
                        last_preview = Some(preview);
                        we_post(());
                    }
                }
            }
        });
    }
    thread("desktop", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!(r"Control Panel\Desktop"), None, KEY_NOTIFY, &mut k).is_err() {
            return;
        }
        let _k = KeyGuard(k);
        let Ok(e) = CreateEventW(None, false, false, None) else { return };
        let _e = HandleGuard(e);
        let arm = || RegNotifyChangeKeyValue(k, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok();
        if !arm() {
            return;
        }
        while WaitForSingleObject(e, INFINITE) == WAIT_OBJECT_0 {
            // One change is written in several steps, so wait for it to settle.
            loop {
                if !arm() {
                    return;
                }
                if WaitForSingleObject(e, 500) != WAIT_OBJECT_0 {
                    break;
                }
            }
            post(());
        }
    });
}

/// Change the picture of the screen at that point only.
pub fn set(path: &str, x: i32, y: i32) -> bool {
    let change = |d: IDesktopWallpaper| match monitor(&d, x, y) {
        Some(m) => unsafe { d.SetWallpaper(&m, &HSTRING::from(path)) },
        None => unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) },
    };
    desktop().and_then(change).is_ok()
}

/// Pictures to choose from: next to the current one, in Pictures\Wallpapers, and the ones that come with Windows.
pub fn choices(max: usize) -> Vec<String> {
    let mut dirs = vec![];
    if let Picture::File(f) = current(0, 0) {
        dirs.extend(std::path::Path::new(&f).parent().filter(|p| !p.ends_with("Themes")).map(|p| p.to_path_buf()));
    }
    if let Some(h) = std::env::var_os("USERPROFILE") {
        dirs.push(std::path::Path::new(&h).join(r"Pictures\Wallpapers"));
    }
    if let Some(w) = std::env::var_os("WINDIR") {
        let web = std::path::Path::new(&w).join(r"Web\Wallpaper");
        dirs.extend(std::fs::read_dir(web).into_iter().flatten().flatten().map(|d| d.path()));
    }
    let mut out: Vec<String> = vec![];
    for d in dirs {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "jxl"].contains(&e.to_string_lossy().to_lowercase().as_str())))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_belongs_to_one_screen() {
        // A main screen above two others, as Windows numbers the desktop.
        let screens = [(0, 0, 2560, 1440), (-640, 1440, 1280, 2520), (1280, 1440, 3200, 2520)].map(|(left, top, right, bottom)| RECT { left, top, right, bottom });
        let at = |x, y| screens.iter().enumerate().filter(|(_, r)| holds(r, x, y)).map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!([at(1280, 720), at(320, 1980), at(2240, 1980)], [[0], [1], [2]]);
        assert_eq!((at(1279, 1440), at(1280, 1440)), (vec![1], vec![2]), "the edge between two screens");
        assert!(at(-700, 0).is_empty());
    }
}
