//! Parcelles : organisez le Bureau de Windows en zones.
//!
//! CHANGELOG
//! ---------
//! 1.6.0 (01/01/2027 13:24)
//!   - Icônes affichées bien plus vite : chargées à plusieurs, gardées d'une session à l'autre
//!     (« %APPDATA%\Parcelles\Icones ») et préchargées pour les onglets inactifs.
//!   - Les onglets s'ouvrent au survol, sans cliquer ; réglage et délai dans « Comportement ».
//! 1.5.6 (31/12/2026 16:57)
//!   - Un raccourci tout juste créé reste une minute sur le Bureau, le temps d'être nommé ;
//!     plus rien n'est déplacé pendant un renommage sur le Bureau.
//!   - Renommage ou mise à la corbeille refusés : les éléments ouverts et le logiciel en cause sont cités.
//!   - Renommer un fichier sans taper son extension ne la fait plus perdre.
//!   - Une sélection qui contient la Corbeille garde les actions utiles aux vrais fichiers.
//! 1.5.5 (31/12/2026 16:30)
//!   - « Ranger » montre d'abord ce qui va être déplacé, et où, avant toute action.
//!   - « Annuler le dernier rangement » : zones, règles et fichiers reviennent, sous leur nom d'origine.
//!   - « Tout remettre sur le Bureau », à utiliser avant de désinstaller Parcelles.
//!   - Un fichier ouvert dans un logiciel est signalé, puis rendu au Bureau dès que possible.
//!   - Recherche quotidienne d'une nouvelle version sur GitHub, désactivable ; rien n'est installé seul.
//! 1.5.0 (31/12/2026 16:05)
//!   - Septième langue : chinois simplifié, avec une police adaptée.
//!   - Les vignettes des skins sont traduites elles aussi.
//! 1.4.0 (31/12/2026 15:59)
//!   - Interface en six langues : français, anglais, espagnol, allemand, italien, portugais.
//!     Parcelles suit la langue de Windows ; le choix se fait dans « Apparence », sans redémarrer.
//!   - Les onglets gardés sous leur nom automatique changent de langue, les autres non.
//! 1.3.0 (31/12/2026 14:47)
//!   - 50 skins pour les zones (moderne, fluo, classique, old school, fantaisie), à choisir
//!     dans une galerie de vignettes ; l'opacité et la couleur restent réglables.
//!   - Un dossier du Bureau glissé dans une zone est déplacé dans « Documents\Parcelles » et
//!     revient quand on l'en retire ; les règles automatiques ne déplacent jamais un dossier.
//! 1.2.0 (31/12/2026 14:37)
//!   - Les fichiers placés dans une zone quittent le Bureau pour « Documents\Parcelles »,
//!     sans jamais écraser un homonyme, et y reviennent quand on les retire de la zone.
//!   - Les fichiers tout juste créés ou ouverts dans un logiciel sont déplacés plus tard.
//!   - « Ranger » ne propose plus de masquer les icônes de Windows : il n'y a plus de doublons.
//! 1.1.1 (31/12/2026 14:28)
//!   - Rangement automatique par usage : programmes et documents répartis en onglets
//!     (Jeux, Dev et IA, Internet, PDF, Tableurs…), triés par nom ; petites catégories regroupées.
//!   - Les raccourcis sont classés d'après leur nom puis leur cible ; sous-catégories
//!     disponibles dans les règles de rangement.
//!   - Les dossiers restent sur le Bureau ; une zone ne leur est créée que si les icônes
//!     de Windows sont masquées.
//!   - Les raccourcis placés dans une zone quittent réellement le Bureau et y reviennent
//!     à la suppression de la zone.
//! 1.0.0 (31/12/2026 13:44)
//!   - Réécriture complète en Rust (Win32 et Direct2D), mêmes fonctions et même
//!     configuration que la version Python d'origine, conservée dans l'historique Git.
//!   - Zones translucides sur le Bureau : déplacement, redimensionnement, aimantation, repli.
//!   - Onglets : ajout, fusion et détachement de zones.
//!   - Zones « dossier » affichant en direct le contenu d'un dossier, avec navigation.
//!   - Rangement automatique par type, règles personnalisées, dispositions enregistrées.
//!   - Double-clic sur le Bureau pour tout masquer, raccourcis Ctrl+Alt+P et Ctrl+Alt+H.
//!   - Thèmes sombre et clair, couleurs, opacité, flou, taille des icônes.
#![windows_subsystem = "windows"]

mod app;
mod config;
mod dialogs;
mod dnd;
mod geometry;
mod gfx;
mod icons;
mod lang;
mod menu;
mod organizer;
mod overlay;
mod settings;
mod skins;
mod transfer;
mod update;
#[cfg(test)]
mod tests;
mod win;
mod zone;

use std::path::PathBuf;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() -> windows::core::Result<()> {
    // Dossiers de remplacement, pour essayer sans toucher au vrai Bureau.
    let home = std::env::var("PARCELLES_HOME").ok();
    let desktop = std::env::var("PARCELLES_DESKTOP").ok();
    if !win::single_instance(if home.is_some() { ".essai" } else { "" }) {
        win::wake_other_instance();
        return Ok(());
    }
    // Filet de sécurité : ne jamais laisser le Bureau sans icônes après une panne.
    std::panic::set_hook(Box::new(|_| win::set_native_icons(true)));
    unsafe { OleInitialize(None)? };
    let folder = home.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(config::APP_NAME));
    app::start(config::Store::open(&folder), desktop)?;
    app::dispatch(|a| if !a.store.settings.welcomed {
        a.store.settings.welcomed = true;
        a.commit();
        a.open_settings();
    });
    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    app::stop();
    unsafe { OleUninitialize() };
    Ok(())
}
