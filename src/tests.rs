//! Essais. L'interface tourne sur un faux Bureau : le vrai n'est jamais lu ni modifié.
use crate::app::{self, dispatch, with, App};
use crate::config::*;
use crate::geometry::*;
use crate::organizer as o;
use crate::{dnd, win, zone};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Ole::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Temp(PathBuf);
impl Temp {
    fn new(names: &[&str]) -> Temp {
        let d = std::env::temp_dir().join(format!("parcelles-essai-{}", new_id()));
        std::fs::create_dir_all(d.join("bureau")).unwrap();
        let t = Temp(d);
        for n in names {
            if n.contains('.') { std::fs::write(t.path(n), "x").unwrap() } else { std::fs::create_dir(t.path(n)).unwrap() }
        }
        t
    }
    fn desk(&self) -> String {
        self.0.join("bureau").display().to_string()
    }
    fn path(&self, n: &str) -> String {
        format!("{}\\{n}", self.desk())
    }
    /// Emplacement d'un fichier une fois rangé dans une zone.
    fn filed(&self, n: &str) -> String {
        format!("{}\\Fichiers\\{n}", self.0.display())
    }
    fn list(&self) -> Vec<String> {
        o::list_folder(&self.desk()).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn all(zones: &mut [Zone]) -> Vec<String> {
    let mut v: Vec<String> = o::static_tabs(zones).flat_map(|t| t.items.clone()).collect();
    v.sort();
    v
}
fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}
fn one(tabs: Vec<Tab>) -> Zone {
    Zone { tabs, ..Default::default() }
}

#[test]
fn auto_layout_places_every_item_once() {
    let t = Temp::new(&["a.pdf", "b.lnk", "c.png", "dossier", "x.zzz", "z.zip", "m.mp3"]);
    let (mut zones, rules) = o::auto_layout(&t.list(), (0, 0, 1920, 1080), 48);
    let mut want = sorted(t.list());
    want.retain(|p| !p.ends_with("dossier")); // les dossiers restent sur le Bureau
    assert_eq!(all(&mut zones), want);
    assert_eq!((rules.len(), o::static_tabs(&mut zones).filter(|t| t.catch_all).count()), (5, 1));
    for (i, a) in zones.iter().enumerate() {
        assert!(a.x >= 0 && a.x + a.w <= 1920 && a.y + a.h <= 1080);
        for b in &zones[i + 1..] {
            assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y);
        }
    }
}

#[test]
fn shortcuts_are_classified_by_name_then_target() {
    let t = Temp::new(&["Discord.lnk", "Quake.lnk", "Budget.xlsx - Raccourci.lnk", "Projets.lnk", "Truc.lnk", "a.url", "b.url", "tcpview64.exe", "n.csv"]);
    let utf16: Vec<u8> = "C:\\Jeux\\Quake\\q.exe".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::write(t.path("Quake.lnk"), utf16).unwrap();
    let mut folder = vec![0u8; 76];
    (folder[0], folder[24]) = (0x4c, 0x10);
    std::fs::write(t.path("Projets.lnk"), folder).unwrap();
    std::fs::write(t.path("a.url"), "URL=https://github.com/x").unwrap();
    std::fs::write(t.path("b.url"), "URL=steam://rungameid/1").unwrap();
    let programs = o::CATEGORIES[1].0;
    for (n, want) in [("Discord.lnk", (programs, Some("Internet"))), ("Quake.lnk", (programs, Some("Jeux"))),
                      ("Budget.xlsx - Raccourci.lnk", ("Documents", Some("Tableurs"))), ("Projets.lnk", ("Dossiers", None)),
                      ("Truc.lnk", (programs, None)), ("a.url", (programs, Some("Sites web"))), ("b.url", (programs, Some("Jeux"))),
                      ("tcpview64.exe", (programs, Some("Internet"))), ("n.csv", ("Documents", Some("Tableurs")))] {
        assert_eq!(o::classify(&t.path(n)), want, "{n}");
    }
}

#[test]
fn folders_stay_on_desktop_unless_icons_are_hidden() {
    let u = ui();
    let inside = |a: &mut App| o::static_tabs(&mut a.store.zones).find(|t| t.items.iter().any(|p| p.ends_with("dossier"))).map(|t| t.title.clone());
    dispatch(|a| a.store.settings.hide_native = true);
    dispatch(App::organize);
    assert!(get(|a| !a.store.settings.hide_native && inside(a).is_none()));
    assert!(std::path::Path::new(&u.t.path("dossier")).is_dir());
    // Icônes masquées : le dossier reste accessible, dans sa propre zone, créée une seule fois.
    let before = get(|a| a.store.zones.len());
    for on in [true, false, true] {
        dispatch(|a| a.set_hide_native(on));
    }
    assert_eq!(get(|a| (inside(a), a.store.zones.len())), (Some(o::FOLDERS.to_string()), before + 1));
}

#[test]
fn large_categories_are_split_into_tabs() {
    let mut names: Vec<String> = (0..10).flat_map(|i| [format!("{i}.pdf"), format!("{i}.xlsx")]).collect();
    names.extend(["seul.docx".into(), "photo.png".into(), "x.zip".into()]);
    let t = Temp::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let (mut zones, rules) = o::auto_layout(&t.list(), (0, 0, 1920, 1080), 48);
    let titles: Vec<Vec<&str>> = zones.iter().map(|z| z.tabs.iter().map(|t| t.title.as_str()).collect()).collect();
    assert_eq!(titles, [vec!["PDF", "Tableurs", "Autres documents"], vec!["Images", "Archives", "Autres"]]);
    assert_eq!(all(&mut zones), sorted(t.list()));
    // Les règles créées confirment le rangement, et une nouveauté rejoint le bon onglet.
    let before = zones.clone();
    o::apply_rules(&mut zones, &rules, &t.list());
    assert_eq!(zones, before);
    std::fs::write(t.path("neuf.ods"), "x").unwrap();
    o::reconcile(&mut zones, &rules, &mut vec![], &t.list(), &[t.desk()], false);
    assert!(zones[0].tabs[1].items.contains(&t.path("neuf.ods")));
}

/// Affiche le rangement proposé pour les dossiers de PARCELLES_APERCU (séparés par « ; »), sans rien déplacer.
#[test]
fn preview_layout() {
    let Ok(dirs) = std::env::var("PARCELLES_APERCU") else { return };
    let items: Vec<String> = dirs.split(';').flat_map(|d| o::list_folder(d).unwrap()).collect();
    for z in o::auto_layout(&items, (0, 0, 2560, 1400), 48).0 {
        println!("## {} {} {} {}", z.x, z.y, z.w, z.h);
        z.tabs.iter().for_each(|t| println!("  {} ({}) : {}", t.title, t.items.len(), names(&t.items).join(" | ")));
    }
}

#[test]
fn reconcile_prunes_routes_and_adopts() {
    let t = Temp::new(&["a.pdf", "b.qqq"]);
    let docs = Tab { items: vec![t.path("disparu.txt")], ..Tab::named("Docs") };
    let rules = [Rule { category: "Documents".into(), pattern: "".into(), tab_id: docs.id.clone() }];
    let (mut zones, dirs) = (vec![one(vec![docs])], [t.desk()]);
    assert!(o::reconcile(&mut zones, &rules, &mut vec![], &t.list(), &dirs, false));
    assert_eq!(all(&mut zones), [t.path("a.pdf")]);
    assert!(o::reconcile(&mut zones, &rules, &mut vec![], &t.list(), &dirs, true));
    assert!(all(&mut zones) == sorted(t.list()) && zones[1].tab().catch_all);
    assert!(!o::reconcile(&mut zones, &rules, &mut vec![], &t.list(), &dirs, true));
}

#[test]
fn unplugged_drive_keeps_items() {
    let mut z = vec![one(vec![Tab { items: vec!["Q:\\absent\\film.mkv".into()], ..Default::default() }])];
    assert!(!o::reconcile(&mut z, &[], &mut vec![], &[], &["C:\\bureau".into()], true));
}

#[test]
fn pattern_rules() {
    let t = Temp::new(&["Facture_1.pdf", "autre.pdf"]);
    let (a, b) = (Tab { items: t.list(), ..Default::default() }, Tab::default());
    let rule = Rule { category: o::PATTERN.into(), pattern: "facture*; *.bak".into(), tab_id: b.id.clone() };
    let mut z = vec![one(vec![a, b])];
    o::apply_rules(&mut z, &[rule], &t.list());
    assert_eq!((&z[0].tabs[0].items, &z[0].tabs[1].items), (&vec![t.path("autre.pdf")], &vec![t.path("Facture_1.pdf")]));
}

#[test]
fn paths_and_names() {
    assert_eq!(o::parent("C:\\a\\b.txt"), "C:\\a");
    assert_eq!(o::parent("C:\\b.txt"), "C:\\");
    assert_eq!(o::display_name("C:\\x\\Été.LNK"), "Été");
    assert_eq!(o::display_name("C:\\"), "C:");
    assert_eq!(o::display_name(o::RECYCLE_BIN), "Corbeille");
}

#[test]
fn store_roundtrip_corruption_and_python_file() {
    let t = Temp::new(&[]);
    let mut s = Store::open(&t.0);
    s.zones = vec![Zone { x: 5, active: 1, ..one(vec![Tab::named("Été"), Tab::named("B")]) }];
    s.take_snapshot("un", false);
    s.zones[0].x = 99;
    s.save().unwrap();
    let mut s = Store::open(&t.0);
    assert!(s.zones[0].x == 99 && s.zones[0].tab().title == "B");
    let snap = s.snapshots[0].clone();
    s.restore_snapshot(snap);
    assert!(s.zones[0].x == 5 && s.snapshots[0].auto);
    (0..9).for_each(|_| s.take_snapshot("auto", true));
    assert_eq!(s.snapshots.len(), 6); // 5 automatiques et celle de l'utilisateur
    let f = t.0.join("config.json");
    std::fs::write(&f, "{cassé").unwrap();
    assert!(Store::open(&t.0).zones.is_empty());
    assert!(std::fs::read_dir(&t.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("config.abime-")));
    std::fs::write(&f, r#"{"settings":{"theme":"light","opacity":400},"zones":[{"tabs":[],"futur":1,"active":9}]}"#).unwrap();
    let s = Store::open(&t.0);
    assert!(s.settings.theme == "light" && s.settings.opacity == 100 && s.zones[0].tab().kind == "static");
}

#[test]
fn snapping_and_fitting() {
    let scr = [rect(0, 0, 1000, 800)];
    assert_eq!(snap_move(rect(4, 300, 200, 100), &[], &scr, 1.0).x, 10);
    let r = snap_move(rect(315, 98, 200, 100), &[rect(100, 100, 200, 100)], &scr, 1.0);
    assert_eq!((r.x, r.y), (310, 100));
    assert_eq!(snap_resize(rect(100, 100, 885, 100), Edges { right: true, ..Default::default() }, &[], &scr, 1.0).w, 890);
    assert_eq!(fit(rect(5000, 100, 300, 200), &scr), rect(700, 100, 300, 200));
}

#[test]
fn scaled_screens_roundtrip() {
    let s = [win::Screen { full: rect(0, 0, 3840, 2160), work: rect(0, 0, 3840, 2100), scale: 1.5, primary: true },
             win::Screen { full: rect(3840, 0, 1920, 1080), work: rect(3840, 0, 1920, 1040), scale: 1.0, primary: false }];
    let (r, k) = win::to_physical(rect(100, 200, 300, 400), &s);
    assert_eq!((r, k), (rect(150, 300, 450, 600), 1.5));
    assert_eq!(win::to_logical(r.x, r.y, &s), (100, 200));
    let (r, k) = win::to_physical(rect(4000, 50, 300, 400), &s);
    assert_eq!((r.x, k, win::to_logical(r.x, r.y, &s)), (4000, 1.0, (4000, 50)));
}

// ---------------------------------------------------------------- interface
struct Ui {
    t: Temp,
    _one: MutexGuard<'static, ()>,
}

/// Une seule interface à la fois : l'empilement des fenêtres est partagé.
fn ui() -> Ui {
    static ONE: Mutex<()> = Mutex::new(());
    let lock = ONE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { let _ = OleInitialize(None); }
    let t = Temp::new(&["a.pdf", "b.txt", "c.png", "d.zzz", "dossier"]);
    let mut s = Store::open(&t.0);
    (s.settings.dblclick_hide, s.settings.animations) = (false, false);
    s.settings.language = "fr".into(); // les essais comparent les textes français, quelle que soit la langue de Windows
    app::start(s, Some(t.desk())).unwrap();
    Ui { t, _one: lock }
}
impl Drop for Ui {
    fn drop(&mut self) {
        app::stop();
    }
}

fn get<R>(f: impl FnOnce(&mut App) -> R) -> R {
    with(f).expect("état indisponible")
}

fn wait(mut f: impl FnMut(&mut App) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m); }
        }
        if get(&mut f) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn send(h: HWND, msg: u32, x: i32, y: i32) {
    unsafe { SendMessageW(h, msg, Some(WPARAM(0)), Some(LPARAM((y << 16 | x & 0xffff) as isize))); }
}

#[test]
fn organize_then_new_file_is_routed() {
    let u = ui();
    dispatch(App::organize);
    assert_eq!(get(|a| all(&mut a.store.zones).len()), 4);
    std::fs::write(u.t.path("nouveau.docx"), "x").unwrap();
    assert!(wait(|a| o::static_tabs(&mut a.store.zones).any(|t| t.title == "Documents" && t.items.iter().any(|p| p.ends_with("nouveau.docx")))));
}

#[test]
fn assign_reorders_and_moves() {
    let u = ui();
    let (a, b) = (Tab::named("A"), Tab::named("B"));
    let (ia, ib) = (a.id.clone(), b.id.clone());
    dispatch(|s| s.add_zone(one(vec![a, b])));
    let p = ["a.pdf", "b.txt", "c.png"].map(|n| u.t.path(n));
    dispatch(|s| s.assign(&p, &ia, None));
    let p = ["a.pdf", "b.txt", "c.png"].map(|n| u.t.filed(n));
    dispatch(|s| s.assign(&p[..1], &ia, Some(3)));
    assert_eq!(get(|s| s.find_tab(&ia).unwrap().items.clone()), [p[1].clone(), p[2].clone(), p[0].clone()]);
    dispatch(|s| s.assign(&p[2..], &ib, None));
    assert_eq!(get(|s| s.find_tab(&ia).unwrap().items.clone()), [p[1].clone(), p[0].clone()]);
    assert_eq!(get(|s| s.find_tab(&ib).unwrap().items.clone()), [p[2].clone()]);
}

#[test]
fn drop_never_reports_move() {
    let every = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    assert_eq!(dnd::answer(every), DROPEFFECT_COPY);
    assert_eq!(dnd::answer(DROPEFFECT_MOVE), DROPEFFECT_NONE);
    let u = ui();
    dispatch(|a| a.add_zone(one(vec![Tab::default()])));
    dispatch(|a| a.drop_paths(0, vec![u.t.path("a.pdf")], None, false));
    assert_eq!(get(|a| a.zones[0].entries.len()), 1);
    assert!(std::path::Path::new(&u.t.filed("a.pdf")).exists());
}

#[test]
fn portal_navigation_and_real_move() {
    let u = ui();
    let sub = u.t.path("dossier");
    std::fs::create_dir(format!("{sub}\\interne")).unwrap();
    dispatch(|a| a.add_zone(one(vec![Tab { kind: "portal".into(), path: sub.clone(), sort: "name".into(), ..Default::default() }])));
    assert!(wait(|a| a.zones[0].entries.len() == 1));
    dispatch(|a| { let e = a.zones[0].entries[0].clone(); a.open_entry(0, e, None) });
    assert!(get(|a| a.zones[0].folder(a.model(0)).ends_with("interne")));
    dispatch(|a| a.go_back(0));
    assert_eq!(get(|a| a.zones[0].folder(a.model(0)).to_string()), sub);
    assert!(wait(|a| a.zones[0].entries.len() == 1));
    dispatch(|a| a.drop_paths(0, vec![u.t.path("b.txt")], None, false));
    assert!(wait(|a| a.zones[0].entries.len() == 2));
    assert!(!std::path::Path::new(&u.t.path("b.txt")).exists());
}

#[test]
fn merge_detach_remove_restore() {
    let _u = ui();
    dispatch(App::organize);
    let (n, before) = get(|a| (a.zones.len(), all(&mut a.store.zones)));
    let (x, y) = get(|a| (a.store.zones[0].id.clone(), a.store.zones[1].id.clone()));
    dispatch(|a| a.merge(&x, &y));
    assert!(get(|a| a.zones.len() == n - 1 && all(&mut a.store.zones) == before));
    dispatch(|a| a.detach(&y, 0));
    assert!(get(|a| a.zones.len() == n && all(&mut a.store.zones) == before));
    dispatch(|a| a.set_hide_native(true));
    let tabs: Vec<String> = get(|a| a.store.zones.iter().map(|z| z.tab().id.clone()).collect());
    tabs.iter().for_each(|t| dispatch(|a| a.remove_tab(t)));
    // Rien ne disparaît quand les icônes de Windows sont masquées.
    let shown = get(|a| all(&mut a.store.zones));
    assert_eq!(sorted(names(&shown)), ["a.pdf", "b.txt", "c.png", "d.zzz", "dossier"]);
    assert!(shown.iter().all(|p| std::path::Path::new(p).exists()));
    dispatch(|a| a.restore(0));
    assert!(get(|a| a.zones.len() == a.store.zones.len()));
}

#[test]
fn rename_keeps_place() {
    let u = ui();
    let t = Tab::default();
    let id = t.id.clone();
    dispatch(|a| a.add_zone(one(vec![t])));
    dispatch(|a| a.assign(&[u.t.path("a.pdf"), u.t.path("b.txt")], &id, None));
    let e = zone::entry(&u.t.filed("a.pdf"));
    assert!(get(|a| a.rename(&e, "x/y")).is_err() && get(|a| a.rename(&e, "b.txt")).is_err());
    dispatch(|a| a.rename(&e, "z.pdf").unwrap());
    assert_eq!(get(|a| a.find_tab(&id).unwrap().items.clone()), [u.t.filed("z.pdf"), u.t.filed("b.txt")]);
}

#[test]
fn mouse_moves_folds_resizes_and_selects() {
    let u = ui();
    let t = Tab { items: vec![u.t.path("a.pdf"), u.t.path("b.txt")], ..Default::default() };
    dispatch(|a| {
        a.store.settings.snap = false;
        a.add_zone(Zone { x: 300, y: 300, w: 300, h: 200, tabs: vec![t], ..Default::default() });
    });
    let k = get(|a| a.screens.iter().find(|s| s.primary).unwrap().scale);
    let p = |v: i32| (v as f32 * k) as i32;
    let h = get(|a| a.zones[0].hwnd);
    let start = get(|a| a.zones[0].rect());
    // Les coordonnées sont relatives à la fenêtre, qui suit la souris.
    send(h, WM_LBUTTONDOWN, p(100), p(18));
    send(h, WM_MOUSEMOVE, p(100) + 60, p(18) + 40);
    send(h, WM_LBUTTONUP, p(100), p(18));
    assert_eq!(get(|a| (a.zones[0].rect().x - start.x, a.zones[0].rect().y - start.y)), (60, 40));
    assert_ne!(get(|a| a.store.zones[0].x), 300);
    let r = get(|a| a.zones[0].rect());
    send(h, WM_LBUTTONDOWN, r.w - 2, r.h - 2);
    send(h, WM_MOUSEMOVE, r.w + 48, r.h + 28);
    send(h, WM_LBUTTONUP, r.w + 48, r.h + 28);
    assert_eq!(get(|a| (a.zones[0].rect().w - r.w, a.zones[0].rect().h - r.h)), (50, 30));
    send(h, WM_LBUTTONDOWN, p(40), p(60));
    send(h, WM_LBUTTONUP, p(40), p(60));
    assert_eq!(get(|a| a.zones[0].sel.clone()), [true, false]);
    send(h, WM_LBUTTONDBLCLK, p(100), p(18));
    assert_eq!(get(|a| a.zones[0].rect().h), (36.0 * k).round() as i32);
    dispatch(|a| a.expand(0));
    assert!(get(|a| a.zones[0].rect().h == r.h + 30 && a.store.zones[0].collapsed));
}

#[test]
fn settings_pages_and_clicks() {
    let _u = ui();
    dispatch(App::organize);
    dispatch(App::open_settings);
    for i in 0..7 {
        dispatch(|a| a.show_page(i));
    }
    // Clavier : la première position après les 7 pages est le bouton « Quitter » de « À propos » ;
    // sur « Apparence », on descend jusqu'au curseur d'opacité (7 pages, langue, thème, 8 couleurs).
    dispatch(|a| a.show_page(1));
    let h = get(|a| a.settings.as_ref().unwrap().hwnd);
    let key = |k: usize| unsafe { SendMessageW(h, WM_KEYDOWN, Some(WPARAM(k)), Some(LPARAM(0))); };
    (0..18).for_each(|_| key(0x09));
    key(0x27);
    assert_eq!(get(|a| a.store.settings.opacity), 63);
    key(0x09);
    key(0x20);
    assert!(!get(|a| a.store.settings.blur));
}

#[test]
fn icons_load_and_zones_stay_just_above_desktop() {
    let _u = ui();
    dispatch(App::organize);
    // Images et divers partagent une zone : l'onglet inactif est préchargé sans être ouvert.
    assert!(get(|a| a.store.zones.iter().any(|z| z.tabs.len() > 1)));
    assert!(wait(|a| a.icons.cache.len() >= 4));
    assert!(get(|a| a.icons.cache.values().all(Option::is_some)));
    let ours = get(|a| a.handles());
    assert!(wait(|_| win::above_desktop().take(ours.len()).all(|h| ours.contains(&h))));
}

#[test]
fn icons_come_back_from_disk_and_stale_ones_are_replaced() {
    let u = ui();
    let t = Tab { items: vec![u.t.path("a.pdf")], ..Default::default() };
    dispatch(|a| a.add_zone(one(vec![t])));
    let dir = get(|a| a.store.icons_dir());
    let files = || std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().path()).collect::<Vec<_>>();
    assert!(wait(|a| !a.icons.cache.is_empty()));
    let good: Vec<_> = files().into_iter().map(|f| (std::fs::read(&f).unwrap(), f)).collect();
    assert!(!good.is_empty());
    // Une image périmée s'affiche d'abord, puis la vraie la remplace sur le disque ; une image abîmée est refaite.
    let stale = [&1u32.to_le_bytes()[..], &1u32.to_le_bytes(), &[9, 9, 9, 255]].concat();
    for bad in [stale, vec![1, 2, 3]] {
        good.iter().for_each(|(_, f)| std::fs::write(f, &bad).unwrap());
        dispatch(|a| a.icons = crate::icons::Icons::new(a.hwnd, WM_APP + 2, a.store.icons_dir()));
        dispatch(|a| a.restyle());
        assert!(wait(|_| good.iter().all(|(b, f)| std::fs::read(f).is_ok_and(|n| n == *b))));
        assert!(wait(|a| a.icons.cache.values().any(Option::is_some)));
    }
}

#[test]
fn hovering_a_tab_shows_it_when_enabled() {
    let _u = ui();
    dispatch(|a| a.add_zone(Zone { x: 300, y: 300, w: 400, h: 200, tabs: vec![Tab::named("Premier"), Tab::named("Second")], ..Default::default() }));
    let (h, k) = get(|a| (a.zones[0].hwnd, a.screens.iter().find(|s| s.primary).unwrap().scale));
    let p = |v: i32| (v as f32 * k) as i32;
    let active = || get(|a| a.store.zones[0].active);
    let fire = || unsafe { SendMessageW(h, WM_TIMER, Some(WPARAM(zone::T_TAB)), Some(LPARAM(0))); };
    // Position du second onglet : la première, de gauche à droite, où un clic le montre.
    let x = (20..300).step_by(5).find(|x| {
        send(h, WM_LBUTTONDOWN, p(*x), p(18));
        send(h, WM_LBUTTONUP, p(*x), p(18));
        active() == 1
    }).unwrap() + 10;
    dispatch(|a| a.set_tab(0, 0));
    send(h, WM_MOUSEMOVE, p(x), p(18));
    assert_eq!(active(), 0, "rien avant la fin du délai");
    fire();
    assert_eq!(active(), 1);
    // Bouton enfoncé : c'est un clic ou un déplacement, pas un survol.
    dispatch(|a| a.set_tab(0, 0));
    send(h, WM_LBUTTONDOWN, p(x), p(18));
    fire();
    assert_eq!(active(), 0);
    send(h, WM_LBUTTONUP, p(x), p(18));
    assert_eq!(active(), 1);
    // Minuterie réelle : le délai est respecté, et rien ne se passe si le réglage est coupé.
    for on in [false, true] {
        dispatch(|a| {
            a.set_tab(0, 0);
            (a.store.settings.hover_tabs, a.store.settings.hover_delay) = (on, 0);
        });
        send(h, WM_MOUSEMOVE, p(x), p(100));
        send(h, WM_MOUSEMOVE, p(x), p(18));
        std::thread::sleep(Duration::from_millis(40));
        let mut m = MSG::default();
        let fired = unsafe { PeekMessageW(&mut m, Some(h), WM_TIMER, WM_TIMER, PM_REMOVE) }.as_bool() && m.wParam.0 == zone::T_TAB;
        assert_eq!(fired, on);
    }
}

fn post(h: HWND, msg: u32, x: i32, y: i32) {
    unsafe { PostMessageW(Some(h), msg, WPARAM(0), LPARAM((y << 16 | x & 0xffff) as isize)).unwrap(); }
}

#[test]
fn settings_react_to_mouse() {
    let _u = ui();
    dispatch(App::open_settings);
    let h = get(|a| a.settings.as_ref().unwrap().hwnd);
    let k = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) } as f32 / 96.0;
    let p = |v: i32| (v as f32 * k) as i32;
    for (msg, page) in [(true, 2), (false, 1)] {
        for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            let f = if msg { send } else { post };
            f(h, m, p(60), p(81 + page * 38));
        }
        assert!(wait(|a| a.settings.as_ref().unwrap().page == page as usize), "page {page}, envoi direct : {msg}, modal {}", get(|a| a.modal));
    }
}

/// Rejoue ce que fait Windows pendant un glisser, avec les données réelles de l'Explorateur.
fn ole_drop(paths: &[String], i: usize, at: (f32, f32)) -> DROPEFFECT {
    let hwnd = get(|a| a.zones[i].hwnd);
    let r = get(|a| a.zones[i].rect());
    let pt = windows::Win32::Foundation::POINTL { x: r.x + (r.w as f32 * at.0) as i32, y: r.y + (r.h as f32 * at.1) as i32 };
    let target: IDropTarget = dnd::DropTarget { hwnd, helper: None }.into();
    let data = dnd::data_object(paths).unwrap();
    let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let mut e = all;
    unsafe {
        target.DragEnter(&data, Default::default(), pt, &mut e).unwrap();
        e = all;
        target.DragOver(Default::default(), pt, &mut e).unwrap();
        assert!(get(|a| a.zones[i].drop_row.is_some()));
        e = all;
        target.Drop(&data, Default::default(), pt, &mut e).unwrap();
    }
    e
}

#[test]
fn ole_drop_from_explorer_and_between_zones() {
    let u = ui();
    let (a, b) = (Tab { items: vec![u.t.path("a.pdf"), u.t.path("c.png")], ..Tab::named("A") }, Tab::named("B"));
    dispatch(|s| s.add_zone(Zone { x: 50, y: 50, ..one(vec![a]) }));
    dispatch(|s| s.add_zone(Zone { x: 500, y: 50, ..one(vec![b]) }));
    assert_eq!(ole_drop(&[u.t.path("b.txt")], 1, (0.5, 0.6)), DROPEFFECT_COPY);
    dispatch(|s| s.drag = Some(vec![u.t.filed("a.pdf")]));
    ole_drop(&[u.t.filed("a.pdf")], 1, (0.5, 0.9));
    dispatch(|s| s.drag = None);
    assert_eq!(get(|s| s.model(0).tab().items.clone()), [u.t.filed("c.png")]);
    assert_eq!(get(|s| s.model(1).tab().items.clone()), [u.t.filed("b.txt"), u.t.filed("a.pdf")]);
    assert!(std::path::Path::new(&u.t.filed("a.pdf")).exists() && get(|s| s.zones[1].drop_row.is_none()));
}

/// Enregistre le rendu des réglages dans le dossier PARCELLES_RENDU.
#[test]
fn render_settings() {
    let _u = ui();
    dispatch(App::organize);
    dispatch(App::open_settings);
    for page in 0..7 {
        dispatch(|a| {
            a.settings.as_mut().unwrap().rule_cat = o::PATTERN.into();
            a.show_page(page);
        });
        let dir = std::env::var("PARCELLES_RENDU").ok();
        get(|a| {
            let f = a.settings.as_ref().unwrap().surface.as_ref().unwrap();
            assert!(f.w > 400 && f.h > 300);
            if let Some(d) = dir {
                f.save(&format!("{d}/page{page}.bmp"));
            }
        });
    }
}

fn names(v: &[String]) -> Vec<String> {
    v.iter().map(|p| o::file_name(p).to_string()).collect()
}

#[test]
fn shortcuts_leave_desktop_and_come_back() {
    let u = ui();
    ["x.lnk", "y.url"].iter().for_each(|n| std::fs::write(u.t.path(n), n).unwrap());
    let reserve = get(|a| a.store.reserve());
    let (t, other) = (Tab::named("Jeux"), Tab::named("Autre"));
    let (id, oid) = (t.id.clone(), other.id.clone());
    dispatch(|a| {
        a.add_zone(one(vec![t]));
        a.add_zone(one(vec![other]));
        a.assign(&[u.t.path("x.lnk"), u.t.path("a.pdf"), u.t.path("y.url")], &id, None);
    });
    // Transférés, dans l'ordre choisi ; le document rejoint le dossier des fichiers.
    assert_eq!(names(&u.t.list()), ["b.txt", "c.png", "d.zzz", "dossier"]);
    assert_eq!(names(&get(|a| a.find_tab(&id).unwrap().items.clone())), ["x.lnk", "a.pdf", "y.url"]);
    // Passer d'une zone à l'autre ne les ramène pas sur le Bureau.
    dispatch(|a| a.assign(&[format!("{reserve}\\y.url")], &oid, None));
    assert_eq!(o::list_folder(&reserve).unwrap().len(), 2);
    // Un homonyme arrivé entre-temps n'est pas écrasé, et une règle ne reprend pas ce qui revient.
    std::fs::write(u.t.path("x.lnk"), "homonyme").unwrap();
    dispatch(|a| a.remove_tab(&id));
    assert_eq!(std::fs::read_to_string(u.t.path("x.lnk")).unwrap(), "homonyme");
    assert_eq!(std::fs::read_to_string(u.t.path("x (2).lnk")).unwrap(), "x.lnk");
    dispatch(|a| {
        a.store.rules.push(Rule { category: o::CATEGORIES[1].0.into(), pattern: "".into(), tab_id: oid.clone() });
        a.sync();
    });
    assert!(names(&u.t.list()).contains(&"x (2).lnk".into()) && names(&get(|a| a.find_tab(&oid).unwrap().items.clone())).contains(&"x.lnk".into()));
}

#[test]
fn shortcut_dragged_out_stays_on_desktop() {
    let u = ui();
    std::fs::write(u.t.path("x.lnk"), "x").unwrap();
    dispatch(App::organize);
    assert!(!names(&u.t.list()).contains(&"x.lnk".into()));
    let stored = get(|a| format!("{}\\x.lnk", a.store.reserve()));
    std::fs::rename(&stored, u.t.path("x.lnk")).unwrap(); // ce que fait l'Explorateur au dépôt
    dispatch(App::sync);
    dispatch(App::sync);
    assert!(names(&u.t.list()).contains(&"x.lnk".into()));
    dispatch(App::apply_rules);
    assert!(std::path::Path::new(&stored).exists());
}

#[test]
fn shortcuts_survive_lost_config_and_snapshots() {
    let u = ui();
    std::fs::write(u.t.path("x.lnk"), "x").unwrap();
    dispatch(App::organize);
    dispatch(|a| a.store.take_snapshot("rangé", false));
    // Configuration perdue : tout revient.
    dispatch(|a| {
        a.store.zones.clear();
        a.store.rules.clear();
        a.sync();
    });
    assert!(names(&u.t.list()).contains(&"x.lnk".into()));
    // Disposition restaurée : le raccourci retrouve sa zone et quitte de nouveau le Bureau.
    dispatch(|a| a.restore(0));
    assert!(!names(&u.t.list()).contains(&"x.lnk".into()));
    assert!(get(|a| all(&mut a.store.zones)).iter().any(|p| p.ends_with("x.lnk")));
    // Icônes de Windows masquées : la zone supprimée cède ses raccourcis à la zone de secours.
    dispatch(|a| a.set_hide_native(true));
    let tabs: Vec<String> = get(|a| a.store.zones.iter().map(|z| z.tab().id.clone()).collect());
    tabs.iter().for_each(|t| dispatch(|a| a.remove_tab(t)));
    assert!(wait(|a| all(&mut a.store.zones).iter().any(|p| p.ends_with("x.lnk"))));
}

fn exists(p: &str) -> bool {
    std::path::Path::new(p).exists()
}

#[test]
fn files_leave_desktop_and_come_back() {
    let u = ui();
    std::fs::write(u.t.path("a.pdf"), "contenu").unwrap();
    std::fs::create_dir_all(u.t.filed("")).unwrap();
    std::fs::write(u.t.filed("b.txt"), "déjà là").unwrap();
    dispatch(App::organize);
    // Les dossiers restent, rien n'est écrasé.
    assert_eq!(names(&u.t.list()), ["dossier"]);
    assert_eq!(std::fs::read_to_string(u.t.filed("a.pdf")).unwrap(), "contenu");
    assert_eq!(std::fs::read_to_string(u.t.filed("b.txt")).unwrap(), "déjà là");
    assert_eq!(std::fs::read_to_string(u.t.filed("b (2).txt")).unwrap(), "x");
    // Ranger de nouveau ne change rien.
    let before = get(|a| all(&mut a.store.zones));
    dispatch(App::organize);
    assert_eq!(get(|a| all(&mut a.store.zones)), before);
    // Retiré d'une zone, le fichier revient sur le Bureau et y reste.
    dispatch(|a| {
        o::static_tabs(&mut a.store.zones).for_each(|t| t.items.retain(|p| !p.ends_with("a.pdf")));
        a.sync();
        a.sync();
    });
    assert!(exists(&u.t.path("a.pdf")) && !exists(&u.t.filed("a.pdf")));
}

#[test]
fn own_files_stay_in_documents() {
    let u = ui();
    dispatch(App::organize);
    // Configuration perdue : les fichiers restent dans le dossier visible de l'utilisateur.
    dispatch(|a| {
        (a.store.zones, a.store.rules, a.store.moved) = (vec![], vec![], vec![]);
        a.sync();
    });
    assert!(exists(&u.t.filed("a.pdf")) && !exists(&u.t.path("a.pdf")));
    // Un nouveau rangement les retrouve, et un fichier déposé dans ce dossier rejoint les zones.
    dispatch(App::organize);
    std::fs::write(u.t.filed("perso.pdf"), "x").unwrap();
    dispatch(App::sync);
    let v = names(&get(|a| all(&mut a.store.zones)));
    assert!(v.contains(&"a.pdf".into()) && v.contains(&"perso.pdf".into()));
}

#[test]
fn new_and_open_files_wait() {
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    let u = ui();
    dispatch(App::organize);
    let new = u.t.path("nouveau.docx");
    std::fs::write(&new, "x").unwrap();
    dispatch(App::sync);
    // Rangé dans sa zone, mais pas déplacé pendant que l'utilisateur le nomme encore.
    assert!(exists(&new) && get(|a| all(&mut a.store.zones)).contains(&new));
    let old = std::time::SystemTime::now() - Duration::from_secs(600);
    let f = std::fs::File::options().write(true).open(&new).unwrap();
    f.set_times(std::fs::FileTimes::new().set_created(old).set_modified(old)).unwrap();
    drop(f);
    // Ouvert sans partage, comme le fait Excel : il reste en place, puis suit une fois fermé.
    let lock = std::fs::File::options().read(true).share_mode(1).open(&new).unwrap();
    dispatch(App::sync);
    assert!(exists(&new) && get(|a| all(&mut a.store.zones)).contains(&new));
    drop(lock);
    dispatch(App::sync);
    assert!(!exists(&new) && get(|a| all(&mut a.store.zones)).contains(&u.t.filed("nouveau.docx")));
}

#[test]
fn folder_placed_by_hand_is_moved() {
    let u = ui();
    std::fs::write(format!("{}\\note.txt", u.t.path("dossier")), "contenu").unwrap();
    std::fs::create_dir_all(u.t.filed("dossier")).unwrap(); // homonyme déjà présent
    let (t, portal) = (Tab::named("A"), Tab { kind: "portal".into(), path: u.t.path("dossier"), ..Tab::named("P") });
    let (id, pid) = (t.id.clone(), portal.id.clone());
    dispatch(|a| a.add_zone(one(vec![t])));
    dispatch(|a| a.add_zone(one(vec![portal])));
    dispatch(|a| a.assign(&[u.t.path("dossier")], &id, None));
    let to = u.t.filed("dossier (2)");
    assert!(!exists(&u.t.path("dossier")) && exists(&format!("{to}\\note.txt")));
    assert_eq!(get(|a| a.find_tab(&id).unwrap().items.clone()), [to.clone()]);
    // La zone qui affichait ce dossier le suit.
    assert_eq!(get(|a| a.find_tab(&pid).unwrap().path.clone()), to);
    // Zone supprimée : le dossier revient avec son contenu ; l'homonyme n'a pas bougé.
    dispatch(|a| a.remove_tab(&id));
    // Il reprend son nom d'origine, et la zone qui l'affiche le suit encore.
    assert!(exists(&format!("{}\\note.txt", u.t.path("dossier"))) && exists(&u.t.filed("dossier")));
    assert_eq!(get(|a| a.find_tab(&pid).unwrap().path.clone()), u.t.path("dossier"));
}

#[test]
fn folder_placed_by_a_rule_stays() {
    let u = ui();
    dispatch(|a| a.set_hide_native(true));
    dispatch(App::sync);
    assert!(exists(&u.t.path("dossier")));
}

#[test]
fn skins_are_complete_and_apply() {
    use crate::skins::{self, FAMILIES, SKINS};
    let hex = |c: &str| c.len() == 7 && c.starts_with('#') && u32::from_str_radix(&c[1..], 16).is_ok();
    let light = |c: &str| { let (r, g, b) = crate::gfx::rgb(c); [r, g, b].map(|v| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } })
        .iter().zip([0.2126, 0.7152, 0.0722]).map(|(v, k)| v * k).sum::<f32>() };
    let contrast = |a: &str, b: &str| { let (a, b) = (light(a), light(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) };
    for (i, k) in SKINS.iter().enumerate() {
        assert!(!SKINS[..i].iter().any(|o| o.name == k.name), "doublon {}", k.name);
        assert!([k.bg.0, k.bg.1, k.text, k.accent, k.line, k.bar.0, k.bar.1, k.title].iter().all(|c| hex(c)), "{}", k.name);
        // Noms et titres lisibles sur le fond.
        assert!(contrast(k.text, k.bg.0).min(contrast(k.text, k.bg.1)) >= 3.5, "texte de {}", k.name);
        let under = if k.head == skins::Head::Bare { k.bg.0 } else { k.bar.0 };
        assert!(contrast(k.title, under) >= 2.2, "titre de {} : {}", k.name, contrast(k.title, under));
    }
    assert!(FAMILIES.iter().all(|f| SKINS.iter().filter(|k| k.family == *f).count() == 10));
    let _u = ui();
    dispatch(App::organize);
    for k in &SKINS {
        dispatch(|a| a.set_skin(k.name));
        assert!(get(|a| a.store.settings.skin == k.name && a.store.settings.accent == k.accent));
    }
    dispatch(|a| a.set_skin(""));
    assert!(get(|a| a.store.settings.skin.is_empty() && a.store.settings.blur));
}

/// Enregistre toutes les vignettes et une vraie zone de quelques skins dans PARCELLES_RENDU.
#[test]
fn render_skins() {
    let Ok(dir) = std::env::var("PARCELLES_RENDU") else { return };
    let _u = ui();
    dispatch(App::organize);
    get(|a| {
        let s = crate::gfx::Surface::new(5 * 200 + 10, 10 * 122 + 10).unwrap();
        a.gfx.paint(&s, 1.0, |g| for (i, k) in crate::skins::SKINS.iter().enumerate() {
            crate::skins::thumbnail(g, k, crate::gfx::rc(10.0 + (i / 10) as f32 * 200.0, 10.0 + (i % 10) as f32 * 122.0, 190.0, 112.0));
        }).unwrap();
        s.save(&format!("{dir}/skins.bmp"));
    });
    for (n, k) in crate::skins::SKINS.iter().enumerate().filter(|(n, _)| n % 5 == 0 || *n == 35) {
        dispatch(|a| a.set_skin(k.name));
        get(|a| {
            a.paint_zone(1);
            a.zones[1].surface.as_ref().unwrap().save(&format!("{dir}/zone{n:02}.bmp"));
        });
    }
}

/// Tout texte passé à tr, trf ou count doit exister dans la table, avec les mêmes trous dans chaque langue.
#[test]
fn every_text_is_translated() {
    use crate::lang::{LANGUAGES, TEXTS};
    let keys: Vec<&str> = TEXTS.iter().map(|r| r[0]).collect();
    for (i, r) in TEXTS.iter().enumerate() {
        assert!(!keys[..i].contains(&r[0]), "doublon : {}", r[0]);
        for (t, l) in r.iter().zip(LANGUAGES) {
            assert!(!t.trim().is_empty(), "{} : {} manque", r[0], l.1);
            assert_eq!(t.matches("{}").count(), r[0].matches("{}").count(), "{} en {}", r[0], l.1);
            assert_eq!((t.starts_with(' '), t.ends_with('…')), (r[0].starts_with(' '), r[0].ends_with('…')), "{} en {}", r[0], l.1);
        }
    }
    let sources = [include_str!("app.rs"), include_str!("settings.rs"), include_str!("dialogs.rs"), include_str!("overlay.rs"),
                   include_str!("zone.rs"), include_str!("win.rs"), include_str!("config.rs"), include_str!("organizer.rs"), include_str!("skins.rs"), include_str!("update.rs")];
    let mut used = 0;
    for s in sources {
        for call in ["tr(\"", "trf(\"", "\"{} "] {
            for (at, _) in s.match_indices(call) {
                let text = &s[at + if call.starts_with('"') { 1 } else { call.len() }..];
                if text.starts_with("{} –") {
                    continue;
                }
                let key = text[..text.find('"').unwrap()].replace("\\\\", "\\");
                assert!(keys.contains(&key.as_str()), "non traduit : {key}");
                used += 1;
            }
        }
    }
    assert!(used > 140, "{used}");
    let lists = o::auto_titles().into_iter().chain(o::VIRTUAL.iter().map(|v| v.1)).chain(ACCENTS.iter().map(|c| c.1)).chain(app::HOTKEYS.iter().map(|h| h.1))
        .chain(crate::skins::FAMILIES).chain(crate::skins::SKINS.iter().map(|k| k.name))
        .chain(["Avant rangement automatique", "Avant application des règles", "Avant restauration", "Avant annulation", "Avant retour sur le Bureau"]);
    lists.for_each(|k| assert!(keys.contains(&k), "non traduit : {k}"));
}

#[test]
fn language_changes_live_and_keeps_user_titles() {
    let _u = ui();
    dispatch(App::organize);
    dispatch(|a| a.add_zone(one(vec![Tab::named("Mes trucs")])));
    dispatch(App::open_settings);
    let titles = || get(|a| o::static_tabs(&mut a.store.zones).map(|t| t.title.clone()).collect::<Vec<_>>());
    assert_eq!(titles(), ["Documents", "Images", "Autres", "Mes trucs"]);
    let rules = get(|a| a.store.rules.clone());
    dispatch(|a| a.set_language("de"));
    assert_eq!(titles(), ["Dokumente", "Bilder", "Andere", "Mes trucs"]);
    // Les règles gardent leurs clés : le rangement marche dans toutes les langues.
    assert_eq!(get(|a| a.store.rules.clone()), rules);
    dispatch(App::apply_rules);
    assert_eq!(get(|a| a.store.zones[0].tabs[0].items.len()), 2);
    // Rendu de chaque page dans chaque langue ; les titres du menu tiennent dans leur colonne.
    let dir = std::env::var("PARCELLES_RENDU").ok();
    for (code, ..) in crate::lang::LANGUAGES {
        dispatch(|a| a.set_language(code));
        for page in 0..7 {
            dispatch(|a| a.show_page(page));
            if let Some(d) = &dir {
                get(|a| a.settings.as_ref().unwrap().surface.as_ref().unwrap().save(&format!("{d}/{code}{page}.bmp")));
            }
        }
        for p in crate::settings::PAGES {
            let w = get(|a| a.gfx.measure(crate::lang::tr(p), crate::gfx::Font::Body, 9999.0).0);
            assert!(w <= 156.0, "{code} : {p} ({w})");
        }
    }
    dispatch(|a| a.set_language("fr"));
    assert_eq!(titles(), ["Documents", "Images", "Autres", "Mes trucs"]);
}

#[test]
fn undo_puts_files_back_where_they_were() {
    let u = ui();
    let before = u.t.list();
    // Un homonyme attend déjà dans le dossier de Parcelles : « a.pdf » y devient « a (2).pdf ».
    std::fs::create_dir_all(u.t.filed("")).unwrap();
    std::fs::write(u.t.filed("a.pdf"), "autre").unwrap();
    std::fs::write(u.t.path("lien.url"), "[InternetShortcut]\r\nURL=https://exemple.fr").unwrap();
    let p = get(|a| a.preview().unwrap());
    assert_eq!((p.files, p.shortcuts, p.folders), (4, 1, 1));
    assert_eq!(u.t.list().len(), before.len() + 1, "l'aperçu ne déplace rien");
    dispatch(App::organize);
    assert_eq!(names(&u.t.list()), ["dossier"]);
    assert_eq!(std::fs::read_to_string(u.t.filed("a (2).pdf")).unwrap(), "x");
    dispatch(App::undo);
    let mut back = u.t.list();
    assert!(back.iter().any(|p| p.ends_with("lien.url")));
    back.retain(|p| !p.ends_with("lien.url"));
    assert_eq!(sorted(back), sorted(before));
    assert_eq!(std::fs::read_to_string(u.t.path("a.pdf")).unwrap(), "x");
    assert_eq!(std::fs::read_to_string(u.t.filed("a.pdf")).unwrap(), "autre");
    assert!(get(|a| a.store.zones.is_empty() && a.store.rules.is_empty() && a.store.undo.is_none() && a.store.origins.is_empty()));
    // Une fois annulé, plus rien ne repart.
    dispatch(App::sync);
    assert_eq!(u.t.list().len(), 6);
}

#[test]
fn undo_keeps_previous_zones() {
    let u = ui();
    let t = Tab::named("À moi");
    let id = t.id.clone();
    dispatch(|a| a.add_zone(one(vec![t])));
    dispatch(|a| a.assign(&[u.t.path("a.pdf"), u.t.path("dossier")], &id, None));
    dispatch(App::organize);
    assert!(get(|a| a.find_tab(&id).is_none()));
    // L'annulation survit à un redémarrage.
    dispatch(|a| { let _ = a.store.save(); });
    assert!(Store::open(&u.t.0).undo.is_some());
    dispatch(App::undo);
    assert_eq!(sorted(names(&get(|a| a.find_tab(&id).unwrap().items.clone()))), ["a.pdf", "dossier"]);
    assert_eq!(sorted(names(&u.t.list())), ["b.txt", "c.png", "d.zzz"]);
    dispatch(App::sync);
    assert_eq!(u.t.list().len(), 3);
}

#[test]
fn put_back_empties_zones_and_retries_locked_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let u = ui();
    dispatch(App::organize);
    let first = get(|a| o::static_tabs(&mut a.store.zones).next().unwrap().id.clone());
    dispatch(|a| a.assign(&[u.t.path("dossier")], &first, None));
    dispatch(|a| a.add_zone(one(vec![Tab { kind: "portal".into(), path: u.t.0.display().to_string(), ..Tab::named("Direct") }])));
    dispatch(|a| a.set_hide_native(true));
    assert!(u.t.list().is_empty());
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(u.t.filed("a.pdf")).unwrap();
    dispatch(App::put_back);
    assert_eq!(sorted(names(&u.t.list())), ["b.txt", "c.png", "d.zzz", "dossier"]);
    assert_eq!(names(&get(App::stranded)), ["a.pdf"]);
    assert_eq!(get(|a| a.store.zones.iter().map(|z| z.tab().title.clone()).collect::<Vec<_>>()), ["Direct"]);
    drop(lock);
    dispatch(App::sync);
    assert_eq!(u.t.list().len(), 5);
    assert!(get(App::stranded).is_empty());
}

#[test]
fn rename_keeps_extension_and_names_the_blocker() {
    use std::os::windows::fs::OpenOptionsExt;
    for (path, typed, want) in [("C:\\a\\Budget.xlsx", "Nouveau", "Nouveau.xlsx"), ("C:\\a\\Budget.XLSX", "Rapport v1.2", "Rapport v1.2.XLSX"),
                                ("C:\\a\\b.txt", "b.md", "b.md"), ("C:\\a\\b.txt", "c.TXT", "c.TXT"), ("C:\\a\\LISEZMOI", "lu", "lu")] {
        assert_eq!(o::keep_extension(path, typed), want);
    }
    let u = ui();
    let (t, lnk) = (Tab::default(), u.t.path("run.exe - Raccourci.url"));
    let id = t.id.clone();
    dispatch(|a| a.add_zone(one(vec![t])));
    // Un raccourci tout juste créé reste sur le Bureau, le temps d'être nommé.
    std::fs::write(&lnk, "[InternetShortcut]").unwrap();
    dispatch(|a| { a.find_tab(&id).unwrap().items.push(lnk.clone()); a.sync() });
    assert!(exists(&lnk));
    dispatch(|a| a.assign(&[u.t.path("b.txt"), u.t.path("dossier"), lnk.clone()], &id, None));
    assert!(!exists(&lnk), "placé à la main, il part aussitôt");
    let e = zone::entry(&u.t.filed("b.txt"));
    let lock = std::fs::File::options().read(true).share_mode(1).open(&e.path).unwrap();
    assert!(win::in_use(&e.path) && !win::in_use(&u.t.filed("dossier")));
    let why = get(|a| a.rename(&e, "z")).unwrap_err();
    assert!(why.starts_with("Ouverts dans un logiciel : b.txt. Fermez d'abord "), "{why}");
    drop(lock);
    dispatch(|a| a.rename(&e, "z").unwrap());
    assert!(exists(&u.t.filed("z.txt")));
    // Un dossier dont un fichier est ouvert ne peut pas être renommé non plus.
    let d = zone::entry(&u.t.filed("dossier"));
    let lock = std::fs::File::options().write(true).create(true).truncate(false).share_mode(1).open(format!("{}\\n.txt", d.path)).unwrap();
    assert!(get(|a| a.rename(&d, "rebut")).unwrap_err().starts_with("Ouverts dans un logiciel : dossier."));
    drop(lock);
    dispatch(|a| a.rename(&d, "rebut").unwrap());
    assert!(exists(&u.t.filed("rebut")));
}

#[test]
fn update_versions() {
    use crate::update::newer;
    assert_eq!(newer("v1.10.0", "1.9.9").as_deref(), Some("1.10.0"));
    for tag in ["v1.5.0", "1.4.9", "", "v2", "v2.0.0-beta", "v2.0.0.1", "../x"] {
        assert_eq!(newer(tag, "1.5.0"), None, "{tag}");
    }
    let _u = ui();
    get(|a| {
        assert!(a.store.settings.check_updates);
        assert!(!a.update_found(None) && a.store.settings.last_check == 0);
        assert!(a.update_found(Some("v99.0.0".into())));
        assert!(!a.update_found(Some("v99.0.0".into())), "une seule notification par version");
        assert!(a.store.settings.last_check > 0);
    });
}

/// Interroge vraiment GitHub : `cargo test -- --ignored github`.
#[test]
#[ignore]
fn github_answers() {
    let tag = crate::update::latest().expect("GitHub injoignable");
    assert!(tag.starts_with('v'), "{tag}");
}

/// Captures de l'aperçu et de « À propos » (PARCELLES_RENDU).
#[test]
fn preview_and_updates_are_drawn() {
    let _u = ui();
    dispatch(App::open_settings);
    let shot = |n: &str| if let Ok(d) = std::env::var("PARCELLES_RENDU") {
        get(|a| a.settings.as_ref().unwrap().surface.as_ref().unwrap().save(&format!("{d}/{n}.bmp")));
    };
    for l in ["fr", "de", "zh"] {
        dispatch(|a| a.set_language(l));
        dispatch(|a| { let p = a.preview(); a.settings.as_mut().unwrap().preview = p; a.settings_dirty = true });
        shot(&format!("apercu_{l}"));
        dispatch(|a| a.show_page(6));
        dispatch(|a| { a.update_found(Some("v99.0.0".into())); });
        shot(&format!("maj_{l}"));
        dispatch(|a| a.show_page(0));
        assert!(get(|a| a.settings.as_ref().unwrap().preview.is_none()));
    }
    dispatch(App::organize);
    dispatch(|a| a.show_page(0));
    shot("zones_fr");
}
