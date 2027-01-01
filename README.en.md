# Parcelles

[Français](README.md) · **English**

Organize your Windows desktop into zones. An original, lightweight app (a single `.exe`, no installation), written in Rust with Win32 and Direct2D. Not affiliated with Stardock.

![The 50 skins](docs/skins.png)

## Features

- **Automatic tidying**: programs, documents, pictures… sorted into zones, with tabs by use (Games, Internet, PDF, Spreadsheets…).
- **Preview and undo**: see what will be moved before tidying, undo the last tidying, or put everything back on the desktop.
- **Rules**: new desktop items go to the right zone, by type or by pattern (`invoice*; *.pdf`).
- **50 skins**: modern, neon, classic, old school and fantasy, with adjustable opacity and color.
- **Seven languages**: French, English, Spanish, German, Italian, Portuguese, Simplified Chinese. Parcelles follows the Windows language.
- **Zones**: move, resize, snap, collapse, tabs (opened by click or on hover), merge and detach.
- **Folder zones**: the contents of a folder, shown live.
- **Layouts**: save and restore the arrangement of your zones.
- **Updates**: once a day, Parcelles asks GitHub for the latest version number (can be turned off in “About”). Nothing is downloaded or installed without you.
- Double-click the desktop to hide everything; shortcuts Ctrl+Alt+P and Ctrl+Alt+H.

![Settings](docs/reglages.png)

## Before you tidy up

Parcelles **really moves** what you put in a zone:

- shortcuts go to `%APPDATA%\Parcelles\Raccourcis`;
- files, and folders you drag in yourself, go to `Documents\Parcelles`.

Nothing is erased or overwritten. An item removed from a zone, or whose zone is deleted, goes back to the desktop. However, links and recent-file lists that pointed to the old location are not updated.

Before removing Parcelles, use “Put everything back on the desktop” on the “Zones” page.

## Building

You need [Rust](https://rustup.rs) (MSVC toolchain). Developed and tested on Windows 11.

```
cargo build --release
cargo test
```

The result is `target/release/Parcelles.exe`. The tests use a fake desktop and do not touch yours.

- Configuration: `%APPDATA%\Parcelles\config.json`
- Isolated trial: `PARCELLES_HOME` (configuration) and `PARCELLES_DESKTOP` (replacement desktop) variables

## Translations

All texts are in `src/lang.rs`, one column per language. Corrections and new languages are welcome.

## License

[MIT](LICENSE)
