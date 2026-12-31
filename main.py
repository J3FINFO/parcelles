"""Parcelles : organisez le Bureau de Windows en zones.

CHANGELOG
---------
1.0.0 (31/12/2026 12:46)
  - Zones translucides sur le Bureau : déplacement, redimensionnement, aimantation, repli.
  - Onglets : ajout, fusion et détachement de zones.
  - Zones « dossier » affichant en direct le contenu d'un dossier, avec navigation.
  - Rangement automatique par type, règles personnalisées, dispositions enregistrées.
  - Double-clic sur le Bureau pour tout masquer, raccourcis Ctrl+Alt+P et Ctrl+Alt+H.
  - Thèmes sombre et clair, couleurs, opacité, flou, taille des icônes.
"""
import atexit
import sys

from PySide6.QtWidgets import QApplication

from core import win32
from core.constants import APP_NAME, VERSION
from core.store import Store
from ui import theme
from ui.controller import Controller


def main() -> int:
    if not win32.acquire_single_instance():
        win32.wake_other_instance()
        return 0
    app = QApplication(sys.argv)
    app.setApplicationName(APP_NAME)
    app.setApplicationVersion(VERSION)
    app.setStyle("Fusion")
    app.setWindowIcon(theme.app_icon())
    app.setQuitOnLastWindowClosed(False)

    ctl = Controller(Store())
    atexit.register(win32.set_native_icons, True)     # filet de sécurité
    app.aboutToQuit.connect(ctl.shutdown)
    ctl.start()
    if not ctl.settings.welcomed:
        ctl.settings.welcomed = True
        ctl.save()
        ctl.open_settings()
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
