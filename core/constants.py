"""Constantes configurables de l'application."""
APP_NAME = "Parcelles"
VERSION = "1.0.0"
BUILD_DATE = "31/12/2026 12:46"

HEADER_H = 36            # hauteur de l'en-tête d'une zone (px logiques)
MIN_W, MIN_H = 180, 120
GAP = 10                 # espace laissé entre deux zones aimantées
SNAP_DISTANCE = 12
ANIM_MS = 170
ZORDER_TICK_MS = 300     # surveillance de l'empilement (Win+D, redémarrage d'Explorer)
CLICK_TICK_MS = 40       # détection du double-clic sur le Bureau
MAX_AUTO_SNAPSHOTS = 5

HOTKEY_PEEK = ("Ctrl+Alt+P", ord("P"))
HOTKEY_HIDE = ("Ctrl+Alt+H", ord("H"))

ACCENTS = ["#8DBF67", "#4FB3A5", "#5C9DE0", "#A58BE0",
           "#DE7FA7", "#E2725B", "#E3A94B", "#A9B0A6"]
