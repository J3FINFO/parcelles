//! Contenu du Bureau, règles de rangement et disposition automatique (sans interface).
use crate::config::{Rule, Tab, Zone, ACCENTS};
use std::collections::HashSet;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

pub const CATEGORIES: [(&str, &str); 7] = [
    ("Dossiers", ""),
    ("Raccourcis et programmes", "lnk url exe msi bat cmd ps1 appref-ms"),
    ("Documents", "pdf doc docx odt rtf txt md xls xlsx xlsm ods csv ppt pptx odp epub"),
    ("Images", "png jpg jpeg gif bmp webp svg ico tif tiff heic psd"),
    ("Audio et vidéo", "mp3 wav flac ogg m4a aac wma mp4 mkv avi mov wmv webm"),
    ("Archives", "zip rar 7z tar gz bz2 xz iso cab"),
    ("Autres", ""),
];
pub const PATTERN: &str = "Motif";
pub const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

/// Icônes système : (identifiant, nom, affichée par défaut par Windows)
pub const VIRTUAL: [(&str, &str, bool); 5] = [
    (RECYCLE_BIN, "Corbeille", true),
    ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "Ce PC", false),
    ("::{59031A47-3F72-44A7-89C5-5595FE6B30EE}", "Dossier personnel", false),
    ("::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", "Réseau", false),
    ("::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", "Panneau de configuration", false),
];

pub fn is_virtual(p: &str) -> bool {
    p.starts_with("::")
}

pub fn norm(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

pub fn parent(p: &str) -> &str {
    p.trim_end_matches('\\').rfind('\\').map_or("", |i| if p[..i].ends_with(':') { &p[..=i] } else { &p[..i] })
}

pub fn file_name(p: &str) -> &str {
    let t = p.trim_end_matches('\\');
    t.rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or(p)
}

pub fn extension(p: &str) -> String {
    Path::new(file_name(p)).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
}

pub fn display_name(p: &str) -> String {
    if is_virtual(p) {
        return VIRTUAL.iter().find(|v| v.0 == p).map_or(p, |v| v.1).to_string();
    }
    let name = file_name(p);
    match extension(p).as_str() {
        "lnk" | "url" => name[..name.len() - 4].to_string(),
        _ => name.to_string(),
    }
}

/// Éléments visibles d'un dossier (ni cachés ni système).
pub fn list_folder(folder: &str) -> std::io::Result<Vec<String>> {
    let mut out: Vec<String> = std::fs::read_dir(folder)?
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.file_attributes() & 0x6 == 0))
        .map(|e| e.path().to_string_lossy().into_owned())
        .collect();
    out.sort_by_key(|p| p.to_lowercase());
    Ok(out)
}

pub fn category_of(p: &str) -> &'static str {
    if is_virtual(p) {
        return CATEGORIES[1].0;
    }
    if Path::new(p).is_dir() {
        return CATEGORIES[0].0;
    }
    let ext = extension(p);
    CATEGORIES.iter().find(|c| !ext.is_empty() && c.1.split(' ').any(|e| e == ext)).map_or("Autres", |c| c.0)
}

fn wildcard(p: &[char], s: &[char]) -> bool {
    match (p.first(), s.first()) {
        (None, None) => true,
        (Some('*'), _) => wildcard(&p[1..], s) || (!s.is_empty() && wildcard(p, &s[1..])),
        (Some('?'), Some(_)) => wildcard(&p[1..], &s[1..]),
        (Some(a), Some(b)) if a == b => wildcard(&p[1..], &s[1..]),
        _ => false,
    }
}

pub fn matches(rule: &Rule, path: &str) -> bool {
    if rule.category != PATTERN {
        return category_of(path) == rule.category;
    }
    let name: Vec<char> = file_name(path).to_lowercase().chars().collect();
    rule.pattern.split(';').map(str::trim).filter(|p| !p.is_empty()).any(|p| {
        let mut p: Vec<char> = p.to_lowercase().chars().collect();
        p.dedup_by(|a, b| *a == '*' && *b == '*');
        wildcard(&p, &name)
    })
}

pub fn static_tabs(zones: &mut [Zone]) -> impl Iterator<Item = &mut Tab> {
    zones.iter_mut().flat_map(|z| z.tabs.iter_mut()).filter(|t| !t.is_portal())
}

fn tab_by_id<'a>(zones: &'a mut [Zone], id: &str) -> Option<&'a mut Tab> {
    static_tabs(zones).find(|t| t.id == id)
}

fn still_there(p: &str, desktop: &HashSet<String>, dirs: &HashSet<String>) -> bool {
    if is_virtual(p) || p.starts_with("\\\\") {
        return true;
    }
    let dir = parent(p);
    if dirs.contains(&norm(dir)) {
        return desktop.contains(&norm(p));
    }
    // Un disque débranché ne doit pas vider la zone.
    Path::new(p).exists() || !Path::new(dir).is_dir()
}

fn target_of(zones: &mut [Zone], rules: &[Rule], p: &str) -> Option<String> {
    let ids: HashSet<String> = static_tabs(zones).map(|t| t.id.clone()).collect();
    rules.iter().find(|r| ids.contains(&r.tab_id) && matches(r, p)).map(|r| r.tab_id.clone())
}

/// Retire ce qui n'existe plus et range les nouveautés. Renvoie vrai si quelque chose a changé.
///
/// `adopt_all` garantit que tout élément du Bureau figure dans une zone : c'est
/// indispensable quand les icônes de Windows sont masquées.
pub fn reconcile(zones: &mut Vec<Zone>, rules: &[Rule], desktop_items: &[String], desktop_dirs: &[String],
                 adopt_all: bool) -> bool {
    let desktop: HashSet<String> = desktop_items.iter().map(|p| norm(p)).collect();
    let dirs: HashSet<String> = desktop_dirs.iter().map(|p| norm(p)).collect();
    let (mut changed, mut seen) = (false, HashSet::new());
    for t in static_tabs(zones) {
        let before = t.items.len();
        t.items.retain(|p| !seen.contains(&norm(p)) && still_there(p, &desktop, &dirs) && seen.insert(norm(p)));
        changed |= t.items.len() != before;
    }
    for p in desktop_items.iter().filter(|p| !seen.contains(&norm(p))) {
        let mut id = target_of(zones, rules, p);
        if id.is_none() && adopt_all {
            id = static_tabs(zones).find(|t| t.catch_all).map(|t| t.id.clone());
            if id.is_none() {
                let t = Tab { catch_all: true, ..Tab::named("Non classés") };
                id = Some(t.id.clone());
                zones.push(Zone { tabs: vec![t], ..Default::default() });
            }
        }
        if let Some(t) = id.and_then(|id| tab_by_id(zones, &id)) {
            t.items.push(p.clone());
            changed = true;
        }
    }
    changed
}

/// Range de nouveau tous les éléments du Bureau qui répondent à une règle.
pub fn apply_rules(zones: &mut [Zone], rules: &[Rule], desktop_items: &[String]) {
    for p in desktop_items {
        let Some(id) = target_of(zones, rules, p) else { continue };
        let n = norm(p);
        if tab_by_id(zones, &id).is_some_and(|t| t.items.iter().any(|i| norm(i) == n)) {
            continue;
        }
        static_tabs(zones).for_each(|t| t.items.retain(|i| norm(i) != n));
        tab_by_id(zones, &id).unwrap().items.push(p.clone());
    }
}

/// Crée une zone par catégorie présente. area = (x, y, w, h).
pub fn auto_layout(items: &[String], area: (i32, i32, i32, i32), icon: i32) -> (Vec<Zone>, Vec<Rule>) {
    let groups: Vec<(&str, Vec<String>)> = CATEGORIES.iter()
        .map(|c| (c.0, items.iter().filter(|p| category_of(p) == c.0).cloned().collect::<Vec<_>>()))
        .filter(|(c, v)| !v.is_empty() || *c == "Autres")
        .collect();
    let (gap, margin) = (crate::geometry::GAP, 2 * crate::geometry::GAP);
    let cols = (groups.len() as i32 + 1) / 2;
    let w = ((area.2 - 2 * margin - (cols - 1) * gap) / cols).min(420);
    let max_h = (area.3 - 2 * margin - gap) / 2;
    let per_row = ((w - 20) / (icon + 36)).max(1);
    let (mut zones, mut rules, mut y) = (vec![], vec![], 0);
    for (i, (cat, paths)) in groups.into_iter().enumerate() {
        if i % 2 == 0 {
            y = area.1 + margin;
        }
        let rows = ((paths.len() as i32 + per_row - 1) / per_row).max(1);
        let h = (56 + rows * (icon + 54)).min(max_h).max(150);
        let tab = Tab { items: paths, catch_all: cat == "Autres", ..Tab::named(cat) };
        if !tab.catch_all {
            rules.push(Rule { category: cat.into(), pattern: String::new(), tab_id: tab.id.clone() });
        }
        zones.push(Zone { x: area.0 + margin + (i as i32 / 2) * (w + gap), y, w, h, tabs: vec![tab],
                          accent: ACCENTS[i % ACCENTS.len()].0.into(), ..Default::default() });
        y += h + gap;
    }
    (zones, rules)
}
