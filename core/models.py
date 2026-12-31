"""Modèle de données persistant. Les clés inconnues ou absentes sont tolérées."""
from __future__ import annotations

import uuid
from dataclasses import dataclass, field, fields

from .constants import ACCENTS


def new_id() -> str:
    return uuid.uuid4().hex[:12]


def _pick(cls, data: dict) -> dict:
    names = {f.name for f in fields(cls)}
    return {k: v for k, v in data.items() if k in names}


@dataclass
class Tab:
    title: str = "Nouvelle zone"
    kind: str = "static"          # "static" (références) ou "portal" (miroir d'un dossier)
    items: list = field(default_factory=list)
    path: str = ""
    sort: str = "manual"          # manual, name, type, date, size
    view: str = "icons"           # icons, list
    catch_all: bool = False
    id: str = field(default_factory=new_id)

    @classmethod
    def from_dict(cls, d):
        return cls(**_pick(cls, d))


@dataclass
class Zone:
    x: int = 80
    y: int = 80
    w: int = 380
    h: int = 300
    tabs: list = field(default_factory=list)
    active: int = 0
    collapsed: bool = False
    locked: bool = False
    accent: str = ""              # vide = couleur globale
    id: str = field(default_factory=new_id)

    @classmethod
    def from_dict(cls, d):
        z = cls(**_pick(cls, d))
        z.tabs = [Tab.from_dict(t) for t in d.get("tabs", [])] or [Tab()]
        z.active = max(0, min(z.active, len(z.tabs) - 1))
        return z

    @property
    def tab(self) -> Tab:
        return self.tabs[self.active]


@dataclass
class Rule:
    category: str = "Motif"
    pattern: str = ""
    tab_id: str = ""

    @classmethod
    def from_dict(cls, d):
        return cls(**_pick(cls, d))


@dataclass
class Settings:
    theme: str = "dark"
    accent: str = ACCENTS[0]
    opacity: int = 62
    blur: bool = True
    icon_size: int = 48
    show_labels: bool = True
    hide_native: bool = False
    dblclick_hide: bool = True
    hover_expand: bool = True
    snap: bool = True
    animations: bool = True
    welcomed: bool = False

    @classmethod
    def from_dict(cls, d):
        return cls(**_pick(cls, d))
