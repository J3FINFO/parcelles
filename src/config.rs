//! Modèle de données et configuration JSON. Les clés inconnues ou absentes sont tolérées.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Parcelles";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_DATE: &str = "01/01/2027 13:24";
pub const ACCENTS: [(&str, &str); 8] = [
    ("#8DBF67", "Mousse"), ("#4FB3A5", "Lagune"), ("#5C9DE0", "Ciel"), ("#A58BE0", "Lavande"),
    ("#DE7FA7", "Rose"), ("#E2725B", "Brique"), ("#E3A94B", "Ocre"), ("#A9B0A6", "Pierre"),
];
const MAX_AUTO_SNAPSHOTS: usize = 5;

pub fn new_id() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{:x}{:03x}", t, N.fetch_add(1, Ordering::Relaxed) & 0xfff)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tab {
    pub title: String,
    /// « static » (références) ou « portal » (miroir d'un dossier)
    pub kind: String,
    pub items: Vec<String>,
    pub path: String,
    /// manual, name, type, date, size
    pub sort: String,
    /// icons, list
    pub view: String,
    pub catch_all: bool,
    pub id: String,
}

impl Default for Tab {
    fn default() -> Self {
        Tab { title: crate::lang::tr("Nouvelle zone").into(), kind: "static".into(), items: vec![], path: String::new(),
              sort: "manual".into(), view: "icons".into(), catch_all: false, id: new_id() }
    }
}

impl Tab {
    pub fn named(title: &str) -> Self {
        Tab { title: title.into(), ..Default::default() }
    }
    pub fn is_portal(&self) -> bool {
        self.kind == "portal"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub collapsed: bool,
    pub locked: bool,
    /// vide = couleur générale
    pub accent: String,
    pub id: String,
}

impl Default for Zone {
    fn default() -> Self {
        Zone { x: 80, y: 80, w: 380, h: 300, tabs: vec![], active: 0, collapsed: false,
               locked: false, accent: String::new(), id: new_id() }
    }
}

impl Zone {
    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn repair(&mut self) {
        if self.tabs.is_empty() {
            self.tabs.push(Tab::default());
        }
        self.active = self.active.min(self.tabs.len() - 1);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub category: String,
    pub pattern: String,
    pub tab_id: String,
}

/// Plus long délai de survol d'un onglet, en millisecondes.
pub const MAX_HOVER_DELAY: i32 = 800;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Code de langue ; vide = celle de Windows.
    pub language: String,
    pub theme: String,
    /// Nom du skin des zones ; vide = habillage d'origine, qui suit le thème.
    pub skin: String,
    pub accent: String,
    pub opacity: i32,
    pub blur: bool,
    pub icon_size: i32,
    pub show_labels: bool,
    pub hide_native: bool,
    pub dblclick_hide: bool,
    pub hover_expand: bool,
    /// Afficher un onglet quand la souris s'y arrête, après `hover_delay` millisecondes.
    pub hover_tabs: bool,
    pub hover_delay: i32,
    pub snap: bool,
    pub animations: bool,
    pub welcomed: bool,
    pub check_updates: bool,
    /// Dernière recherche réussie, en secondes depuis 1970.
    pub last_check: u64,
    /// Dernier numéro publié connu, et celui déjà signalé par une notification.
    pub latest: String,
    pub notified: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { language: String::new(), theme: "dark".into(), skin: String::new(), accent: ACCENTS[0].0.into(), opacity: 62, blur: true,
                   icon_size: 48, show_labels: true, hide_native: false, dblclick_hide: true,
                   hover_expand: true, hover_tabs: true, hover_delay: 200, snap: true, animations: true, welcomed: false,
                   check_updates: true, last_check: 0, latest: String::new(), notified: String::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub name: String,
    pub date: String,
    pub auto: bool,
    pub zones: Vec<Zone>,
    pub rules: Vec<Rule>,
}

/// État d'avant le dernier rangement, pour pouvoir l'annuler.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo {
    pub zones: Vec<Zone>,
    pub rules: Vec<Rule>,
    pub free: Vec<String>,
    pub moved: Vec<String>,
    pub hide_native: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    settings: Settings,
    zones: Vec<Zone>,
    rules: Vec<Rule>,
    free: Vec<String>,
    moved: Vec<String>,
    origins: BTreeMap<String, String>,
    undo: Option<Undo>,
    snapshots: Vec<Snapshot>,
}

pub struct Store {
    file: PathBuf,
    pub settings: Settings,
    pub zones: Vec<Zone>,
    pub rules: Vec<Rule>,
    /// Éléments remis exprès sur le Bureau : les règles ne les reprennent pas.
    pub free: Vec<String>,
    /// Fichiers transférés du Bureau vers « Documents\Parcelles ».
    pub moved: Vec<String>,
    /// Emplacement d'origine de ce qui a quitté le Bureau, par chemin actuel normalisé.
    pub origins: BTreeMap<String, String>,
    pub undo: Option<Undo>,
    pub snapshots: Vec<Snapshot>,
}

impl Store {
    pub fn open(folder: &Path) -> Store {
        let file = folder.join("config.json");
        let mut data = Data::default();
        if let Ok(bytes) = std::fs::read(&file) {
            match serde_json::from_slice::<Data>(&bytes) {
                Ok(d) => data = d,
                Err(_) => {
                    // Fichier abîmé : on le garde de côté plutôt que de l'écraser.
                    let _ = std::fs::rename(&file, folder.join(format!("config.abime-{}.json", new_id())));
                }
            }
        }
        data.settings.icon_size = data.settings.icon_size.clamp(24, 96);
        data.settings.hover_delay = data.settings.hover_delay.clamp(0, MAX_HOVER_DELAY);
        data.settings.opacity = data.settings.opacity.clamp(0, 100);
        data.zones.iter_mut().for_each(Zone::repair);
        Store { file, settings: data.settings, zones: data.zones, rules: data.rules, free: data.free, moved: data.moved,
                origins: data.origins, undo: data.undo,
                snapshots: data.snapshots }
    }

    /// Dossier où attendent les raccourcis rangés dans les zones.
    pub fn reserve(&self) -> String {
        self.file.with_file_name("Raccourcis").display().to_string()
    }

    /// Images des icônes gardées d'une session à l'autre ; ce dossier peut être effacé sans dommage.
    pub fn icons_dir(&self) -> PathBuf {
        self.file.with_file_name("Icones")
    }

    pub fn save(&self) -> std::io::Result<()> {
        let data = Data { settings: self.settings.clone(), zones: self.zones.clone(),
                          rules: self.rules.clone(), free: self.free.clone(), moved: self.moved.clone(),
                          origins: self.origins.clone(), undo: self.undo.clone(),
                          snapshots: self.snapshots.clone() };
        if let Some(p) = self.file.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tmp = self.file.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&data)?)?;
        std::fs::rename(tmp, &self.file)
    }

    pub fn take_snapshot(&mut self, name: &str, auto: bool) {
        self.snapshots.insert(0, Snapshot { name: name.into(), date: crate::win::now_text(), auto,
                                            zones: self.zones.clone(), rules: self.rules.clone() });
        let mut autos = 0;
        self.snapshots.retain(|s| {
            autos += s.auto as usize;
            !s.auto || autos <= MAX_AUTO_SNAPSHOTS
        });
    }

    /// À appeler avant un rangement : c'est l'état que « Annuler » rétablira.
    pub fn remember(&mut self) {
        self.undo = Some(Undo { zones: self.zones.clone(), rules: self.rules.clone(), free: self.free.clone(),
                                moved: self.moved.clone(), hide_native: self.settings.hide_native });
    }

    pub fn restore_snapshot(&mut self, snap: Snapshot) {
        self.take_snapshot("Avant restauration", true);
        self.zones = snap.zones;
        self.zones.iter_mut().for_each(Zone::repair);
        self.rules = snap.rules;
    }

    pub fn zone(&self, id: &str) -> Option<&Zone> {
        self.zones.iter().find(|z| z.id == id)
    }
    pub fn zone_mut(&mut self, id: &str) -> Option<&mut Zone> {
        self.zones.iter_mut().find(|z| z.id == id)
    }
}
