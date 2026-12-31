//! Transfert des raccourcis entre le Bureau et la réserve de Parcelles.
//!
//! Un raccourci placé dans une zone quitte réellement le Bureau pour la réserve. À l'inverse,
//! tout raccourci de la réserve qui n'appartient plus à aucune zone retourne sur le Bureau :
//! zone supprimée, configuration perdue ou arrêt en plein transfert, rien ne reste caché.
use crate::config::Zone;
use crate::organizer::{extension, file_name, list_folder, norm, parent, static_tabs};
use std::collections::HashSet;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;

pub fn is_shortcut(p: &str) -> bool {
    matches!(extension(p).as_str(), "lnk" | "url")
}

/// Déplace sans jamais écraser : « Nom.lnk » devient « Nom (2).lnk » si le nom est pris.
fn move_into(from: &str, dir: &str) -> Result<String> {
    let name = Path::new(file_name(from));
    let (stem, ext) = (name.file_stem().unwrap_or_default().to_string_lossy(), name.extension().unwrap_or_default().to_string_lossy());
    for n in 1..1000 {
        let to = if n == 1 { format!("{dir}\\{}", file_name(from)) } else { format!("{dir}\\{stem} ({n}).{ext}") };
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

/// Range dans la réserve les raccourcis du Bureau présents dans une zone.
/// Renvoie (nombre transféré, noms refusés par Windows) ; ces derniers restent de simples références.
pub fn collect(zones: &mut [Zone], desktop_dirs: &[String], reserve: &str) -> (usize, Vec<String>) {
    let dirs: HashSet<String> = desktop_dirs.iter().map(|d| norm(d)).collect();
    let (mut moved, mut refused) = (0, vec![]);
    for p in static_tabs(zones).flat_map(|t| t.items.iter_mut()) {
        if !is_shortcut(p) || !dirs.contains(&norm(parent(p))) || !Path::new(p.as_str()).is_file() {
            continue;
        }
        match std::fs::create_dir_all(reserve).and_then(|_| move_into(p, reserve)) {
            Ok(to) => {
                *p = to;
                moved += 1;
            }
            Err(_) => refused.push(crate::organizer::display_name(p)),
        }
    }
    (moved, refused)
}

/// Rend au Bureau les raccourcis de la réserve qui ne sont plus dans aucune zone.
pub fn release(zones: &mut [Zone], desktop: &str, reserve: &str) -> Vec<String> {
    let used: HashSet<String> = static_tabs(zones).flat_map(|t| t.items.iter()).map(|p| norm(p)).collect();
    list_folder(reserve).unwrap_or_default().iter().filter(|p| !used.contains(&norm(p)))
        .filter_map(|p| move_into(p, desktop).ok()).collect()
}

/// Après la restauration d'une disposition : retrouve les raccourcis qui ont changé de côté depuis.
pub fn relink(zones: &mut [Zone], places: &[String]) {
    for p in static_tabs(zones).flat_map(|t| t.items.iter_mut()) {
        if is_shortcut(p) && !Path::new(p.as_str()).exists() {
            if let Some(q) = places.iter().map(|d| format!("{d}\\{}", file_name(p))).find(|q| Path::new(q).exists()) {
                *p = q;
            }
        }
    }
}
