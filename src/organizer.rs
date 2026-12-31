//! Contenu du Bureau, règles de rangement et disposition automatique (sans interface).
use crate::config::{Rule, Tab, Zone, ACCENTS};
use crate::lang::tr;
use std::collections::HashSet;
use std::io::Read;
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
pub const FOLDERS: &str = CATEGORIES[0].0;
const PROGRAMS: &str = CATEGORIES[1].0;
const OTHERS: &str = CATEGORIES[6].0;
const WEB: &str = "Sites web";
const APPS: &str = "Applications";
const OTHER_DOCUMENTS: &str = "Autres documents";
const UNSORTED: &str = "Non classés";
/// Suffixe que Windows donne aux raccourcis, selon sa langue.
const SHORTCUT_SUFFIXES: [&str; 7] = [" - Raccourci", " - Shortcut", " - Acceso directo", " - Verknüpfung", " - Collegamento", " - Atalho", " - 快捷方式"];

/// Sous-catégories de documents, par extension : (nom, extensions)
const DOCUMENT_KINDS: [(&str, &str); 4] = [
    ("PDF", "pdf"),
    ("Tableurs", "xls xlsx xlsm ods csv"),
    ("Textes", "doc docx odt rtf txt md"),
    ("Présentations", "ppt pptx odp"),
];

/// Sous-catégories de programmes : (nom, mots cherchés dans le nom puis dans la cible du raccourci).
/// La première qui convient l'emporte.
const PROGRAM_KINDS: [(&str, &[&str]); 6] = [
    ("Jeux", &["steam://", "steamapps", "com.epicgames", "epic games", "\\jeux\\", "\\games\\", "curseforge", "ea desktop", "xbox",
               "call of duty", "diablo", "battle.net", "ubisoft", "gog galaxy", "riot games", "minecraft"]),
    ("Dev et IA", &["jetbrains", "pycharm", "webstorm", "rustrover", "vs code", "visual studio", "android studio", "github", "notepad++",
                    "docker", "resourcehacker", "relyze", "ghidra", "bootstrap studio", "scratch 3", "claude", "codex", "lm studio",
                    "ollama", "hermes-agent"]),
    ("Internet", &["putty", "winscp", "filezilla", "network scanner", "netviewer", "tcpview", "wireshark", "tp-link", "vpn", "deluge",
                   "qbittorrent", "firefox", "chrome.exe", "msedge.exe", "tor browser", "thunderbird", "discord", "whatsapp", "telegram",
                   "teamviewer", "anydesk", "synology"]),
    ("Multimédia", &["videolan", "obs-studio", "audacity", "winamp", "video converter", "videodownloader", "imagemagick", "iptv",
                     "ibo player", "spotify", "photoshop", "gimp", "blender", "handbrake", "kodi", "xonar", "youtube", "compressjpg", "foscam"]),
    ("Bureautique", &["microsoft office", "winword", "excel.exe", "powerpnt", "libreoffice", "power bi", "autocad", "pdfcraft", "openboard"]),
    ("Système", &["cpu-z", "gpu-z", "hwinfo", "crystaldisk", "ccleaner", "7-zip", "winrar", "easyuefi", "raw copy", "cdburnerxp", "clonecd",
                  "system examiner", "password recovery", "macrorecorder", "stardock", "shutdown", "privacy"]),
];
/// En dessous, une catégorie n'est pas découpée en onglets.
const SPLIT_FROM: usize = 12;
/// En dessous, une sous-catégorie n'a pas son propre onglet.
const TAB_FROM: usize = 3;
/// En dessous, images, médias, archives et divers partagent une même zone.
const ALONE_FROM: usize = 8;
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

/// Nom à donner à `path` quand l'utilisateur a saisi `typed` : une extension oubliée est remise,
/// sauf s'il en a choisi une autre connue. « Rapport v1.2 » n'a pas pour extension « 2 ».
pub fn keep_extension(path: &str, typed: &str) -> String {
    let (old, new) = (extension(path), extension(typed));
    let known = CATEGORIES.iter().any(|c| c.1.split(' ').any(|e| !e.is_empty() && e == new));
    if old.is_empty() || new == old || known { typed.to_string() } else { format!("{typed}{}", &path[path.len() - old.len() - 1..]) }
}

pub fn display_name(p: &str) -> String {
    if is_virtual(p) {
        return VIRTUAL.iter().find(|v| v.0 == p).map_or(p, |v| tr(v.1)).to_string();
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

/// Toutes les catégories proposées dans les règles, sous-catégories comprises.
pub fn rule_categories() -> Vec<&'static str> {
    CATEGORIES.iter().filter(|c| c.0 != OTHERS).flat_map(|c| std::iter::once(c.0).chain(kinds(c.0))).collect()
}

/// Titres que le rangement automatique donne aux onglets.
pub fn auto_titles() -> Vec<&'static str> {
    rule_categories().into_iter().chain([OTHERS, APPS, OTHER_DOCUMENTS, UNSORTED]).collect()
}

fn kinds(category: &str) -> Vec<&'static str> {
    match category {
        "Documents" => DOCUMENT_KINDS.iter().map(|k| k.0).collect(),
        PROGRAMS => PROGRAM_KINDS.iter().map(|k| k.0).chain([WEB]).collect(),
        _ => vec![],
    }
}

fn has_ext(list: &str, ext: &str) -> bool {
    !ext.is_empty() && list.split(' ').any(|e| e == ext)
}

/// Début d'un raccourci : la cible y figure en clair, sans devoir la résoudre (donc sans réveiller un disque réseau).
fn shortcut_bytes(p: &str) -> Vec<u8> {
    let mut v = vec![];
    if let Ok(f) = std::fs::File::open(p) {
        let _ = f.take(16 * 1024).read_to_end(&mut v);
    }
    v
}

fn program_kind(name: &str, target: &[u8]) -> Option<&'static str> {
    // Sans les octets nuls, le texte UTF-16 d'un .lnk se lit comme de l'ASCII.
    let target: Vec<u8> = target.iter().copied().filter(|b| *b != 0).collect();
    [name.to_lowercase(), String::from_utf8_lossy(&target).to_lowercase()].iter()
        .find_map(|text| PROGRAM_KINDS.iter().find(|k| k.1.iter().any(|w| text.contains(w))).map(|k| k.0))
}

/// Catégorie et, s'il y a lieu, sous-catégorie d'un élément.
pub fn classify(p: &str) -> (&'static str, Option<&'static str>) {
    if is_virtual(p) {
        return (PROGRAMS, None);
    }
    if Path::new(p).is_dir() {
        return (CATEGORIES[0].0, None);
    }
    let by_ext = |ext: &str| {
        let c = CATEGORIES.iter().find(|c| has_ext(c.1, ext)).map_or(OTHERS, |c| c.0);
        (c, DOCUMENT_KINDS.iter().find(|k| has_ext(k.1, ext)).map(|k| k.0))
    };
    let (ext, name) = (extension(p), display_name(p));
    match ext.as_str() {
        "lnk" => {
            let bytes = shortcut_bytes(p);
            // En-tête d'un .lnk : taille 0x4C, puis attributs de la cible à l'octet 24.
            if bytes.len() > 24 && bytes[0] == 0x4c && bytes[24] & 0x10 != 0 {
                return (CATEGORIES[0].0, None);
            }
            // « Budget.xlsx - Raccourci » va avec les tableurs.
            let c = by_ext(&extension(SHORTCUT_SUFFIXES.iter().find_map(|s| name.strip_suffix(s)).unwrap_or(&name)));
            if c.0 != OTHERS && c.0 != PROGRAMS { c } else { (PROGRAMS, program_kind(&name, &bytes)) }
        }
        // Un site reste un site, même si son adresse contient le nom d'un logiciel ; les jeux Steam ou Epic sont aussi des .url.
        "url" => {
            let text = String::from_utf8_lossy(&shortcut_bytes(p)).to_lowercase();
            let game = ["steam://", "com.epicgames"].iter().any(|w| text.contains(w));
            (PROGRAMS, Some(if game { PROGRAM_KINDS[0].0 } else { WEB }))
        }
        _ => match by_ext(&ext) {
            (PROGRAMS, _) => (PROGRAMS, program_kind(&name, &[])),
            c => c,
        },
    }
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
        let (category, kind) = classify(path);
        return category == rule.category || kind == Some(rule.category.as_str());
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

pub fn target_of(zones: &mut [Zone], rules: &[Rule], p: &str) -> Option<String> {
    let ids: HashSet<String> = static_tabs(zones).map(|t| t.id.clone()).collect();
    rules.iter().find(|r| ids.contains(&r.tab_id) && matches(r, p)).map(|r| r.tab_id.clone())
}

/// Retire ce qui n'existe plus et range les nouveautés. Renvoie vrai si quelque chose a changé.
///
/// `adopt_all` garantit que tout élément du Bureau figure dans une zone : c'est
/// indispensable quand les icônes de Windows sont masquées.
///
/// `free` liste les éléments remis exprès sur le Bureau, que les règles doivent y laisser.
pub fn reconcile(zones: &mut Vec<Zone>, rules: &[Rule], free: &mut Vec<String>, desktop_items: &[String],
                 desktop_dirs: &[String], adopt_all: bool) -> bool {
    let desktop: HashSet<String> = desktop_items.iter().map(|p| norm(p)).collect();
    let dirs: HashSet<String> = desktop_dirs.iter().map(|p| norm(p)).collect();
    let (mut changed, mut seen) = (false, HashSet::new());
    let mut gone = HashSet::new();
    for t in static_tabs(zones) {
        let before = t.items.len();
        t.items.retain(|p| {
            let there = still_there(p, &desktop, &dirs);
            if !there {
                gone.insert(file_name(p).to_lowercase());
            }
            there && seen.insert(norm(p))
        });
        changed |= t.items.len() != before;
    }
    // Sorti d'une zone et retrouvé sur le Bureau : l'utilisateur l'y a glissé lui-même.
    free.extend(desktop_items.iter().filter(|p| !seen.contains(&norm(p)) && gone.contains(&file_name(p).to_lowercase())).cloned());
    free.retain(|p| desktop.contains(&norm(p)) && !seen.contains(&norm(p)));
    for p in desktop_items.iter().filter(|p| !seen.contains(&norm(p))) {
        let is_free = free.iter().any(|f| norm(f) == norm(p));
        let mut id = if is_free { None } else { target_of(zones, rules, p) };
        if id.is_none() && adopt_all {
            id = static_tabs(zones).find(|t| t.catch_all).map(|t| t.id.clone());
            if id.is_none() {
                let t = Tab { catch_all: true, ..Tab::named(tr(UNSORTED)) };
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

/// Range des fichiers selon les règles, sinon parmi les éléments non classés. Renvoie vrai si l'un d'eux a trouvé sa place.
pub fn adopt(zones: &mut [Zone], rules: &[Rule], paths: Vec<String>) -> bool {
    let mut changed = false;
    for p in paths {
        let id = target_of(zones, rules, &p).or_else(|| static_tabs(zones).find(|t| t.catch_all).map(|t| t.id.clone()));
        if let Some(t) = id.and_then(|id| tab_by_id(zones, &id)) {
            t.items.push(p);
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

/// Découpe une catégorie en onglets. Renvoie les onglets et leurs règles, de la plus précise à la plus large.
fn split(category: &'static str, items: Vec<String>) -> (Vec<Tab>, Vec<Rule>) {
    let tab = |title: &str, items| Tab { items, sort: "name".into(), ..Tab::named(tr(title)) };
    let rule = |category: &str, t: &Tab| Rule { category: category.into(), pattern: String::new(), tab_id: t.id.clone() };
    let (mut tabs, mut rules, mut rest) = (vec![], vec![], items);
    let whole = rest.len() < SPLIT_FROM;
    for kind in kinds(category).into_iter().filter(|_| !whole) {
        let (inside, outside): (Vec<String>, Vec<String>) = rest.iter().cloned().partition(|p| classify(p).1 == Some(kind));
        if inside.len() >= TAB_FROM {
            let t = tab(kind, inside);
            rules.push(rule(kind, &t));
            tabs.push(t);
            rest = outside;
        }
    }
    if tabs.is_empty() || !rest.is_empty() {
        let title = match category {
            _ if tabs.is_empty() => category,
            PROGRAMS => APPS,
            _ => OTHER_DOCUMENTS,
        };
        let t = tab(title, rest);
        rules.push(rule(category, &t));
        tabs.insert(if category == PROGRAMS { 0 } else { tabs.len() }, t);
    }
    (tabs, rules)
}

/// Crée une zone par grande catégorie présente, avec des onglets par usage. area = (x, y, w, h).
/// Les dossiers n'en font pas partie : ils restent sur le Bureau.
pub fn auto_layout(items: &[String], area: (i32, i32, i32, i32), icon: i32) -> (Vec<Zone>, Vec<Rule>) {
    let (mut groups, mut small, mut rules): (Vec<Vec<Tab>>, Vec<Tab>, Vec<Rule>) = (vec![], vec![], vec![]);
    for (n, (category, _)) in CATEGORIES.into_iter().enumerate().filter(|(_, c)| c.0 != FOLDERS) {
        let inside: Vec<String> = items.iter().filter(|p| classify(p).0 == category).cloned().collect();
        if inside.is_empty() && category != OTHERS {
            continue;
        }
        let share = n > 2 && inside.len() < ALONE_FROM;
        let (mut tabs, r) = split(category, inside);
        if category == OTHERS {
            tabs[0].catch_all = true;
        } else {
            rules.extend(r);
        }
        if share { small.extend(tabs) } else { groups.push(tabs) }
    }
    if !small.is_empty() {
        groups.push(small);
    }
    let (gap, margin) = (crate::geometry::GAP, 2 * crate::geometry::GAP);
    let cols = (groups.len() as i32 + 1) / 2;
    let share = (area.2 - 2 * margin - (cols - 1) * gap) / cols;
    let max_h = (area.3 - 2 * margin - gap) / 2;
    let (mut zones, mut x) = (vec![], area.0 + margin);
    let mut accents = ACCENTS.iter().cycle();
    while !groups.is_empty() {
        let column: Vec<Vec<Tab>> = groups.drain(..groups.len().min(2)).collect();
        // Beaucoup d'onglets ou d'icônes demandent une colonne plus large.
        let large = column.iter().any(|tabs| tabs.len() > 3 || tabs.iter().any(|t| t.items.len() > 24));
        let w = share.min(if large { 640 } else { 420 });
        let per_row = ((w - 20) / (icon + 36)).max(1);
        let mut y = area.1 + margin;
        for tabs in column {
            let most = tabs.iter().map(|t| t.items.len()).max().unwrap_or(0) as i32;
            let rows = ((most + per_row - 1) / per_row).max(1);
            let h = (56 + rows * (icon + 54)).min(max_h).max(150);
            zones.push(Zone { x, y, w, h, tabs, accent: accents.next().unwrap().0.into(), ..Default::default() });
            y += h + gap;
        }
        x += w + gap;
    }
    (zones, rules)
}
