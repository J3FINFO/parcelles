//! Chef d'orchestre : état global, Bureau, zones, actions et menus.
use crate::config::*;
use crate::dialogs::{ask, confirm, warn};
use crate::geometry::Rect;
use crate::gfx::Gfx;
use crate::icons::Icons;
use crate::lang::{self, count, tr, trf};
use crate::menu::Menu;
use crate::organizer::{self, is_virtual, norm, parent, static_tabs};
use crate::overlay::Overlay;
use crate::settings::SettingsWin;
use crate::{skins, transfer, update};
use crate::win::{self, FileOp, Screen, Watch};
use crate::zone::{self, entry, Entry, ZoneWin};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use windows::core::{w, Result, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const MSG_FILES: u32 = WM_APP + 1;
const MSG_ICONS: u32 = WM_APP + 2;
const MSG_TRAY: u32 = WM_APP + 3;
const MSG_PORTAL: u32 = WM_APP + 4;
const MSG_UPDATE: u32 = WM_APP + 5;
const T_TICK: usize = 1;
const T_CLICK: usize = 2;
const T_SAVE: usize = 3;
const T_SYNC: usize = 4;
const T_SCREENS: usize = 5;
const T_UPDATE: usize = 6;
const DAY: u64 = 24 * 3600;
pub const HOTKEYS: [(&str, &str); 2] = [("Ctrl+Alt+P", "Zones au premier plan"), ("Ctrl+Alt+H", "Masquer ou afficher les zones")];
const SORTS: [(&str, &str); 5] = [("manual", "Manuel"), ("name", "Nom"), ("type", "Type"), ("date", "Date de modification"), ("size", "Taille")];

type Listings = Arc<Mutex<Vec<(String, Vec<Entry>)>>>;

/// Résumé d'un rangement qui n'a pas encore eu lieu.
pub struct Preview {
    pub files: usize,
    pub shortcuts: usize,
    pub folders: usize,
    pub files_dir: String,
    pub reserve: String,
    /// Par zone, ses onglets : titre et noms des éléments.
    pub zones: Vec<Vec<(String, Vec<String>)>>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub struct App {
    pub hwnd: HWND,
    pub store: Store,
    pub gfx: Gfx,
    pub icons: Icons,
    pub zones: Vec<ZoneWin>,
    pub settings: Option<SettingsWin>,
    pub settings_dirty: bool,
    pub overlays: Vec<Overlay>,
    pub screens: Vec<Screen>,
    pub hidden: bool,
    pub peeking: bool,
    pub modal: u32,
    pub refused: [bool; 2],
    /// Éléments en cours de glissement depuis une de nos zones.
    pub drag: Option<Vec<String>>,
    queue: VecDeque<Box<dyn FnOnce()>>,
    clicks: win::DesktopClicks,
    watches: Vec<Watch>,
    listings: Listings,
    tip: HWND,
    /// Une action de l'utilisateur vient de ranger des éléments : signaler les refus.
    report: bool,
    /// Éléments que l'utilisateur vient de placer lui-même dans une zone.
    asked: HashSet<String>,
    pub update: update::State,
    /// Réponse du fil qui interroge GitHub : numéro de version, ou None en cas d'échec.
    update_reply: Arc<Mutex<Option<String>>>,
    /// Bureau de remplacement (essais) : le vrai n'est alors ni lu ni modifié.
    fake_desktop: Option<String>,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Accès à l'état. None s'il est déjà emprunté : Windows rappelle parfois nos fenêtres
/// pendant un appel, et ces messages-là peuvent être ignorés sans dommage.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Exécute `f`, redessine, puis lance les actions différées (menus, dialogues) hors emprunt.
pub fn dispatch(f: impl FnOnce(&mut App)) {
    with(|a| {
        f(a);
        a.flush();
    });
    while let Some(act) = with(|a| a.queue.pop_front()).flatten() {
        act();
        with(App::flush);
    }
}

/// Encadre une boucle modale.
pub fn modal<R>(f: impl FnOnce() -> R) -> R {
    with(|a| a.modal += 1);
    let r = f();
    with(|a| a.modal -= 1);
    r
}

pub fn start(store: Store, fake_desktop: Option<String>) -> Result<()> {
    lang::set(&store.settings.language);
    unsafe {
        let class = w!("ParcellesControl");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: win::instance(), lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("Parcelles"), WS_POPUP, 0, 0, 0, 0, None, None, Some(win::instance()), None)?;
        let tip = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, WS_POPUP | WINDOW_STYLE(TTS_NOPREFIX | TTS_ALWAYSTIP), 0, 0, 0, 0,
                                  Some(hwnd), None, Some(win::instance()), None).unwrap_or_default();
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(600)));
        SendMessageW(tip, TTM_ADDTOOLW, None, Some(LPARAM(&tool(hwnd, &mut [0u16]) as *const _ as isize)));
        let refused = [(1, 'P'), (2, 'H')].map(|(i, k)| RegisterHotKey(Some(hwnd), i, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, k as u32).is_err());
        let icons = Icons::new(hwnd, MSG_ICONS, store.icons_dir());
        let app = App {
            hwnd, store, gfx: Gfx::new()?, icons, zones: vec![], settings: None, settings_dirty: false,
            overlays: vec![], screens: win::screens(), hidden: false, peeking: false, modal: 0, refused, drag: None,
            queue: VecDeque::new(), clicks: Default::default(), watches: vec![], listings: Default::default(), tip, report: false, asked: HashSet::new(),
            update: update::State::Idle, update_reply: Default::default(), fake_desktop,
        };
        APP.set(Some(app));
        SetTimer(Some(hwnd), T_TICK, 300, None);
        SetTimer(Some(hwnd), T_CLICK, 40, None);
        SetTimer(Some(hwnd), T_UPDATE, 20_000, None);
    }
    dispatch(|a| {
        a.tray(NIM_ADD);
        a.restyle();
        a.rebuild();
        a.sync();
    });
    Ok(())
}

/// Rend à Windows ses icônes et enregistre. À appeler avant de quitter.
pub fn stop() {
    with(|a| {
        a.native_icons(true);
        a.tray(NIM_DELETE);
        a.save();
    });
    let app = APP.take();
    if let Some(h) = app.as_ref().map(|a| a.hwnd) {
        drop(app);
        unsafe { let _ = DestroyWindow(h); }
    }
}

fn tool(hwnd: HWND, text: &mut [u16]) -> TTTOOLINFOW {
    TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_TRACK | TTF_ABSOLUTE, hwnd, uId: 1, lpszText: PWSTR(text.as_mut_ptr()), ..Default::default() }
}

impl App {
    pub fn defer(&mut self, f: impl FnOnce() + 'static) {
        self.queue.push_back(Box::new(f));
    }

    fn flush(&mut self) {
        for i in 0..self.zones.len() {
            if self.zones[i].dirty {
                self.paint_zone(i);
            }
        }
        if std::mem::take(&mut self.settings_dirty) {
            self.paint_settings();
        }
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), id, ms, None); }
    }
    pub fn save_soon(&self) {
        self.timer(T_SAVE, 400);
    }
    pub fn sync_soon(&self) {
        self.timer(T_SYNC, 300);
    }
    fn save(&mut self) {
        if let Err(e) = self.store.save() {
            self.defer(move || warn(&trf("Impossible d'enregistrer la configuration : {}", &e.to_string())));
        }
    }
    /// À appeler après toute modification des zones ou des règles.
    pub fn commit(&mut self) {
        self.save_soon();
        self.settings_dirty = true;
    }

    fn tray(&self, action: NOTIFY_ICON_MESSAGE) {
        if self.fake_desktop.is_some() && cfg!(test) {
            return;
        }
        unsafe {
            let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1,
                                          uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: MSG_TRAY,
                                          hIcon: LoadIconW(Some(win::instance()), PCWSTR(1 as _)).unwrap_or_default(), ..Default::default() };
            APP_NAME.encode_utf16().enumerate().for_each(|(i, c)| d.szTip[i] = c);
            let _ = Shell_NotifyIconW(action, &d);
        }
    }

    /// Cherche une nouvelle version, sans bloquer l'interface.
    pub fn check_update(&mut self) {
        if self.update == update::State::Checking || cfg!(test) {
            return;
        }
        self.update = update::State::Checking;
        self.settings_dirty = true;
        let (reply, hwnd) = (self.update_reply.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            *reply.lock().unwrap_or_else(|e| e.into_inner()) = update::latest();
            unsafe { let _ = PostMessageW(Some(HWND(hwnd as _)), MSG_UPDATE, WPARAM(0), LPARAM(0)); }
        });
    }

    fn check_update_if_due(&mut self) {
        self.timer(T_UPDATE, 3_600_000);
        let s = &self.store.settings;
        // Une date dans le futur (horloge déréglée) compte comme dépassée.
        if s.check_updates && self.fake_desktop.is_none() && !(s.last_check..s.last_check.saturating_add(DAY)).contains(&now()) {
            self.check_update();
        }
    }

    fn update_ready(&mut self) {
        let tag = self.update_reply.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.update_found(tag);
    }

    /// Retient le numéro publié et signale une nouvelle version, une seule fois. Renvoie vrai si elle est signalée.
    pub fn update_found(&mut self, tag: Option<String>) -> bool {
        self.settings_dirty = true;
        let Some(tag) = tag else {
            self.update = update::State::Failed;
            return false;
        };
        self.update = update::State::Done;
        let s = &mut self.store.settings;
        (s.last_check, s.latest) = (now(), tag);
        let new = update::available(&s.latest).filter(|v| *v != s.notified);
        if let Some(v) = &new {
            s.notified = v.clone();
            self.notify(&trf("La version {} est disponible", v), tr("Cliquez ici pour la télécharger."));
        }
        self.commit();
        new.is_some()
    }

    fn notify(&self, title: &str, text: &str) {
        if cfg!(test) {
            return;
        }
        unsafe {
            let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_INFO, dwInfoFlags: NIIF_INFO, ..Default::default() };
            title.encode_utf16().take(63).enumerate().for_each(|(i, c)| d.szInfoTitle[i] = c);
            text.encode_utf16().take(255).enumerate().for_each(|(i, c)| d.szInfo[i] = c);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    pub fn show_tip(&mut self, text: &str) {
        let (x, y) = win::cursor();
        let mut utf: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let t = tool(self.hwnd, &mut utf);
        unsafe {
            let p = Some(LPARAM(&t as *const _ as isize));
            let _ = SetWindowTheme(self.tip, if self.store.settings.theme == "light" { w!("Explorer") } else { w!("DarkMode_Explorer") }, None);
            SendMessageW(self.tip, TTM_UPDATETIPTEXTW, None, p);
            SendMessageW(self.tip, TTM_TRACKPOSITION, None, Some(LPARAM(((y + 20) as isize) << 16 | ((x + 12) as isize & 0xffff))));
            SendMessageW(self.tip, TTM_TRACKACTIVATE, Some(WPARAM(1)), p);
        }
    }
    pub fn hide_tip(&mut self) {
        let t = tool(self.hwnd, &mut [0]);
        unsafe { SendMessageW(self.tip, TTM_TRACKACTIVATE, Some(WPARAM(0)), Some(LPARAM(&t as *const _ as isize))); }
    }

    // ------------------------------------------------------------ Bureau
    pub fn desktop_dirs(&self) -> Vec<String> {
        match &self.fake_desktop {
            Some(d) => vec![d.clone()],
            None => [FOLDERID_Desktop, FOLDERID_PublicDesktop].iter().filter_map(win::known_folder).filter(|d| Path::new(d).is_dir()).collect(),
        }
    }

    pub fn desktop_items(&self) -> std::io::Result<Vec<String>> {
        let mut v = if self.fake_desktop.is_some() { vec![] } else { win::visible_virtual_items() };
        for d in self.desktop_dirs() {
            v.extend(organizer::list_folder(&d)?);
        }
        Ok(v)
    }

    /// Bureau, raccourcis et fichiers déjà rangés dans les zones.
    fn all_items(&self) -> std::io::Result<Vec<String>> {
        let mut v = self.desktop_items()?;
        for d in self.own_dirs() {
            v.extend(organizer::list_folder(&d).unwrap_or_default().into_iter().filter(|p| Path::new(p).is_file()));
        }
        Ok(v)
    }

    /// Dossier des fichiers rangés dans les zones : « Documents\Parcelles ».
    pub fn files_dir(&self) -> Option<String> {
        if self.fake_desktop.is_some() {
            return Some(format!("{}\\Fichiers", parent(&self.store.reserve())));
        }
        win::known_folder(&FOLDERID_Documents).map(|d| format!("{}\\{}", d.trim_end_matches('\\'), crate::config::APP_NAME))
    }

    /// Dossiers où Parcelles garde ce qui a quitté le Bureau.
    fn own_dirs(&self) -> Vec<String> {
        [self.store.reserve()].into_iter().chain(self.files_dir()).collect()
    }

    pub fn sync(&mut self) {
        // Déplacer ou reclasser maintenant ferait échouer le renommage en cours sur le Bureau.
        if self.fake_desktop.is_none() && win::desktop_renaming() {
            self.timer(T_SYNC, 1500);
            return;
        }
        let Ok(mut items) = self.desktop_items() else {
            self.timer(T_SYNC, 2000); // Bureau momentanément illisible : ne rien retirer
            return;
        };
        let dirs = self.desktop_dirs();
        let (reserve, files) = (self.store.reserve(), self.files_dir());
        let (now, asked) = (std::mem::take(&mut self.report), std::mem::take(&mut self.asked));
        let Store { zones, rules, free, moved, origins, settings, .. } = &mut self.store;
        // Avant tout classement, sinon les règles reprendraient aussitôt ce qui vient d'être retiré.
        let back = transfer::release_files(zones, moved, &dirs, origins);
        let mut changed = !back.is_empty();
        items.extend(back.iter().cloned());
        free.extend(back);
        changed |= organizer::reconcile(zones, rules, free, &items, &dirs, settings.hide_native);
        let done = transfer::collect(zones, &dirs, &reserve, files.as_deref(), now, &asked);
        let back = transfer::release(zones, &dirs, &reserve, origins);
        changed |= !done.moved.is_empty() || !back.is_empty();
        origins.extend(done.moved.iter().map(|(from, to)| (norm(to), from.clone())));
        free.extend(back);
        if let Some(f) = &files {
            let new = transfer::newcomers(zones, moved, f);
            changed |= organizer::adopt(zones, rules, new);
            let list = transfer::tracked(zones, moved, f);
            changed |= list != *moved;
            *moved = list;
        }
        if changed {
            origins.retain(|p, _| Path::new(p).exists());
        }
        // Un fichier ouvert n'a pas pu revenir sur le Bureau : nouvel essai plus tard.
        let waiting = done.waiting || !transfer::stranded(zones, moved, &reserve).is_empty();
        if changed {
            self.commit();
        }
        if waiting {
            self.timer(T_SYNC, 30_000);
        }
        if now && !done.refused.is_empty() {
            self.defer(move || warn(&trf("Ces éléments, protégés par Windows ou ouverts dans un logiciel, restent aussi sur le Bureau : {}.", &done.refused.join(", "))));
        }
        self.rebuild();
    }

    fn native_icons(&self, visible: bool) {
        if self.fake_desktop.is_none() {
            win::set_native_icons(visible);
        }
    }

    fn tick(&mut self) {
        self.native_icons(!(self.store.settings.hide_native || self.hidden));
        if !self.hidden && !self.peeking {
            win::keep_above_desktop(&self.handles());
        }
    }

    pub fn watch_folders(&mut self) {
        let mut want: HashSet<String> = self.desktop_dirs().into_iter().collect();
        want.extend(self.own_dirs().into_iter().filter(|d| Path::new(d).is_dir()));
        for w in &self.zones {
            if let Some(z) = self.store.zone(&w.id).filter(|z| z.tab().is_portal()) {
                want.insert(w.folder(z).to_string());
            }
        }
        self.watches.retain(|w| want.remove(&w.path));
        self.watches.extend(want.iter().filter_map(|p| Watch::new(p, self.hwnd, MSG_FILES)));
    }

    // ------------------------------------------------------------ fenêtres
    pub fn handles(&self) -> Vec<HWND> {
        self.zones.iter().map(|z| z.hwnd).collect()
    }
    pub fn work_areas(&self) -> Vec<Rect> {
        self.screens.iter().map(|s| s.work).collect()
    }
    pub fn other_rects(&self, i: usize) -> Vec<Rect> {
        self.zones.iter().enumerate().filter(|(n, _)| *n != i).map(|(_, z)| z.rect()).collect()
    }

    /// Aligne les fenêtres sur le modèle : crée, supprime et actualise.
    pub fn rebuild(&mut self) {
        let store = &self.store;
        self.zones.retain(|w| store.zone(&w.id).is_some());
        let missing: Vec<String> = store.zones.iter().map(|z| z.id.clone()).filter(|id| !self.zones.iter().any(|w| w.id == *id)).collect();
        for id in missing {
            let Some(w) = zone::create(&id) else { continue };
            let k = skins::current(&self.store.settings);
            win::set_blur(w.hwnd, self.store.settings.blur && k.can_blur(), k.radius);
            self.zones.push(w);
            let i = self.zones.len() - 1;
            self.place(i);
            self.paint_zone(i);
            if !self.hidden {
                unsafe { let _ = ShowWindow(self.zones[i].hwnd, SW_SHOWNOACTIVATE); }
            }
        }
        (0..self.zones.len()).for_each(|i| self.refresh(i));
        self.warm_tabs();
        self.watch_folders();
        self.tick();
    }

    /// Précharge les icônes des onglets inactifs, pour qu'ils s'ouvrent sans attente.
    fn warm_tabs(&mut self) {
        let App { store, zones, icons, .. } = self;
        let size = store.settings.icon_size as f32;
        icons.warm(zones.iter().filter_map(|w| Some((w, store.zone(&w.id)?))).flat_map(|(w, z)| {
            z.tabs.iter().enumerate().filter(|(n, t)| *n != z.active && !t.is_portal())
                .flat_map(move |(_, t)| t.items.iter().map(move |p| (p.clone(), w.icon_px(t, size))))
        }));
    }

    pub fn refresh(&mut self, i: usize) {
        let z = self.model(i);
        let t = z.tab();
        if t.is_portal() {
            let (folder, out, hwnd) = (self.zones[i].folder(z).to_string(), self.listings.clone(), self.hwnd.0 as isize);
            // Hors du fil d'interface : un partage réseau peut être lent.
            std::thread::spawn(move || {
                let v = organizer::list_folder(&folder).unwrap_or_default().iter().map(|p| entry(p)).collect();
                out.lock().unwrap().push((folder, v));
                unsafe { let _ = PostMessageW(Some(HWND(hwnd as _)), MSG_PORTAL, WPARAM(0), LPARAM(0)); }
            });
        } else {
            let (v, sort) = (t.items.iter().map(|p| entry(p)).collect(), t.sort.clone());
            self.zones[i].set_entries(v, &sort);
        }
        self.zones[i].dirty = true;
    }

    fn portals_ready(&mut self) {
        let done = std::mem::take(&mut *self.listings.lock().unwrap());
        for (folder, v) in done {
            for i in 0..self.zones.len() {
                let z = self.model(i);
                if z.tab().is_portal() && self.zones[i].folder(z) == folder {
                    let sort = if z.tab().sort == "manual" { "name".to_string() } else { z.tab().sort.clone() };
                    self.zones[i].set_entries(v.clone(), &sort);
                }
            }
        }
    }

    /// Applique les réglages d'apparence.
    pub fn restyle(&mut self) {
        let dark = self.store.settings.theme != "light";
        win::dark_menus(dark);
        let k = skins::current(&self.store.settings);
        for z in &mut self.zones {
            win::set_blur(z.hwnd, self.store.settings.blur && k.can_blur(), k.radius);
            z.dirty = true;
        }
        if let Some(s) = &self.settings {
            win::dark_titlebar(s.hwnd, dark);
        }
        self.commit();
    }

    /// Change de langue (vide : celle de Windows). Les onglets créés par le rangement automatique
    /// et gardés sous leur nom d'origine suivent ; ceux que l'utilisateur a nommés ne changent pas.
    pub fn set_language(&mut self, code: &str) {
        let known = organizer::auto_titles();
        let keys: Vec<Option<&str>> = self.store.zones.iter().flat_map(|z| &z.tabs)
            .map(|t| if t.is_portal() { None } else { lang::key_of(&t.title, &known) }).collect();
        lang::set(code);
        self.store.settings.language = code.into();
        for (t, key) in self.store.zones.iter_mut().flat_map(|z| z.tabs.iter_mut()).zip(keys) {
            if let Some(k) = key {
                t.title = tr(k).into();
            }
        }
        if let Some(s) = &self.settings {
            crate::settings::set_title(s.hwnd);
        }
        self.settings_dirty = true;
        self.commit();
        self.rebuild();
    }

    /// Applique un skin (vide : habillage d'origine). Opacité, flou et couleur restent réglables ensuite.
    pub fn set_skin(&mut self, name: &str) {
        let s = &mut self.store.settings;
        s.skin = name.into();
        if let Some(k) = skins::find(name) {
            s.theme = if k.dark { "dark" } else { "light" }.into();
            (s.accent, s.opacity, s.blur) = (k.accent.into(), k.opacity, k.blur);
            // Les couleurs propres aux zones jureraient avec celles du skin.
            self.store.zones.iter_mut().for_each(|z| z.accent.clear());
        } else {
            let d = Settings::default();
            (s.accent, s.opacity, s.blur) = (d.accent, d.opacity, d.blur);
        }
        self.restyle();
    }

    pub fn set_hide_native(&mut self, on: bool) {
        if on {
            self.shelter_folders();
        }
        self.store.settings.hide_native = on;
        self.commit();
        self.sync();
    }

    /// Icônes de Windows masquées, les dossiers du Bureau seraient invisibles : il leur faut une zone.
    fn shelter_folders(&mut self) {
        let Ok(items) = self.desktop_items() else { return };
        let ids: Vec<String> = static_tabs(&mut self.store.zones).map(|t| t.id.clone()).collect();
        let placed: HashSet<String> = static_tabs(&mut self.store.zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).collect();
        if self.store.rules.iter().any(|r| r.category == organizer::FOLDERS && ids.contains(&r.tab_id))
            || !items.iter().any(|p| !placed.contains(&norm(p)) && organizer::classify(p).0 == organizer::FOLDERS) {
            return;
        }
        let Some(s) = self.screens.iter().find(|s| s.primary) else { return };
        let tab = Tab { sort: "name".into(), ..Tab::named(tr(organizer::FOLDERS)) };
        self.store.rules.push(Rule { category: organizer::FOLDERS.into(), pattern: String::new(), tab_id: tab.id.clone() });
        let x = s.full.x + (((s.work.x + s.work.w - s.full.x) as f32 / s.scale) as i32 - 440).max(20);
        let y = s.full.y + ((s.work.y - s.full.y) as f32 / s.scale) as i32 + 20;
        self.store.zones.push(Zone { x, y, w: 420, h: 480, tabs: vec![tab], ..Default::default() });
    }

    pub fn toggle_hidden(&mut self) {
        self.hidden = !self.hidden;
        self.peeking = false;
        for z in &self.zones {
            unsafe { let _ = ShowWindow(z.hwnd, if self.hidden { SW_HIDE } else { SW_SHOWNOACTIVATE }); }
        }
        self.tick();
    }

    pub fn toggle_peek(&mut self) {
        if self.hidden {
            self.toggle_hidden();
        }
        self.peeking = !self.peeking;
        if self.peeking { win::raise_topmost(&self.handles()) } else { self.tick() }
    }

    // ------------------------------------------------------------ zones
    pub fn add_zone(&mut self, z: Zone) {
        self.store.zones.push(z);
        self.commit();
        self.rebuild();
    }

    pub fn find_tab(&mut self, tab: &str) -> Option<&mut Tab> {
        self.store.zones.iter_mut().flat_map(|z| z.tabs.iter_mut()).find(|t| t.id == tab)
    }

    pub fn remove_tab(&mut self, tab: &str) {
        for z in &mut self.store.zones {
            z.tabs.retain(|t| t.id != tab);
            z.active = z.active.min(z.tabs.len().saturating_sub(1));
        }
        self.store.zones.retain(|z| !z.tabs.is_empty());
        self.store.rules.retain(|r| r.tab_id != tab);
        self.commit();
        self.rebuild();
        self.sync();
    }

    /// Ajoute les onglets de `from` à la zone `to`.
    pub fn merge(&mut self, from: &str, to: &str) {
        let Some(i) = self.store.zones.iter().position(|z| z.id == from).filter(|_| from != to && self.store.zone(to).is_some()) else { return };
        let z = self.store.zones.remove(i);
        let t = self.store.zone_mut(to).unwrap();
        t.active = t.tabs.len();
        t.tabs.extend(z.tabs);
        self.commit();
        self.rebuild();
    }

    pub fn detach(&mut self, zone: &str, tab: usize) {
        let Some(z) = self.store.zone_mut(zone).filter(|z| z.tabs.len() > 1 && tab < z.tabs.len()) else { return };
        let t = z.tabs.remove(tab);
        z.active = z.active.min(z.tabs.len() - 1);
        let new = Zone { x: z.x + 40, y: z.y + 40, w: z.w, h: z.h, accent: z.accent.clone(), tabs: vec![t], ..Default::default() };
        self.add_zone(new);
    }

    /// Zones et règles que créerait un rangement automatique, sans rien toucher.
    fn layout(&self) -> Option<(Vec<Zone>, Vec<Rule>)> {
        let (items, s) = (self.all_items().ok()?, self.screens.iter().find(|s| s.primary)?);
        let k = |v: i32| (v as f32 / s.scale) as i32;
        let area = (s.full.x + k(s.work.x - s.full.x), s.full.y + k(s.work.y - s.full.y), k(s.work.w), k(s.work.h));
        Some(organizer::auto_layout(&items, area, self.store.settings.icon_size))
    }

    /// Ce que ferait « Ranger », à montrer avant de déplacer quoi que ce soit.
    pub fn preview(&self) -> Option<Preview> {
        let (mut zones, _) = self.layout()?;
        let dirs: Vec<String> = self.desktop_dirs().iter().map(|d| norm(d)).collect();
        let on_desktop = |p: &str| dirs.contains(&norm(parent(p)));
        let (shortcuts, files): (Vec<String>, Vec<String>) = static_tabs(&mut zones).flat_map(|t| t.items.clone())
            .filter(|p| on_desktop(p) && Path::new(p).is_file()).partition(|p| transfer::is_shortcut(p));
        let folders = self.desktop_items().ok()?.iter().filter(|p| on_desktop(p) && Path::new(p.as_str()).is_dir()).count();
        let names = |t: &Tab| {
            let mut v: Vec<String> = t.items.iter().map(|p| organizer::display_name(p)).collect();
            v.sort_by_key(|n| n.to_lowercase());
            v
        };
        Some(Preview { files: files.len(), shortcuts: shortcuts.len(), folders, files_dir: self.files_dir().unwrap_or_default(), reserve: self.store.reserve(),
                       zones: zones.iter().map(|z| z.tabs.iter().map(|t| (t.title.clone(), names(t))).collect()).collect() })
    }

    pub fn organize(&mut self) {
        let Some((mut zones, rules)) = self.layout() else { return };
        self.store.take_snapshot("Avant rangement automatique", true);
        self.store.remember();
        for z in &mut self.store.zones {
            z.tabs.retain(Tab::is_portal);
            z.active = 0;
        }
        if skins::find(&self.store.settings.skin).is_some() {
            zones.iter_mut().for_each(|z| z.accent.clear());
        }
        zones.extend(self.store.zones.drain(..).filter(|z| !z.tabs.is_empty()));
        (self.store.zones, self.store.rules) = (zones, rules);
        self.store.free.clear();
        // Les dossiers restent sur le Bureau : ses icônes doivent être visibles.
        self.store.settings.hide_native = false;
        self.report = true;
        self.commit();
        self.sync();
    }

    pub fn apply_rules(&mut self) {
        let Ok(items) = self.all_items() else { return };
        self.store.take_snapshot("Avant application des règles", true);
        self.store.remember();
        organizer::apply_rules(&mut self.store.zones, &self.store.rules, &items);
        self.store.free.clear();
        self.report = true;
        self.commit();
        self.sync();
    }

    pub fn restore(&mut self, index: usize) {
        let Some(s) = self.store.snapshots.get(index).cloned() else { return };
        self.store.restore_snapshot(s);
        self.store.undo = None;
        self.reload();
    }

    /// Les zones viennent d'être remplacées en bloc : retrouve leurs éléments et recrée les fenêtres.
    fn reload(&mut self) {
        let places: Vec<String> = self.own_dirs().into_iter().chain(self.desktop_dirs()).collect();
        let before: HashSet<String> = static_tabs(&mut self.store.zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).collect();
        transfer::relink(&mut self.store.zones, &places);
        // Un dossier retrouvé sur le Bureau avait été rangé là par l'utilisateur : il y retourne.
        self.asked = static_tabs(&mut self.store.zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).filter(|p| !before.contains(p)).collect();
        self.report = true;
        self.commit();
        self.zones.clear();
        self.rebuild();
        self.sync();
    }

    /// Annule le dernier rangement : `sync` rend au Bureau ce qui n'est plus dans aucune zone.
    pub fn undo(&mut self) {
        let Some(u) = self.store.undo.take() else { return };
        self.store.take_snapshot("Avant annulation", true);
        (self.store.zones, self.store.rules, self.store.free) = (u.zones, u.rules, u.free);
        self.store.settings.hide_native = u.hide_native;
        // Ce qui se trouvait déjà dans « Documents\Parcelles » sans venir du Bureau y reste.
        let origins = &self.store.origins;
        self.store.moved.retain(|p| origins.contains_key(&norm(p)) || u.moved.contains(p));
        self.reload();
        self.report_stranded();
    }

    /// Vide les zones sur le Bureau. Seules restent celles qui affichent un dossier.
    pub fn put_back(&mut self) {
        self.store.take_snapshot("Avant retour sur le Bureau", true);
        self.store.undo = None;
        for z in &mut self.store.zones {
            z.tabs.retain(Tab::is_portal);
            z.active = 0;
        }
        self.store.zones.retain(|z| !z.tabs.is_empty());
        self.store.rules.clear();
        // Sinon tout élément du Bureau serait aussitôt repris par une zone.
        self.store.settings.hide_native = false;
        self.commit();
        self.sync();
        self.report_stranded();
    }

    pub fn stranded(&mut self) -> Vec<String> {
        let reserve = self.store.reserve();
        transfer::stranded(&mut self.store.zones, &self.store.moved, &reserve)
    }

    fn report_stranded(&mut self) {
        let names: Vec<String> = self.stranded().iter().map(|p| organizer::display_name(p)).collect();
        if !names.is_empty() && !cfg!(test) {
            self.defer(move || warn(&trf("Ces éléments n'ont pas encore pu revenir sur le Bureau, sans doute parce qu'ils sont ouverts dans un logiciel : {}. Parcelles réessaiera.", &names.join(", "))));
        }
    }

    /// Nombre d'éléments que « Appliquer » retirerait du Bureau.
    fn leaving_by_rules(&mut self) -> usize {
        let dirs: Vec<String> = self.desktop_dirs().iter().map(|d| norm(d)).collect();
        let items = self.desktop_items().unwrap_or_default();
        let Store { zones, rules, .. } = &mut self.store;
        items.iter().filter(|p| dirs.contains(&norm(parent(p))) && Path::new(p.as_str()).is_file() && organizer::target_of(zones, rules, p).is_some()).count()
    }

    // ------------------------------------------------------------ éléments
    /// Range des chemins dans un onglet, en les retirant de tous les autres.
    pub fn assign(&mut self, paths: &[String], tab: &str, row: Option<usize>) {
        let mut keys = HashSet::new();
        let paths: Vec<String> = paths.iter().filter(|p| keys.insert(norm(p))).cloned().collect();
        let Some(t) = self.find_tab(tab) else { return };
        let row = row.unwrap_or(t.items.len()).min(t.items.len());
        let row = row - t.items[..row].iter().filter(|p| keys.contains(&norm(p))).count();
        static_tabs(&mut self.store.zones).for_each(|t| t.items.retain(|p| !keys.contains(&norm(p))));
        self.find_tab(tab).unwrap().items.splice(row..row, paths);
        // Un dossier ne quitte le Bureau que s'il est placé ici par l'utilisateur, jamais par une règle.
        self.asked = keys;
        self.report = true;
        self.commit();
        self.sync();
    }

    pub fn drop_paths(&mut self, i: usize, paths: Vec<String>, row: Option<usize>, copy: bool) {
        self.zones[i].dirty = true;
        let z = self.model(i);
        let t = z.tab();
        if !t.is_portal() {
            let (id, row) = (t.id.clone(), row.filter(|_| t.sort == "manual"));
            if !paths.is_empty() {
                self.assign(&paths, &id, row);
            }
            return;
        }
        let folder = self.zones[i].folder(z).to_string();
        let paths: Vec<String> = paths.into_iter()
            .filter(|p| !is_virtual(p) && norm(parent(p)) != norm(&folder) && norm(p) != norm(&folder)).collect();
        if paths.is_empty() {
            return;
        }
        // Comme l'Explorateur : déplacer sur le même disque, copier sinon.
        let drive = |p: &str| if p.starts_with("\\\\") { p.split('\\').take(4).collect::<Vec<_>>().join("\\").to_lowercase() }
                              else { p.chars().take(2).collect::<String>().to_lowercase() };
        let same = paths.iter().all(|p| drive(p) == drive(&folder));
        win::file_operation(if same && !copy { FileOp::Move } else { FileOp::Copy }, &paths, &folder);
    }

    pub fn open_entry(&mut self, i: usize, e: Entry, verb: Option<&'static str>) {
        if e.is_dir && verb.is_none() && self.model(i).tab().is_portal() {
            self.navigate(i, e.path);
            return;
        }
        if self.peeking && verb != Some("properties") {
            self.toggle_peek();
        }
        self.defer(move || if !win::shell_execute(&e.path, verb) {
            warn(&trf("Impossible d'ouvrir « {} ».", &e.name));
        });
    }

    pub fn rename(&mut self, e: &Entry, name: &str) -> std::result::Result<(), String> {
        let ext = organizer::file_name(&e.path).strip_prefix(e.name.as_str()).unwrap_or("");
        let name = if ext.is_empty() && !e.is_dir { organizer::keep_extension(&e.path, name) } else { name.to_string() };
        let new = format!("{}\\{name}{ext}", parent(&e.path).trim_end_matches('\\'));
        let failed = |why: &str| trf("Renommage impossible : {}.", why);
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(failed(tr("caractère interdit dans le nom")));
        }
        if Path::new(&new).exists() && norm(&new) != norm(&e.path) {
            return Err(failed(tr("ce nom est déjà utilisé")));
        }
        std::fs::rename(&e.path, &new).map_err(|err| match err.raw_os_error().map(|c| WIN32_ERROR(c as u32)) {
            Some(ERROR_SHARING_VIOLATION) => busy(&[e.path.clone()]),
            // Un dossier dont le contenu est ouvert répond « accès refusé ».
            Some(ERROR_ACCESS_DENIED) if e.is_dir => busy(&[e.path.clone()]),
            Some(ERROR_ACCESS_DENIED) => trf("Windows refuse cette modification, faute de droits suffisants : {}.", &e.name),
            _ => failed(&err.to_string()),
        })?;
        let old = norm(&e.path);
        static_tabs(&mut self.store.zones).flat_map(|t| t.items.iter_mut()).filter(|p| norm(p) == old).for_each(|p| *p = new.clone());
        self.commit();
        self.sync();
        Ok(())
    }
}

// ---------------------------------------------------------------- actions avec dialogue
pub fn new_portal(zone: Option<String>) {
    let Some(folder) = modal(win::pick_folder) else { return };
    dispatch(|a| {
        let tab = Tab { kind: "portal".into(), sort: "name".into(), path: folder.clone(), ..Tab::named(&organizer::display_name(&folder)) };
        match zone.and_then(|id| a.store.zone_mut(&id)) {
            Some(z) => {
                z.tabs.push(tab);
                z.active = z.tabs.len() - 1;
                a.commit();
                a.rebuild();
            }
            None => {
                let n = 30 * (a.store.zones.len() as i32 % 8);
                a.add_zone(Zone { x: 120 + n, y: 120 + n, w: 420, h: 340, tabs: vec![tab], ..Default::default() });
            }
        }
    });
}

/// Explique ce qui empêche de modifier des éléments ouverts, en nommant les logiciels si Windows les connaît.
fn busy(paths: &[String]) -> String {
    let names: Vec<String> = paths.iter().map(|p| organizer::display_name(p)).collect();
    let apps = win::users_of(paths);
    let advice = if apps.is_empty() { tr("Fermez les fichiers et les fenêtres concernés, puis réessayez.").to_string() }
                 else { trf("Fermez d'abord {}, puis réessayez.", &apps.join(", ")) };
    trf("Ouverts dans un logiciel : {}.", &names.join(", ")) + " " + &advice
}

/// Met à la corbeille ce qui peut l'être et explique le reste.
fn recycle(paths: Vec<String>) {
    let (locked, free): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| win::in_use(p));
    if !free.is_empty() {
        win::file_operation(FileOp::Recycle, &free, "");
    }
    if !locked.is_empty() {
        warn(&busy(&locked));
    }
}

pub fn confirm_undo() {
    if confirm(tr("Annuler le dernier rangement"), tr("Les zones et les règles créées depuis seront remplacées. Elles restent récupérables dans « Dispositions »."), tr("Rétablir")) {
        dispatch(App::undo);
    }
}

pub fn confirm_put_back() {
    if confirm(tr("Tout remettre sur le Bureau"), tr("Remettre sur le Bureau tout ce que contiennent les zones, puis supprimer ces zones ?"), tr("Tout remettre")) {
        dispatch(App::put_back);
    }
}

pub fn confirm_rules() {
    let n = with(App::leaving_by_rules).unwrap_or(0);
    let text = format!("{}\n\n{}", count(n, "{} élément quittera le Bureau.", "{} éléments quitteront le Bureau."), tr("Rien n'est effacé, et vous pourrez annuler."));
    if n == 0 || confirm(tr("Appliquer aux éléments présents"), &text, tr("Appliquer")) {
        dispatch(App::apply_rules);
    }
}

pub fn open_download() {
    win::shell_execute(update::PAGE, None);
}

pub fn confirm_remove(tab: String) {
    let Some(Some((t, native))) = with(|a| { let n = a.store.settings.hide_native; a.find_tab(&tab).map(|t| (t.clone(), n)) }) else { return };
    let mut text = format!("{}\n\n{}", trf("Supprimer « {} » ?", &t.title), tr("Aucun fichier n'est effacé."));
    if !t.is_portal() && !t.items.is_empty() {
        text += " ";
        text += if native { tr("Ses éléments rejoindront une autre zone.") } else { tr("Ce qui a quitté le Bureau y revient.") };
    }
    if confirm(tr("Supprimer"), &text, tr("Supprimer")) {
        dispatch(|a| a.remove_tab(&tab));
    }
}

fn rename_tab(tab: String) {
    let Some(Some(old)) = with(|a| a.find_tab(&tab).map(|t| t.title.clone())) else { return };
    if let Some(n) = ask(tr("Renommer"), tr("Nouveau nom"), &old) {
        dispatch(|a| {
            if let Some(t) = a.find_tab(&tab) {
                t.title = n;
            }
            a.zones.iter_mut().for_each(|z| z.dirty = true);
            a.commit();
        });
    }
}

pub fn quit() {
    unsafe { PostQuitMessage(0) }
}

fn tray_menu() {
    let Some((peek, hidden)) = with(|a| (a.peeking, a.hidden)) else { return };
    let m = Menu::new();
    m.item(tr("Tracer une zone…"), || dispatch(App::draw_zone));
    m.item(tr("Afficher un dossier dans une zone…"), || new_portal(None));
    m.separator();
    m.check(&format!("{}\tCtrl+Alt+P", tr("Zones au premier plan")), peek, || dispatch(App::toggle_peek));
    m.check(&format!("{}\tCtrl+Alt+H", tr("Masquer les zones")), hidden, || dispatch(App::toggle_hidden));
    m.separator();
    m.item(tr("Réglages…"), || dispatch(App::open_settings));
    m.item(tr("Quitter"), quit);
    m.popup(win::cursor());
}

pub fn zone_menu(id: &str, tab: usize, pos: (i32, i32)) {
    let Some(Some((z, others, folder))) = with(|a| {
        let i = a.zones.iter().position(|z| z.id == id)?;
        let z = a.model(i).clone();
        let folder = if tab == z.active { a.zones[i].folder(&z).to_string() } else { z.tabs.get(tab)?.path.clone() };
        let others: Vec<(String, String)> = a.store.zones.iter().filter(|o| o.id != id).map(|o| (o.id.clone(), o.tab().title.clone())).collect();
        Some((z, others, folder))
    }) else { return };
    let t = z.tabs[tab].clone();
    let (zid, tid) = (z.id.clone(), t.id.clone());
    // Modifie l'onglet ou la zone, puis actualise.
    let on_tab = |f: Box<dyn FnOnce(&mut Tab)>| { let tid = tid.clone(); move || dispatch(|a| { if let Some(t) = a.find_tab(&tid) { f(t) } a.commit(); a.rebuild(); }) };
    let on_zone = |f: Box<dyn FnOnce(&mut Zone)>| { let zid = zid.clone(); move || dispatch(|a| { if let Some(z) = a.store.zone_mut(&zid) { f(z) } a.commit(); a.rebuild(); }) };
    let m = Menu::new();
    m.item(tr("Renommer…"), { let t = tid.clone(); || rename_tab(t) });
    if t.is_portal() {
        m.item(tr("Ouvrir dans l'Explorateur"), move || { win::shell_execute(&folder, None); });
    }
    let s = m.sub(tr("Affichage"));
    for (v, l) in [("icons", tr("Icônes")), ("list", tr("Liste"))] {
        s.radio(l, t.view == v, on_tab(Box::new(move |t| t.view = v.into())));
    }
    let s = m.sub(tr("Trier par"));
    for (v, l) in &SORTS[t.is_portal() as usize..] {
        s.radio(tr(l), t.sort == *v, on_tab(Box::new(move |t| t.sort = v.to_string())));
    }
    let s = m.sub(tr("Couleur"));
    for (v, l) in [("", "Couleur générale")].iter().chain(&ACCENTS) {
        s.radio(tr(l), z.accent == *v, on_zone(Box::new(move |z| z.accent = v.to_string())));
    }
    m.check(tr("Verrouiller la position"), z.locked, on_zone(Box::new(|z| z.locked = !z.locked)));
    if !t.is_portal() {
        let (tid, on) = (tid.clone(), !t.catch_all);
        m.check(tr("Recevoir les éléments non classés"), t.catch_all, move || dispatch(|a| {
            static_tabs(&mut a.store.zones).for_each(|t| t.catch_all = on && t.id == tid);
            a.commit();
        }));
    }
    m.separator();
    m.item(tr("Ajouter un onglet…"), {
        let zid = zid.clone();
        move || if let Some(n) = ask(tr("Nouvel onglet"), tr("Nom de l'onglet"), tr("Nouvel onglet")) {
            dispatch(|a| {
                if let Some(z) = a.store.zone_mut(&zid) {
                    z.tabs.push(Tab::named(&n));
                    z.active = z.tabs.len() - 1;
                }
                a.commit();
                a.rebuild();
            });
        }
    });
    m.item(tr("Ajouter un dossier en onglet…"), { let z = zid.clone(); || new_portal(Some(z)) });
    if !others.is_empty() {
        let s = m.sub(tr("Fusionner avec"));
        for (o, title) in others {
            let zid = zid.clone();
            s.item(&title, move || dispatch(|a| a.merge(&zid, &o)));
        }
    }
    let several = z.tabs.len() > 1;
    if several {
        let zid = zid.clone();
        m.item(tr("Détacher cet onglet"), move || dispatch(|a| a.detach(&zid, tab)));
    }
    m.separator();
    m.item(tr("Tracer une nouvelle zone…"), || dispatch(App::draw_zone));
    m.item(tr("Réglages…"), || dispatch(App::open_settings));
    m.item(if several { tr("Supprimer cet onglet…") } else { tr("Supprimer la zone…") }, move || confirm_remove(tid));
    m.popup(pos);
}

pub fn item_menu(id: &str, pos: (i32, i32)) {
    let Some(Some((sel, tab, targets, dirs))) = with(|a| {
        let i = a.zones.iter().position(|z| z.id == id)?;
        let tab = a.model(i).tab().clone();
        let targets: Vec<(String, String)> = static_tabs(&mut a.store.zones).filter(|t| t.id != tab.id).map(|t| (t.id.clone(), t.title.clone())).collect();
        let dirs: Vec<String> = a.desktop_dirs().iter().map(|d| norm(d)).collect();
        Some((a.zones[i].selected(), tab, targets, dirs))
    }) else { return };
    let Some(first) = sel.first().cloned() else { return };
    let one = sel.len() == 1;
    let real: Vec<String> = sel.iter().filter(|e| !is_virtual(&e.path)).map(|e| e.path.clone()).collect();
    let all: Vec<String> = sel.iter().map(|e| e.path.clone()).collect();
    let open = |entries: Vec<Entry>, verb: Option<&'static str>| {
        let id = id.to_string();
        move || dispatch(|a| for e in entries {
            if let Some(i) = a.zones.iter().position(|z| z.id == id) {
                a.open_entry(i, e, verb);
            }
        })
    };
    let m = Menu::new();
    m.item(tr("Ouvrir"), open(sel.clone(), None));
    if one && first.path == organizer::RECYCLE_BIN {
        m.item(tr("Vider la corbeille…"), win::empty_recycle_bin);
    }
    if one && !real.is_empty() {
        if ["exe", "lnk", "bat", "cmd", "msi"].contains(&organizer::extension(&first.path).as_str()) {
            m.item(tr("Exécuter en tant qu'administrateur"), open(sel.clone(), Some("runas")));
        }
        let p = first.path.clone();
        m.item(tr("Afficher dans l'Explorateur"), move || win::show_in_explorer(&p));
    }
    if !tab.is_portal() {
        if !targets.is_empty() {
            let s = m.sub(tr("Ranger dans"));
            for (t, title) in targets {
                let all = all.clone();
                s.item(&title, move || dispatch(|a| a.assign(&all, &t, None)));
            }
        }
        if !real.is_empty() && real.iter().all(|p| !dirs.contains(&norm(parent(p)))) {
            let (real, tid) = (real.clone(), tab.id.clone());
            let stored = with(|a| a.own_dirs()).is_some_and(|own| real.iter().any(|p| own.iter().any(|d| norm(d) == norm(parent(p)))));
            m.item(if stored { tr("Remettre sur le Bureau") } else { tr("Retirer de la zone") }, move || dispatch(|a| {
                if let Some(t) = a.find_tab(&tid) {
                    t.items.retain(|p| !real.contains(p));
                }
                a.commit();
                a.sync();
            }));
        }
    }
    // La Corbeille et les autres icônes de Windows ne sont pas des fichiers : elles sont ignorées.
    if !real.is_empty() {
        m.separator();
        let text = real.join("\r\n");
        m.item(tr("Copier le chemin"), move || win::copy_text(&text));
        if one {
            let e = first.clone();
            m.item(tr("Renommer…"), move || {
                let Some(n) = ask(tr("Renommer"), tr("Nouveau nom"), &e.name).filter(|n| *n != e.name) else { return };
                let mut error = None;
                dispatch(|a| error = a.rename(&e, &n).err());
                if let Some(e) = error {
                    warn(&e);
                }
            });
        }
        m.item(tr("Mettre à la corbeille"), move || recycle(real));
        if one {
            m.separator();
            m.item(tr("Propriétés"), open(vec![first], Some("properties")));
        }
    }
    m.popup(pos);
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            if matches!(wp.0, T_SAVE | T_SYNC | T_SCREENS) {
                let _ = KillTimer(Some(h), wp.0);
            }
            dispatch(|a| match wp.0 {
                T_TICK => a.tick(),
                T_CLICK => if a.store.settings.dblclick_hide && a.modal == 0 && a.clicks.poll() { a.toggle_hidden() },
                T_SAVE => a.save(),
                T_SYNC => a.sync(),
                T_UPDATE => a.check_update_if_due(),
                _ => {
                    a.screens = win::screens();
                    (0..a.zones.len()).for_each(|i| a.place(i));
                }
            });
        }
        WM_HOTKEY => dispatch(|a| if wp.0 == 1 { a.toggle_peek() } else { a.toggle_hidden() }),
        MSG_FILES => { SetTimer(Some(h), T_SYNC, 300, None); }
        MSG_ICONS => dispatch(|a| {
            let App { icons, gfx, zones, .. } = a;
            let ready = icons.collect(gfx);
            zones.iter_mut().filter(|z| z.entries.iter().any(|e| ready.contains(&e.path))).for_each(|z| z.dirty = true);
        }),
        MSG_PORTAL => dispatch(App::portals_ready),
        MSG_UPDATE => dispatch(App::update_ready),
        MSG_TRAY => match lp.0 as u32 & 0xffff {
            WM_LBUTTONUP => dispatch(App::open_settings),
            WM_RBUTTONUP => tray_menu(),
            NIN_BALLOONUSERCLICK => open_download(),
            _ => {}
        },
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => { SetTimer(Some(h), T_SCREENS, 500, None); }
        WM_ENDSESSION if wp.0 != 0 => { with(App::save); }
        WM_CLOSE => quit(),
        _ if msg == win::show_message() => dispatch(App::open_settings),
        // Explorer vient de redémarrer.
        _ if msg == RegisterWindowMessageW(w!("TaskbarCreated")) => dispatch(|a| { a.tray(NIM_ADD); a.sync_soon(); }),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

