//! Transfert des raccourcis et des fichiers entre le Bureau et les dossiers de Parcelles.
//!
//! Les fichiers placés dans une zone vont dans « Documents\\Parcelles ». Ce dossier est aussi celui
//! de l'utilisateur : seuls les fichiers passés par une zone (liste `moved`) retournent sur le Bureau.
//!
//! Un raccourci placé dans une zone quitte réellement le Bureau pour la réserve. À l'inverse,
//! tout raccourci de la réserve qui n'appartient plus à aucune zone retourne sur le Bureau :
//! zone supprimée, configuration perdue ou arrêt en plein transfert, rien ne reste caché.
use crate::config::Zone;
use crate::organizer::{extension, file_name, list_folder, norm, parent, static_tabs};
use std::collections::{BTreeMap, HashSet};
use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::time::Duration;

/// Un fichier tout juste créé est peut-être encore en cours de nommage ou de téléchargement.
const SETTLE: Duration = Duration::from_secs(60);

pub fn is_shortcut(p: &str) -> bool {
    matches!(extension(p).as_str(), "lnk" | "url")
}

/// Déplace sans jamais écraser : « Nom.lnk » devient « Nom (2).lnk » si le nom est pris.
fn move_into(from: &str, dir: &str) -> Result<String> {
    let name = Path::new(file_name(from));
    let (stem, ext) = if Path::new(from).is_dir() { (name.to_string_lossy(), "".into()) }
                      else { (name.file_stem().unwrap_or_default().to_string_lossy(), name.extension().unwrap_or_default().to_string_lossy()) };
    for n in 1..1000 {
        let to = if n == 1 { format!("{dir}\\{}", file_name(from)) } else { format!("{dir}\\{stem} ({n}){}{ext}", if ext.is_empty() { "" } else { "." }) };
        if Path::new(&to).exists() {
            continue;
        }
        match std::fs::rename(from, &to) {
            // Bureau situé sur un autre disque.
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                std::fs::copy(from, &to)?;
                if let Err(e) = std::fs::remove_file(from) {
                    let _ = std::fs::remove_file(&to);
                    return Err(e);
                }
            }
            r => r?,
        }
        return Ok(to);
    }
    Err(Error::other("aucun nom libre"))
}

/// Rend un élément au Bureau : à sa place et sous son nom d'origine si possible, sinon sur le premier Bureau de `dirs`.
fn give_back(p: &str, dirs: &[String], origins: &BTreeMap<String, String>) -> Option<String> {
    if let Some(from) = origins.get(&norm(p)) {
        let known = dirs.iter().any(|d| norm(d) == norm(parent(from)));
        if known && !Path::new(from).exists() && std::fs::rename(p, from).is_ok() {
            return Some(from.clone());
        }
    }
    move_into(p, dirs.first()?).ok()
}

fn is_partial(p: &str) -> bool {
    matches!(extension(p).as_str(), "crdownload" | "part" | "partial" | "download" | "tmp")
}

fn is_recent(p: &str) -> bool {
    let Ok(m) = std::fs::metadata(p) else { return true };
    // Une date dans le futur ne doit pas bloquer le transfert : elle compte comme ancienne.
    [m.created(), m.modified()].into_iter().flatten().any(|t| t.elapsed().is_ok_and(|d| d < SETTLE))
}

#[derive(Default)]
pub struct Collected {
    /// Ancien et nouvel emplacement de chaque élément transféré.
    pub moved: Vec<(String, String)>,
    /// Noms refusés par Windows (protégés ou ouverts) : ils restent de simples références.
    pub refused: Vec<String>,
    /// Des fichiers trop récents attendent un prochain passage.
    pub waiting: bool,
}

/// Transfère les éléments du Bureau présents dans une zone : raccourcis vers `reserve`, fichiers vers `files`.
/// Un dossier n'est déplacé que s'il figure dans `asked`, c'est-à-dire si l'utilisateur l'a lui-même placé là.
/// `now` : l'utilisateur vient de le demander, ne pas attendre que les fichiers récents se stabilisent.
pub fn collect(zones: &mut [Zone], desktop_dirs: &[String], reserve: &str, files: Option<&str>, now: bool, asked: &HashSet<String>) -> Collected {
    let dirs: HashSet<String> = desktop_dirs.iter().map(|d| norm(d)).collect();
    let mut out = Collected::default();
    let mut folders = vec![];
    for p in static_tabs(zones).flat_map(|t| t.items.iter_mut()) {
        let is_dir = Path::new(p.as_str()).is_dir();
        if !dirs.contains(&norm(parent(p))) || !(is_dir && asked.contains(&norm(p)) || Path::new(p.as_str()).is_file()) {
            continue;
        }
        let Some(dir) = (if is_shortcut(p) && !is_dir { Some(reserve) } else { files }) else { continue };
        if !is_dir && !is_shortcut(p) && (is_partial(p) || !now && is_recent(p)) {
            out.waiting = true;
            continue;
        }
        match std::fs::create_dir_all(dir).and_then(|_| move_into(p, dir)) {
            Ok(to) => {
                if is_dir {
                    folders.push((p.clone(), to.clone()));
                }
                out.moved.push((p.clone(), to.clone()));
                *p = to;
            }
            Err(_) => out.refused.push(crate::organizer::display_name(p)),
        }
    }
    folders.iter().for_each(|(from, to)| follow(zones, from, to));
    out
}

/// Un dossier a changé de place : les zones qui l'affichent, ou qui pointent vers son contenu, le suivent.
fn follow(zones: &mut [Zone], from: &str, to: &str) {
    for p in zones.iter_mut().flat_map(|z| z.tabs.iter_mut()).flat_map(|t| t.items.iter_mut().chain([&mut t.path])) {
        let inside = p.get(..from.len()).is_some_and(|s| s.to_lowercase() == from.to_lowercase());
        if inside && (p.len() == from.len() || p[from.len()..].starts_with('\\')) {
            *p = format!("{to}{}", &p[from.len()..]);
        }
    }
}

fn placed(zones: &mut [Zone]) -> HashSet<String> {
    static_tabs(zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).collect()
}

/// Rend au Bureau les fichiers transférés qui ne sont plus dans aucune zone.
pub fn release_files(zones: &mut [Zone], moved: &[String], dirs: &[String], origins: &BTreeMap<String, String>) -> Vec<String> {
    let used = placed(zones);
    let mut back = vec![];
    for p in moved.iter().filter(|p| !used.contains(&norm(p)) && Path::new(p.as_str()).exists()) {
        let Some(to) = give_back(p, dirs, origins) else { continue };
        if Path::new(&to).is_dir() {
            follow(zones, p, &to);
        }
        back.push(to);
    }
    back
}

/// Fichiers de `files` absents des zones et jamais transférés : renommés ou déposés là par l'utilisateur.
pub fn newcomers(zones: &mut [Zone], moved: &[String], files: &str) -> Vec<String> {
    let mut known = placed(zones);
    known.extend(moved.iter().map(|p| norm(p)));
    list_folder(files).unwrap_or_default().into_iter()
        .filter(|p| !known.contains(&norm(p)) && !is_partial(p) && Path::new(p).is_file()).collect()
}

/// Met à jour la liste des fichiers transférés : ceux des zones, et ceux qui n'ont pas encore pu être rendus.
pub fn tracked(zones: &mut [Zone], moved: &[String], files: &str) -> Vec<String> {
    let used = placed(zones);
    static_tabs(zones).flat_map(|t| t.items.iter()).filter(|p| norm(parent(p)) == norm(files))
        .chain(moved.iter().filter(|p| !used.contains(&norm(p)) && Path::new(p.as_str()).exists())).cloned().collect()
}

/// Rend au Bureau les raccourcis de la réserve qui ne sont plus dans aucune zone.
pub fn release(zones: &mut [Zone], dirs: &[String], reserve: &str, origins: &BTreeMap<String, String>) -> Vec<String> {
    let used: HashSet<String> = static_tabs(zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).collect();
    list_folder(reserve).unwrap_or_default().iter().filter(|p| !used.contains(&norm(p)))
        .filter_map(|p| give_back(p, dirs, origins)).collect()
}

/// Éléments qui devraient être revenus sur le Bureau, mais que Windows a refusé de déplacer.
pub fn stranded(zones: &mut [Zone], moved: &[String], reserve: &str) -> Vec<String> {
    let used = placed(zones);
    moved.iter().cloned().chain(list_folder(reserve).unwrap_or_default())
        .filter(|p| !used.contains(&norm(p)) && Path::new(p).exists()).collect()
}

/// Après la restauration d'une disposition : retrouve les raccourcis et fichiers qui ont changé de côté depuis.
pub fn relink(zones: &mut [Zone], places: &[String]) {
    for p in static_tabs(zones).flat_map(|t| t.items.iter_mut()) {
        if places.iter().any(|d| norm(d) == norm(parent(p))) && !Path::new(p.as_str()).exists() {
            if let Some(q) = places.iter().map(|d| format!("{d}\\{}", file_name(p))).find(|q| Path::new(q).exists()) {
                *p = q;
            }
        }
    }
}
