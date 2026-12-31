"""Lecture et écriture de la configuration JSON, et des dispositions enregistrées."""
from __future__ import annotations

import json
import os
import time
from dataclasses import asdict
from pathlib import Path

from .constants import APP_NAME, MAX_AUTO_SNAPSHOTS
from .models import Rule, Settings, Zone


def config_dir() -> Path:
    forced = os.environ.get("PARCELLES_HOME")
    return Path(forced) if forced else Path(os.environ["APPDATA"]) / APP_NAME


class Store:
    def __init__(self, folder: Path | None = None):
        self.file = (folder or config_dir()) / "config.json"
        self.settings = Settings()
        self.zones: list[Zone] = []
        self.rules: list[Rule] = []
        self.snapshots: list[dict] = []
        self.load()

    def load(self):
        if not self.file.exists():
            return
        try:
            d = json.loads(self.file.read_text(encoding="utf-8"))
            settings = Settings.from_dict(d.get("settings", {}))
            zones = [Zone.from_dict(z) for z in d.get("zones", [])]
            rules = [Rule.from_dict(r) for r in d.get("rules", [])]
            snapshots = list(d.get("snapshots", []))
        except (ValueError, TypeError, AttributeError):
            # Fichier abîmé : on le garde de côté plutôt que de l'écraser.
            os.replace(self.file, self.file.with_name(f"config.abime-{int(time.time())}.json"))
            return
        self.settings, self.zones, self.rules, self.snapshots = settings, zones, rules, snapshots

    def save(self):
        self.file.parent.mkdir(parents=True, exist_ok=True)
        data = {"settings": asdict(self.settings),
                "zones": [asdict(z) for z in self.zones],
                "rules": [asdict(r) for r in self.rules],
                "snapshots": self.snapshots}
        tmp = self.file.with_suffix(".tmp")
        tmp.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")
        os.replace(tmp, self.file)

    def take_snapshot(self, name: str, auto: bool = False):
        self.snapshots.insert(0, {"name": name, "date": time.strftime("%d/%m/%Y %H:%M"),
                                  "auto": auto,
                                  "zones": [asdict(z) for z in self.zones],
                                  "rules": [asdict(r) for r in self.rules]})
        autos = [s for s in self.snapshots if s.get("auto")]
        for old in autos[MAX_AUTO_SNAPSHOTS:]:
            self.snapshots.remove(old)

    def restore_snapshot(self, snap: dict):
        self.take_snapshot("Avant restauration", auto=True)
        self.zones = [Zone.from_dict(z) for z in snap["zones"]]
        self.rules = [Rule.from_dict(r) for r in snap.get("rules", [])]
