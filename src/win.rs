//! Accès à Windows : Bureau, empilement, registre, fichiers, surveillance de dossiers.
use crate::config::APP_NAME;
use crate::geometry::{rect, Rect};
use crate::organizer::{is_virtual, parent, VIRTUAL};
use std::ffi::c_void;
use windows::core::{w, BOOL, HSTRING, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn now_text() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}/{:02}/{} {:02}:{:02}", t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute)
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default() }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); }
    (p.x, p.y)
}

pub fn key_down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

// ------------------------------------------------------------------ écrans
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub full: Rect,
    pub work: Rect,
    pub scale: f32,
    pub primary: bool,
}

fn from_rect(r: RECT) -> Rect {
    rect(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut i).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (*(out.0 as *mut Vec<Screen>)).push(Screen { full: from_rect(i.rcMonitor), work: from_rect(i.rcWork),
                                                         scale: x as f32 / 96.0, primary: i.dwFlags & 1 != 0 });
        }
        true.into()
    }
    let mut out: Vec<Screen> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut out as *mut _ as isize)); }
    out
}

fn scaled(v: i32, s: f32) -> i32 {
    (v as f32 * s).round() as i32
}

/// Les positions enregistrées partent du coin de l'écran, en unités logiques.
pub fn to_physical(r: Rect, screens: &[Screen]) -> (Rect, f32) {
    let logical = |s: &Screen| rect(s.full.x, s.full.y, scaled(s.full.w, 1.0 / s.scale), scaled(s.full.h, 1.0 / s.scale));
    let s = screens.iter().find(|s| logical(s).contains(r.x, r.y)).or(screens.iter().find(|s| s.primary)).or(screens.first());
    let Some(s) = s else { return (r, 1.0) };
    (rect(s.full.x + scaled(r.x - s.full.x, s.scale), s.full.y + scaled(r.y - s.full.y, s.scale), scaled(r.w, s.scale), scaled(r.h, s.scale)), s.scale)
}

pub fn to_logical(x: i32, y: i32, screens: &[Screen]) -> (i32, i32) {
    match screens.iter().find(|s| s.full.contains(x, y)).or(screens.first()) {
        Some(s) => (s.full.x + scaled(x - s.full.x, 1.0 / s.scale), s.full.y + scaled(y - s.full.y, 1.0 / s.scale)),
        None => (x, y),
    }
}

// ------------------------------------------------------------------ Bureau
/// (hôte, SHELLDLL_DefView, liste d'icônes), si Explorer est présent.
pub fn find_desktop() -> Option<(HWND, HWND, Option<HWND>)> {
    unsafe {
        for class in [w!("Progman"), w!("WorkerW")] {
            let mut host = None;
            while let Ok(h) = FindWindowExW(None, host, class, None) {
                if let Ok(view) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None) {
                    return Some((h, view, FindWindowExW(Some(view), None, w!("SysListView32"), None).ok()));
                }
                host = Some(h);
            }
        }
    }
    None
}

fn read_dword(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let e = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None,
                     Some(&mut v as *mut _ as *mut c_void), Some(&mut n))
    };
    e.is_ok().then_some(v)
}

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";

pub fn visible_virtual_items() -> Vec<String> {
    let key = format!(r"{EXPLORER}\HideDesktopIcons\NewStartPanel");
    VIRTUAL.iter().filter(|v| read_dword(&key, &v.0[2..]).map_or(v.2, |d| d == 0)).map(|v| v.0.to_string()).collect()
}

/// Vrai pendant que l'utilisateur saisit un nom sous une icône du Bureau.
pub fn desktop_renaming() -> bool {
    let Some((_, _, Some(list))) = find_desktop() else { return false };
    unsafe { FindWindowExW(Some(list), None, w!("Edit"), None).is_ok_and(|h| IsWindowVisible(h).as_bool()) }
}

/// Masque la liste d'icônes sans toucher au registre : relancer Explorer suffit à la rétablir.
pub fn set_native_icons(visible: bool) {
    let Some((_, _, Some(list))) = find_desktop() else { return };
    unsafe {
        if IsWindowVisible(list).as_bool() == visible {
            return;
        }
        // Respecter le choix « Afficher les icônes du Bureau » décoché dans Windows.
        if visible && read_dword(&format!(r"{EXPLORER}\Advanced"), "HideIcons") == Some(1) {
            return;
        }
        let _ = ShowWindow(list, if visible { SW_SHOW } else { SW_HIDE });
    }
}

const ZONLY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOSIZE.0 | SWP_NOMOVE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0 | SWP_NOSENDCHANGING.0);

fn topmost(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Fenêtres visibles situées au-dessus du Bureau, de bas en haut.
pub fn above_desktop() -> impl Iterator<Item = HWND> {
    let mut h = find_desktop().map(|d| d.0);
    std::iter::from_fn(move || unsafe {
        loop {
            h = GetWindow(h?, GW_HWNDPREV).ok();
            if IsWindowVisible(h?).as_bool() {
                return h;
            }
        }
    })
}

/// Place les fenêtres juste au-dessus du Bureau, donc sous toutes les applications.
pub fn keep_above_desktop(ours: &[HWND]) {
    if ours.is_empty() || find_desktop().is_none() {
        return;
    }
    let mut above = above_desktop();
    let mut inside = 0;
    let anchor = loop {
        match above.next() {
            Some(h) if ours.contains(&h) => inside += 1,
            other => break other,
        }
    };
    if inside == ours.len() && !ours.iter().any(|h| topmost(*h)) {
        return;
    }
    for h in ours {
        unsafe {
            if topmost(*h) {
                let _ = SetWindowPos(*h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, ZONLY);
            }
            let after = anchor.filter(|a| !topmost(*a)).unwrap_or(HWND_TOP);
            let _ = SetWindowPos(*h, Some(after), 0, 0, 0, 0, ZONLY);
        }
    }
}

pub fn raise_topmost(ours: &[HWND]) {
    for h in ours {
        unsafe { let _ = SetWindowPos(*h, Some(HWND_TOPMOST), 0, 0, 0, 0, ZONLY); }
    }
}

/// Détecte un double-clic sur une partie vide du Bureau, sans crochet souris global.
#[derive(Default)]
pub struct DesktopClicks(Option<(u64, i32, i32)>);

impl DesktopClicks {
    pub fn poll(&mut self) -> bool {
        unsafe {
            if GetAsyncKeyState(VK_LBUTTON.0 as i32) & 1 == 0 {
                return false;
            }
            let (x, y) = cursor();
            let mut buf = [0u16; 64];
            let n = GetClassNameW(WindowFromPoint(POINT { x, y }), &mut buf) as usize;
            if !["Progman", "WorkerW", "SHELLDLL_DefView", "SysListView32"].contains(&String::from_utf16_lossy(&buf[..n]).as_str()) {
                self.0 = None;
                return false;
            }
            let now = GetTickCount64();
            if let Some((t, px, py)) = self.0.take() {
                if now - t <= GetDoubleClickTime() as u64 && (x - px).abs() < 6 && (y - py).abs() < 6 {
                    return !icon_selected();
                }
            }
            self.0 = Some((now, x, y));
            false
        }
    }
}

fn icon_selected() -> bool {
    let Some((_, _, Some(list))) = find_desktop() else { return false };
    unsafe {
        let mut n = 0usize;
        const LVM_GETSELECTEDCOUNT: u32 = 0x1032;
        IsWindowVisible(list).as_bool()
            && (SendMessageTimeoutW(list, LVM_GETSELECTEDCOUNT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut n)).0 == 0 || n > 0)
    }
}

// ------------------------------------------------------------------ apparence
#[repr(C)]
struct AccentPolicy(i32, i32, u32, i32);
#[repr(C)]
struct CompositionData(i32, *mut c_void, usize);

pub fn set_blur(h: HWND, on: bool, radius: f32) {
    unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).unwrap_or_default();
        if let Some(f) = GetProcAddress(user32, PCSTR(c"SetWindowCompositionAttribute".as_ptr() as _)) {
            let f: extern "system" fn(HWND, *mut CompositionData) -> BOOL = std::mem::transmute(f);
            let mut a = AccentPolicy(if on { 3 } else { 0 }, 0, 0, 0);
            let mut d = CompositionData(19, &mut a as *mut _ as _, size_of::<AccentPolicy>());
            let _ = f(h, &mut d);
        }
        let corner = if radius < 1.0 { DWMWCP_DONOTROUND } else if radius < 6.0 { DWMWCP_ROUNDSMALL } else { DWMWCP_ROUND };
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        let none = DWMWA_COLOR_NONE; // pas de liseré système : la zone dessine le sien
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
    }
}

pub fn dark_titlebar(h: HWND, dark: bool) {
    let v = BOOL::from(dark);
    unsafe { let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as _, 4); }
}

/// Menus natifs assortis au thème (fonctions 135 et 136 d'uxtheme, sans nom public).
pub fn dark_menus(dark: bool) {
    unsafe {
        let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let (Some(mode), Some(flush)) = (GetProcAddress(ux, PCSTR(135 as _)), GetProcAddress(ux, PCSTR(136 as _))) {
            let mode: extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
            let flush: extern "system" fn() = std::mem::transmute(flush);
            mode(if dark { 2 } else { 3 });
            flush();
        }
    }
}

// ------------------------------------------------------------------ fichiers
/// À appeler hors de tout emprunt de l'état : Windows peut traiter des messages pendant l'appel.
pub fn shell_execute(path: &str, verb: Option<&str>) -> bool {
    let (file, dir) = (HSTRING::from(path), HSTRING::from(if is_virtual(path) { "" } else { parent(path) }));
    let v = verb.map(HSTRING::from);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: if verb == Some("properties") { SEE_MASK_INVOKEIDLIST } else { 0 } | SEE_MASK_FLAG_NO_UI,
        lpVerb: v.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut i) } {
        Ok(()) => true,
        Err(e) => e.code() == ERROR_CANCELLED.to_hresult(),
    }
}

pub fn show_in_explorer(path: &str) {
    let args = HSTRING::from(format!("/select,\"{path}\""));
    unsafe { ShellExecuteW(None, None, w!("explorer.exe"), &args, None, SW_SHOWNORMAL); }
}

pub fn empty_recycle_bin() {
    std::thread::spawn(|| unsafe { let _ = SHEmptyRecycleBinW(None, None, 0); });
}

#[derive(Clone, Copy)]
pub enum FileOp {
    Move,
    Copy,
    Recycle,
}

/// Opération de l'Explorateur, avec ses dialogues (conflits, progression) et Ctrl+Z.
pub fn file_operation(op: FileOp, paths: &[String], folder: &str) -> std::thread::JoinHandle<bool> {
    let from: Vec<u16> = paths.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]).collect();
    let to: Vec<u16> = folder.encode_utf16().chain([0, 0]).collect();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let (func, extra) = match op {
            FileOp::Move => (FO_MOVE, 0),
            FileOp::Copy => (FO_COPY, 0),
            FileOp::Recycle => (FO_DELETE, FOF_NOCONFIRMATION.0 | FOF_WANTNUKEWARNING.0),
        };
        let mut o = SHFILEOPSTRUCTW { wFunc: func, pFrom: PCWSTR(from.as_ptr()), pTo: PCWSTR(to.as_ptr()),
                                      fFlags: (FOF_ALLOWUNDO.0 | extra) as u16, ..Default::default() };
        let r = SHFileOperationW(&mut o);
        CoUninitialize();
        r == 0
    })
}

/// Vrai si un autre logiciel tient ce fichier ouvert et empêche de le renommer ou de le jeter.
pub fn in_use(path: &str) -> bool {
    unsafe {
        match CreateFileW(&HSTRING::from(path), DELETE.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) {
            Ok(h) => { let _ = CloseHandle(h); false }
            Err(e) => e.code() == ERROR_SHARING_VIOLATION.to_hresult(),
        }
    }
}

/// Noms des logiciels qui utilisent ces fichiers, d'après Windows. Vide s'il ne le sait pas (dossiers).
pub fn users_of(paths: &[String]) -> Vec<String> {
    use windows::Win32::System::RestartManager::*;
    let wide: Vec<HSTRING> = paths.iter().map(HSTRING::from).collect();
    let files: Vec<PCWSTR> = wide.iter().map(|p| PCWSTR(p.as_ptr())).collect();
    let (mut session, mut key) = (0, [0u16; 33]);
    let mut names = vec![];
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())).is_err() {
            return names;
        }
        let mut list = vec![RM_PROCESS_INFO::default(); 16];
        let (mut needed, mut n, mut reasons) = (0, list.len() as u32, 0);
        if RmRegisterResources(session, Some(&files), None, None).is_ok()
            && RmGetList(session, &mut needed, &mut n, Some(list.as_mut_ptr()), &mut reasons).is_ok() {
            for p in &list[..n as usize] {
                let len = p.strAppName.iter().position(|c| *c == 0).unwrap_or(p.strAppName.len());
                let name = String::from_utf16_lossy(&p.strAppName[..len]);
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        let _ = RmEndSession(session);
    }
    names
}

pub fn copy_text(text: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let utf: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, utf.len() * 2) {
                std::ptr::copy_nonoverlapping(utf.as_ptr(), GlobalLock(m) as *mut u16, utf.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(13, Some(HANDLE(m.0)));
            }
            let _ = CloseClipboard();
        }
    }
}

pub fn pick_folder() -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.SetTitle(&HSTRING::from(crate::lang::tr("Dossier à afficher"))).ok()?;
        d.Show(None).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

pub fn known_folder(id: &windows::core::GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

// ------------------------------------------------------------------ surveillance de dossiers
pub struct Watch {
    pub path: String,
    stop: isize,
}

impl Watch {
    /// Envoie `msg` à `target` à chaque changement dans le dossier.
    pub fn new(path: &str, target: HWND, msg: u32) -> Option<Watch> {
        unsafe {
            let stop = CreateEventW(None, true, false, None).ok()?;
            let (p, target, stop_raw) = (HSTRING::from(path), target.0 as isize, stop.0 as isize);
            // Ouverture dans le fil : un partage réseau absent ne doit pas figer l'interface.
            std::thread::spawn(move || {
                let stop = HANDLE(stop_raw as _);
                let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
                if let Ok(h) = FindFirstChangeNotificationW(&p, false, what) {
                    while WaitForMultipleObjects(&[stop, h], false, INFINITE).0 == 1 {
                        let _ = PostMessageW(Some(HWND(target as _)), msg, WPARAM(0), LPARAM(0));
                        if FindNextChangeNotification(h).is_err() {
                            break;
                        }
                    }
                    let _ = FindCloseChangeNotification(h);
                }
                WaitForSingleObject(stop, INFINITE);
                let _ = CloseHandle(stop);
            });
            Some(Watch { path: path.into(), stop: stop_raw })
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { let _ = SetEvent(HANDLE(self.stop as _)); }
    }
}

// ------------------------------------------------------------------ application
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

pub fn autostart_enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, &HSTRING::from(APP_NAME), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    let name = HSTRING::from(APP_NAME);
    unsafe {
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let v: Vec<u16> = format!("\"{exe}\"").encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name);
        }
    }
}

/// Faux si une autre instance tourne déjà.
pub fn single_instance(suffix: &str) -> bool {
    unsafe {
        let r = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{APP_NAME}.instance{suffix}")));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        std::mem::forget(r); // conservé jusqu'à la fin du processus
        first
    }
}

pub fn show_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("Parcelles.show")) }
}

pub fn wake_other_instance() {
    unsafe { let _ = PostMessageW(Some(HWND_BROADCAST), show_message(), WPARAM(0), LPARAM(0)); }
}
