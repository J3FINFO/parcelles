# Parcelles
Organisez le Bureau de Windows en zones. Application originale en Rust (Win32 et Direct2D), sans lien avec Stardock.

- Compiler : `cargo build --release` (résultat : `target/release/Parcelles.exe`)
- Tester : `cargo test` (utilise un faux Bureau)
- Configuration : `%APPDATA%\Parcelles\config.json`
- Essai isolé : variables `PARCELLES_HOME` et `PARCELLES_DESKTOP`
- Raccourcis rangés dans les zones : `%APPDATA%\Parcelles\Raccourcis` (rendus au Bureau à la suppression de la zone)
- Fichiers rangés dans les zones : `Documents\Parcelles` (rendus au Bureau de la même façon)
