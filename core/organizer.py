"""Contenu du Bureau, règles de rangement et disposition automatique (sans interface)."""
from __future__ import annotations

import math
import os
import stat
import winreg
from fnmatch import fnmatch
from pathlib import Path

from .constants import ACCENTS, GAP, HEADER_H
from .models import Rule, Tab, Zone

EXTENSIONS = {
    "Raccourcis et programmes": "lnk url exe msi bat cmd ps1 appref-ms",
    "Documents": "pdf doc docx odt rtf txt md xls xlsx xlsm ods csv ppt pptx odp epub",
    "Images": "png jpg jpeg gif bmp webp svg ico tif tiff heic psd",
    "Audio et vidéo": "mp3 wav flac ogg m4a aac wma mp4 mkv avi mov wmv webm",
    "Archives": "zip rar 7z tar gz bz2 xz iso cab",
}
_BY_EXT = {e: cat for cat, exts in EXTENSIONS.items() for e in exts.split()}
CATEGORIES = ["Dossiers", *EXTENSIONS, "Autres"]

# Icônes système : (nom, affichée par défaut par Windows)
VIRTUAL = {
    "::{645FF040-5081-101B-9F08-00AA002F954E}": ("Corbeille", True),
    "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}": ("Ce PC", False),
    "::{59031A47-3F72-44A7-89C5-5595FE6B30EE}": ("Dossier personnel", False),
    "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}": ("Réseau", False),
    "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}": ("Panneau de configuration", False),
}


def norm(path: str) -> str:
    return path.upper() if is_virtual(path) else os.path.normcase(os.path.normpath(path))


def is_virtual(path: str) -> bool:
    return path.startswith("::")


def display_name(path: str) -> str:
    if is_virtual(path):
        return VIRTUAL.get(path, (path,))[0]
    name = os.path.basename(path.rstrip("\\/")) or path
    root, ext = os.path.splitext(name)
    return root if ext.lower() in (".lnk", ".url") else name


def list_folder(folder: str) -> list[str]:
    """Éléments visibles d'un dossier (ni cachés ni système)."""
    skip = stat.FILE_ATTRIBUTE_HIDDEN | stat.FILE_ATTRIBUTE_SYSTEM
    out = []
    with os.scandir(folder) as it:
        for e in it:
            try:
                if e.stat(follow_symlinks=False).st_file_attributes & skip:
                    continue
            except OSError:
                continue
            out.append(e.path)
    return sorted(out, key=str.lower)


def visible_virtual_items() -> list[str]:
    key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel"
    out = []
    for guid, (_, default) in VIRTUAL.items():
        shown = default
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
                shown = winreg.QueryValueEx(k, guid[2:])[0] == 0
        except OSError:
            pass
        if shown:
            out.append(guid)
    return out


def category_of(path: str) -> str:
    if is_virtual(path):
        return "Raccourcis et programmes"
    if os.path.isdir(path):
        return "Dossiers"
    return _BY_EXT.get(Path(path).suffix.lower().lstrip("."), "Autres")


def matches(rule: Rule, path: str) -> bool:
    if rule.category != "Motif":
        return category_of(path) == rule.category
    name = os.path.basename(path).lower()
    return any(fnmatch(name, p.strip().lower()) for p in rule.pattern.split(";") if p.strip())


def static_tabs(zones) -> dict[str, Tab]:
    return {t.id: t for z in zones for t in z.tabs if t.kind == "static"}


def _still_there(path: str, desktop: set, desktop_dirs: set) -> bool:
    if is_virtual(path) or path.startswith("\\\\"):
        return True
    parent = os.path.dirname(path)
    if norm(parent) in desktop_dirs:
        return norm(path) in desktop
    # Un disque débranché ne doit pas vider la zone.
    return os.path.exists(path) or not os.path.isdir(parent)


def reconcile(zones, rules, desktop_items, desktop_dirs, adopt_all: bool) -> bool:
    """Retire ce qui n'existe plus et range les nouveautés. Renvoie True si modifié.

    adopt_all garantit que tout élément du Bureau figure dans une zone : c'est
    indispensable quand les icônes de Windows sont masquées.
    """
    desktop = {norm(p) for p in desktop_items}
    dirs = {norm(d) for d in desktop_dirs}
    changed, seen = False, set()
    tabs = static_tabs(zones)
    for t in tabs.values():
        kept = []
        for p in t.items:
            n = norm(p)
            if n not in seen and _still_there(p, desktop, dirs):
                seen.add(n)
                kept.append(p)
        if kept != t.items:
            t.items, changed = kept, True

    missing = [p for p in desktop_items if norm(p) not in seen]
    for p in missing:
        target = next((tabs[r.tab_id] for r in rules if r.tab_id in tabs and matches(r, p)), None)
        if target is None and adopt_all:
            target = next((t for t in tabs.values() if t.catch_all), None)
            if target is None:
                target = Tab(title="Non classés", catch_all=True)
                zones.append(Zone(tabs=[target]))
                tabs[target.id] = target
        if target is not None:
            target.items.append(p)
            changed = True
    return changed


def apply_rules(zones, rules, desktop_items):
    """Range de nouveau tous les éléments du Bureau qui répondent à une règle."""
    tabs = static_tabs(zones)
    for p in desktop_items:
        target = next((tabs[r.tab_id] for r in rules if r.tab_id in tabs and matches(r, p)), None)
        if target is None or any(norm(p) == norm(i) for i in target.items):
            continue
        for t in tabs.values():
            t.items = [i for i in t.items if norm(i) != norm(p)]
        target.items.append(p)


def auto_layout(items, area, icon_size=48):
    """Crée une zone par catégorie présente. area = (x, y, w, h). Renvoie (zones, règles)."""
    groups = {c: [p for p in items if category_of(p) == c] for c in CATEGORIES}
    groups = {c: v for c, v in groups.items() if v or c == "Autres"}
    ax, ay, aw, ah = area
    margin = 2 * GAP
    cols = math.ceil(len(groups) / 2)
    w = min(420, (aw - 2 * margin - (cols - 1) * GAP) // cols)
    max_h = (ah - 2 * margin - GAP) // 2
    per_row = max(1, (w - 20) // (icon_size + 36))
    zones, rules, y = [], [], ay + margin
    for i, (cat, paths) in enumerate(groups.items()):
        if i % 2 == 0:
            y = ay + margin
        rows = max(1, math.ceil(len(paths) / per_row))
        h = max(150, min(max_h, HEADER_H + 20 + rows * (icon_size + 48)))
        tab = Tab(title=cat, items=paths, catch_all=cat == "Autres")
        zones.append(Zone(x=ax + margin + (i // 2) * (w + GAP), y=y, w=w, h=h, tabs=[tab],
                          accent=ACCENTS[i % len(ACCENTS)]))
        if cat != "Autres":
            rules.append(Rule(cat, "", tab.id))
        y += h + GAP
    return zones, rules
