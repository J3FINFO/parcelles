# Parcelles

**Français** · [English](README.en.md)

Organisez le Bureau de Windows en zones. Application originale et légère (un seul `.exe`, sans installation), écrite en Rust avec Win32 et Direct2D. Sans lien avec Stardock.

![Les 50 skins](docs/skins.png)

## Fonctions

- **Rangement automatique** : programmes, documents, images… répartis en zones et en onglets par usage (Jeux, Internet, PDF, Tableurs…).
- **Aperçu et annulation** : voyez ce qui va être déplacé avant de ranger, annulez le dernier rangement, ou remettez tout sur le Bureau.
- **Règles** : les nouveaux éléments du Bureau rejoignent la bonne zone, par type ou par motif (`facture*; *.pdf`).
- **50 skins** : moderne, fluo, classique, old school et fantaisie, avec opacité et couleur réglables.
- **Sept langues** : français, anglais, espagnol, allemand, italien, portugais, chinois simplifié. Parcelles suit celle de Windows.
- **Zones** : déplacement, redimensionnement, aimantation, repli, onglets (ouverts au clic ou au survol), fusion et détachement.
- **Zones « dossier »** : le contenu d'un dossier affiché en direct.
- **Dispositions** : enregistrez et restaurez l'agencement de vos zones.
- **Mises à jour** : une fois par jour, Parcelles demande à GitHub le numéro de la dernière version (désactivable dans « À propos »). Rien n'est téléchargé ni installé sans vous.
- Double-clic sur le Bureau pour tout masquer, raccourcis Ctrl+Alt+P et Ctrl+Alt+H.

![Réglages](docs/reglages.png)

## À savoir avant de ranger

Parcelles **déplace réellement** ce qui est placé dans une zone :

- les raccourcis vont dans `%APPDATA%\Parcelles\Raccourcis` ;
- les fichiers, et les dossiers que vous glissez vous-même, vont dans `Documents\Parcelles`.

Rien n'est effacé ni écrasé. Un élément retiré d'une zone, ou dont la zone est supprimée, revient sur le Bureau. En revanche, les liens et listes de fichiers récents qui visaient l'ancien emplacement ne suivent pas.

Avant de supprimer Parcelles, utilisez « Tout remettre sur le Bureau » dans la page « Zones ».

## Compiler

Il faut [Rust](https://rustup.rs) (chaîne MSVC). Développé et testé sous Windows 11.

```
cargo build --release
cargo test
```

Le résultat est `target/release/Parcelles.exe`. Les tests utilisent un faux Bureau et ne touchent pas au vôtre.

- Configuration : `%APPDATA%\Parcelles\config.json`
- Essai isolé : variables `PARCELLES_HOME` (configuration) et `PARCELLES_DESKTOP` (Bureau de remplacement)

## Traductions

Tous les textes sont dans `src/lang.rs`, une colonne par langue. Corrections et nouvelles langues bienvenues.

## Licence

[MIT](LICENSE)
