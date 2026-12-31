"""Chef d'orchestre : fenêtres des zones, surveillance du Bureau, menus et actions."""
import os

from PySide6.QtCore import (QAbstractNativeEventFilter, QFile, QFileSystemWatcher, QObject,
                            QRect, QRunnable, QStandardPaths, Qt, QThreadPool, QTimer, Signal)
from PySide6.QtGui import QAction, QActionGroup, QColor, QPainter, QPen
from PySide6.QtWidgets import (QApplication, QFileDialog, QInputDialog, QMenu, QMessageBox,
                               QSystemTrayIcon, QWidget)

from core import organizer, win32
from core.constants import (ACCENTS, APP_NAME, CLICK_TICK_MS, HOTKEY_HIDE, HOTKEY_PEEK, MIN_H,
                            MIN_W, ZORDER_TICK_MS)
from core.models import Tab, Zone
from core.organizer import is_virtual, norm

from . import theme
from .icons import IconLoader
from .zone_window import ZoneWindow

SORT_LABELS = [("manual", "Manuel"), ("name", "Nom"), ("type", "Type"),
               ("date", "Date de modification"), ("size", "Taille")]


class NativeEvents(QAbstractNativeEventFilter):
    def __init__(self, ctl):
        super().__init__()
        self.ctl = ctl

    def nativeEventFilter(self, kind, message):
        if kind in (b"windows_generic_MSG", b"windows_dispatcher_MSG"):
            msg = win32.W.MSG.from_address(int(message))
            if msg.message == win32.WM_HOTKEY and not msg.hWnd:
                QTimer.singleShot(0, self.ctl.toggle_peek if msg.wParam == 1
                                  else self.ctl.toggle_hidden)
            elif msg.message == win32.MSG_SHOW:
                self.ctl.wake.start()
            elif msg.message == win32.MSG_TASKBAR:
                self.ctl.desktop_timer.start()
        return False, 0


class DrawOverlay(QWidget):
    """Voile plein écran sur lequel on trace la nouvelle zone."""
    drawn = Signal(QRect)
    finished = Signal()

    def __init__(self, screen, accent):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setCursor(Qt.CrossCursor)
        self.accent, self.a, self.b = accent, None, None
        self.setGeometry(screen.geometry())

    def rect_drawn(self):
        return QRect(self.a, self.b).normalized() if self.a else QRect()

    def paintEvent(self, _):
        p = QPainter(self)
        p.fillRect(self.rect(), QColor(10, 14, 11, 110))
        p.setPen(QColor("white"))
        p.drawText(self.rect().adjusted(0, 60, 0, 0), Qt.AlignHCenter | Qt.AlignTop,
                   "Tracez la zone en maintenant le bouton gauche. Échap pour annuler.")
        if self.a:
            p.setRenderHint(QPainter.Antialiasing)
            p.setPen(QPen(QColor(self.accent), 2))
            p.setBrush(theme.alpha(self.accent, 60))
            p.drawRoundedRect(self.rect_drawn(), 8, 8)

    def mousePressEvent(self, e):
        if e.button() == Qt.LeftButton:
            self.a = self.b = e.position().toPoint()
        else:
            self.finished.emit()

    def mouseMoveEvent(self, e):
        if self.a:
            self.b = e.position().toPoint()
            self.update()

    def mouseReleaseEvent(self, e):
        r = self.rect_drawn()
        if self.a and r.width() > 40 and r.height() > 40:
            r.setSize(r.size().expandedTo(r.size().__class__(MIN_W, MIN_H)))
            self.drawn.emit(r.translated(self.geometry().topLeft()))
            self.finished.emit()
        self.a = None
        self.update()

    def keyPressEvent(self, e):
        if e.key() == Qt.Key_Escape:
            self.finished.emit()


class _ListJob(QRunnable):
    """Liste un dossier hors du fil d'interface : un partage réseau peut être lent."""

    def __init__(self, folder, signal):
        super().__init__()
        self.folder, self.signal = folder, signal

    def run(self):
        try:
            paths = organizer.list_folder(self.folder)
        except OSError:
            paths = []
        try:
            self.signal.emit(self.folder, paths)
        except RuntimeError:
            pass    # l'application s'est fermée entre-temps


class Controller(QObject):
    portal_listed = Signal(str, object)
    data_changed = Signal()        # zones, règles ou dispositions modifiées

    def __init__(self, store):
        super().__init__()
        self.store = store
        self.windows: list[ZoneWindow] = []
        self.hidden = self.peeking = False
        self.overlays, self.settings_window = [], None
        self.loader = IconLoader(self)
        self.portal_listed.connect(lambda f, p: [w.portal_ready(f, p) for w in self.windows])

        def timer(ms, slot, single=True):
            t = QTimer(self, singleShot=single, interval=ms)
            t.timeout.connect(slot)
            return t
        self.save_timer = timer(400, self.store.save)
        self.desktop_timer = timer(300, self.sync_desktop)
        self.wake = timer(50, self.open_settings)
        self.tick = timer(ZORDER_TICK_MS, self._tick, single=False)
        self.clicks, self.click_timer = win32.DesktopClicks(), timer(CLICK_TICK_MS, self._poll, False)

        self.watcher = QFileSystemWatcher(self)
        self.watcher.directoryChanged.connect(self.desktop_timer.start)
        app = QApplication.instance()
        self.native = NativeEvents(self)
        app.installNativeEventFilter(self.native)
        app.applicationStateChanged.connect(self._app_state)
        app.screenAdded.connect(self._screens_changed)
        app.screenRemoved.connect(self._screens_changed)
        for s in app.screens():
            s.availableGeometryChanged.connect(self._screens_changed)
        self.refused = win32.register_hotkeys({1: HOTKEY_PEEK[1], 2: HOTKEY_HIDE[1]})
        self._build_tray()

    @property
    def settings(self):
        return self.store.settings

    # ------------------------------------------------------------ démarrage et arrêt
    def start(self):
        self.apply_theme()
        self.rebuild()
        self.sync_desktop()
        self.tick.start()
        self.click_timer.start()

    def shutdown(self):
        """Toujours rendre à Windows ses icônes avant de partir."""
        self.tick.stop()
        self.click_timer.stop()
        win32.set_native_icons(True)
        win32.unregister_hotkeys((1, 2))
        self.loader.stop()
        self.store.save()

    def _build_tray(self):
        self.tray = QSystemTrayIcon(theme.app_icon(), self)
        self.tray.setToolTip(APP_NAME)
        self.tray_menu = m = QMenu()
        m.addAction("Tracer une zone…", self.draw_zone)
        m.addAction("Afficher un dossier dans une zone…", self.new_portal)
        m.addSeparator()
        self.act_peek = m.addAction(f"Zones au premier plan\t{HOTKEY_PEEK[0]}", self.toggle_peek)
        self.act_hide = m.addAction(f"Masquer les zones\t{HOTKEY_HIDE[0]}", self.toggle_hidden)
        self.act_peek.setCheckable(True)
        self.act_hide.setCheckable(True)
        m.aboutToShow.connect(lambda: (self.act_peek.setChecked(self.peeking),
                                       self.act_hide.setChecked(self.hidden)))
        m.addSeparator()
        m.addAction("Réglages…", self.open_settings)
        m.addAction("Quitter", QApplication.quit)
        self.tray.setContextMenu(m)
        self.tray.activated.connect(
            lambda r: r == QSystemTrayIcon.Trigger and self.open_settings())
        self.tray.show()

    def open_settings(self):
        from .settings_window import SettingsWindow
        if self.settings_window is None:
            self.settings_window = SettingsWindow(self)
        w = self.settings_window
        w.refresh()
        w.showNormal()
        w.raise_()
        w.activateWindow()

    # ------------------------------------------------------------ données
    def save(self):
        self.save_timer.start()

    def commit(self):
        """À appeler après toute modification des zones ou des règles."""
        self.save()
        self.data_changed.emit()

    def desktop_dirs(self):
        forced = os.environ.get("PARCELLES_DESKTOP")
        if forced:
            return [os.path.normpath(forced)]
        dirs = [QStandardPaths.writableLocation(QStandardPaths.DesktopLocation),
                os.path.join(os.environ.get("PUBLIC", r"C:\Users\Public"), "Desktop")]
        return [os.path.normpath(d) for d in dirs if d and os.path.isdir(d)]

    def desktop_items(self):
        items = [] if os.environ.get("PARCELLES_DESKTOP") else organizer.visible_virtual_items()
        for d in self.desktop_dirs():
            items += organizer.list_folder(d)
        return items

    def sync_desktop(self):
        try:
            items = self.desktop_items()
        except OSError:
            self.desktop_timer.start(2000)      # Bureau momentanément illisible : ne rien retirer
            return
        self.desktop_timer.setInterval(300)
        before = len(self.store.zones)
        if organizer.reconcile(self.store.zones, self.store.rules, items, self.desktop_dirs(),
                               self.settings.hide_native):
            self.commit()
        if len(self.store.zones) != before:
            self.rebuild()
        for w in self.windows:
            w.refresh()
        self.update_watcher()

    def update_watcher(self):
        want = set(self.desktop_dirs())
        want |= {w.folder() for w in self.windows if w.zone.tab.kind == "portal"}
        want = {p.replace("\\", "/") for p in want if os.path.isdir(p)}
        have = set(self.watcher.directories())
        if have - want:
            self.watcher.removePaths(list(have - want))
        if want - have:
            self.watcher.addPaths(list(want - have))

    def list_portal(self, _win, folder):
        QThreadPool.globalInstance().start(_ListJob(folder, self.portal_listed))

    # ------------------------------------------------------------ fenêtres
    def screens(self):
        return [s.availableGeometry().getRect() for s in QApplication.screens()]

    def other_rects(self, win):
        return [w.geometry().getRect() for w in self.windows if w is not win]

    def rebuild(self):
        for w in self.windows:
            w.anim.stop()
            w.close()
            w.deleteLater()
        self.windows = []
        for z in self.store.zones:
            w = ZoneWindow(z, self)
            w.changed.connect(self.save)
            w.changed.connect(self.update_watcher)
            w.geometry_edited.connect(self.save)
            self.windows.append(w)
            w.refresh()
            if not self.hidden:
                w.show()
        self.peeking = False
        self._tick()
        self.update_watcher()

    def apply_theme(self):
        s = self.settings
        QApplication.instance().setStyleSheet(theme.stylesheet(s.theme, s.accent))
        for w in self.windows:
            w.apply_style()
        if self.settings_window:
            win32.set_dark_titlebar(int(self.settings_window.winId()), s.theme != "light")

    def settings_edited(self):
        self.apply_theme()
        self.save()

    def set_hide_native(self, on: bool):
        self.settings.hide_native = on
        self.sync_desktop()
        self._tick()
        self.save()

    def _tick(self):
        try:
            win32.set_native_icons(not (self.settings.hide_native or self.hidden))
            if self.windows and not self.hidden and not self.peeking:
                win32.keep_above_desktop([int(w.winId()) for w in self.windows])
        except OSError:
            pass

    def _poll(self):
        if self.settings.dblclick_hide and self.clicks.poll():
            self.toggle_hidden()

    def _screens_changed(self, *_):
        QTimer.singleShot(500, lambda: [w.place() for w in self.windows])

    def _app_state(self, state):
        if state != Qt.ApplicationActive and QApplication.activePopupWidget():
            QApplication.activePopupWidget().close()

    def toggle_hidden(self):
        self.hidden = not self.hidden
        self.peeking = False
        for w in self.windows:
            w.setVisible(not self.hidden)
        self._tick()

    def toggle_peek(self):
        if self.hidden:
            self.toggle_hidden()
        self.peeking = not self.peeking
        if self.peeking:
            win32.raise_topmost([int(w.winId()) for w in self.windows])
        else:
            self._tick()

    def clear_others(self, win):
        for w in self.windows:
            if w is not win:
                w.view.clearSelection()

    # ------------------------------------------------------------ zones
    def add_zone(self, zone):
        self.store.zones.append(zone)
        self.commit()
        self.rebuild()

    def draw_zone(self):
        self.close_overlays()
        for s in QApplication.screens():
            o = DrawOverlay(s, self.settings.accent)
            o.drawn.connect(self._zone_drawn)
            o.finished.connect(self.close_overlays)
            o.show()
            self.overlays.append(o)
        self.overlays[0].activateWindow()

    def close_overlays(self):
        overlays, self.overlays = self.overlays, []
        for o in overlays:
            o.close()

    def _zone_drawn(self, r):
        self.close_overlays()
        name = self.ask("Nouvelle zone", "Nom de la zone", "Nouvelle zone")
        if name:
            self.add_zone(Zone(r.x(), r.y(), r.width(), r.height(), [Tab(title=name)]))

    def new_portal(self, win=None):
        folder = QFileDialog.getExistingDirectory(None, "Dossier à afficher")
        if not folder:
            return
        folder = os.path.normpath(folder)
        tab = Tab(title=os.path.basename(folder) or folder, kind="portal", path=folder, sort="name")
        if win:
            win.zone.tabs.append(tab)
            win.zone.active = len(win.zone.tabs) - 1
            self.commit()
            self.rebuild()
        else:
            n = 30 * (len(self.store.zones) % 8)
            self.add_zone(Zone(120 + n, 120 + n, 420, 340, [tab]))

    def add_tab(self, win):
        name = self.ask("Nouvel onglet", "Nom de l'onglet", "Nouvel onglet")
        if name:
            win.zone.tabs.append(Tab(title=name))
            win.set_tab(len(win.zone.tabs) - 1)
            self.commit()

    def rename_tab(self, win, i):
        name = self.ask("Renommer", "Nouveau nom", win.zone.tabs[i].title)
        if name:
            win.zone.tabs[i].title = name
            win.header.update()
            self.commit()

    def remove_tab(self, zone, i):
        tab = zone.tabs[i]
        text = f"Supprimer « {tab.title} » ?\n\nAucun fichier n'est effacé."
        if tab.kind == "static" and tab.items:
            text += (" Les éléments du Bureau rejoindront une autre zone."
                     if self.settings.hide_native else " Ils restent sur le Bureau.")
        if not self.confirm("Supprimer", text, "Supprimer"):
            return
        zone.tabs.pop(i)
        self.store.rules = [r for r in self.store.rules if r.tab_id != tab.id]
        if zone.tabs:
            zone.active = max(0, min(zone.active, len(zone.tabs) - 1))
        else:
            self.store.zones.remove(zone)
        self.commit()
        self.rebuild()
        self.sync_desktop()

    def merge(self, win, other):
        """Ajoute les onglets de win à la zone other."""
        other.active = len(other.tabs)
        other.tabs += win.zone.tabs
        self.store.zones.remove(win.zone)
        self.commit()
        self.rebuild()

    def detach(self, win, i):
        z = win.zone
        tab = z.tabs.pop(i)
        z.active = max(0, min(z.active, len(z.tabs) - 1))
        self.add_zone(Zone(z.x + 40, z.y + 40, z.w, z.h, [tab], accent=z.accent))

    def organize(self):
        self.store.take_snapshot("Avant rangement automatique", auto=True)
        area = QApplication.primaryScreen().availableGeometry().getRect()
        zones, rules = organizer.auto_layout(self.desktop_items(), area, self.settings.icon_size)
        portals = []
        for z in self.store.zones:
            z.tabs = [t for t in z.tabs if t.kind == "portal"]
            z.active = 0
            if z.tabs:
                portals.append(z)
        self.store.zones, self.store.rules = zones + portals, rules
        self.commit()
        self.rebuild()

    def apply_rules(self):
        self.store.take_snapshot("Avant application des règles", auto=True)
        organizer.apply_rules(self.store.zones, self.store.rules, self.desktop_items())
        self.commit()
        for w in self.windows:
            w.refresh()

    def restore(self, snap):
        self.store.restore_snapshot(snap)
        self.commit()
        self.rebuild()
        self.sync_desktop()

    # ------------------------------------------------------------ éléments
    def open_entry(self, win, e, verb=None):
        if e.is_dir and win.zone.tab.kind == "portal" and verb is None:
            win.navigate(e.path)
            return
        if not win32.shell_execute(e.path, verb) and win32.kernel32.GetLastError() != 1223:
            if verb != "runas":
                self.warn(f"Impossible d'ouvrir « {e.name} ».")
        if self.peeking and verb != "properties":
            self.toggle_peek()

    def rename_item(self, e):
        folder, base = os.path.split(e.path)
        ext = base[len(e.name):] if base.startswith(e.name) else ""
        name = self.ask("Renommer", "Nouveau nom", e.name)
        if not name or name == e.name:
            return
        new = os.path.join(folder, name + ext)
        try:
            if any(c in name for c in '\\/:*?"<>|'):
                raise OSError("caractère interdit dans le nom")
            if os.path.exists(new) and norm(new) != norm(e.path):
                raise OSError("ce nom est déjà utilisé")
            os.rename(e.path, new)
        except OSError as err:
            self.warn(f"Renommage impossible : {err.strerror or err}.")
            return
        for t in organizer.static_tabs(self.store.zones).values():
            t.items = [new if norm(p) == norm(e.path) else p for p in t.items]
        self.commit()
        self.sync_desktop()

    def recycle(self, entries):
        failed = [e.name for e in entries if not QFile(e.path).moveToTrash()]
        if failed:
            self.warn("Impossible de mettre à la corbeille : " + ", ".join(failed))
        self.sync_desktop()

    def assign(self, paths, tab, row=None):
        """Range des chemins dans un onglet, en les retirant de tous les autres."""
        keys = {norm(p) for p in paths}
        row = len(tab.items) if row is None or row < 0 else row
        row -= sum(norm(p) in keys for p in tab.items[:row])
        for t in organizer.static_tabs(self.store.zones).values():
            t.items = [p for p in t.items if norm(p) not in keys]
        tab.items[row:row] = list(dict.fromkeys(paths))
        self.commit()
        for w in self.windows:
            w.refresh()
        self.desktop_timer.start()

    def drop(self, win, paths, row, internal, copy):
        tab = win.zone.tab
        if tab.kind == "static":
            if tab.sort != "manual":
                row = None
            self.assign(paths, tab, row)
            return
        folder = win.folder()
        paths = [p for p in paths if not is_virtual(p) and norm(os.path.dirname(p)) != norm(folder)
                 and norm(p) != norm(folder)]
        if not paths:
            return
        # Comme l'Explorateur : déplacer sur le même disque, copier sinon.
        same = all(os.path.splitdrive(p)[0].lower() == os.path.splitdrive(folder)[0].lower()
                   for p in paths)
        win32.transfer(paths, folder, move=same and not copy)

    # ------------------------------------------------------------ menus
    def _popup(self, menu, pos):
        # Sans fenêtre active, un menu ne se refermerait pas au clic ailleurs.
        QTimer.singleShot(0, lambda: win32.user32.SetForegroundWindow(int(menu.winId())))
        menu.exec(pos)
        menu.deleteLater()

    def zone_menu(self, win, i, pos):
        z, tab, m = win.zone, win.zone.tabs[i], QMenu()
        m.addAction("Renommer…", lambda: self.rename_tab(win, i))
        if tab.kind == "portal":
            m.addAction("Ouvrir dans l'Explorateur", lambda: os.startfile(win.folder() if i == z.active else tab.path))

        def choices(title, options, current, setter):
            sub = m.addMenu(title)
            group = QActionGroup(sub)
            for value, label in options:
                a = QAction(label, sub, checkable=True, checked=value == current)
                a.triggered.connect(lambda _=False, v=value: setter(v))
                group.addAction(a)
                sub.addAction(a)

        def set_tab_attr(name, value):
            setattr(tab, name, value)
            win.apply_style()
            win.refresh()
            self.commit()

        def set_accent(value):
            z.accent = value
            win.apply_style()
            self.commit()
        choices("Affichage", [("icons", "Icônes"), ("list", "Liste")], tab.view,
                lambda v: set_tab_attr("view", v))
        choices("Trier par", SORT_LABELS[tab.kind == "portal":], tab.sort,
                lambda v: set_tab_attr("sort", v))
        names = ["Mousse", "Lagune", "Ciel", "Lavande", "Rose", "Brique", "Ocre", "Pierre"]
        choices("Couleur", [("", "Couleur générale"), *zip(ACCENTS, names)], z.accent, set_accent)
        lock = m.addAction("Verrouiller la position")
        lock.setCheckable(True)
        lock.setChecked(z.locked)
        lock.toggled.connect(lambda v: (setattr(z, "locked", v), self.save()))
        if tab.kind == "static":
            ca = m.addAction("Recevoir les éléments non classés")
            ca.setCheckable(True)
            ca.setChecked(tab.catch_all)
            ca.toggled.connect(lambda v: self._set_catch_all(tab, v))
        m.addSeparator()
        m.addAction("Ajouter un onglet…", lambda: self.add_tab(win))
        m.addAction("Ajouter un dossier en onglet…", lambda: self.new_portal(win))
        others = [o for o in self.store.zones if o is not z]
        if others:
            sub = m.addMenu("Fusionner avec")
            for o in others:
                sub.addAction(o.tab.title, lambda o=o: self.merge(win, o))
        if len(z.tabs) > 1:
            m.addAction("Détacher cet onglet", lambda: self.detach(win, i))
        m.addSeparator()
        m.addAction("Tracer une nouvelle zone…", self.draw_zone)
        m.addAction("Réglages…", self.open_settings)
        m.addAction("Supprimer cet onglet…" if len(z.tabs) > 1 else "Supprimer la zone…",
                    lambda: self.remove_tab(z, i))
        self._popup(m, pos)

    def _set_catch_all(self, tab, on):
        for t in organizer.static_tabs(self.store.zones).values():
            t.catch_all = on and t is tab
        self.commit()

    def item_menu(self, win, entries, pos):
        if not entries:
            self.zone_menu(win, win.zone.active, pos)
            return
        m, one, tab = QMenu(), entries[0] if len(entries) == 1 else None, win.zone.tab
        real = [e for e in entries if not is_virtual(e.path)]
        m.addAction("Ouvrir", lambda: [self.open_entry(win, e) for e in entries])
        if one and one.path.startswith("::{645FF040"):
            m.addAction("Vider la corbeille…", win32.empty_recycle_bin)
        if one and real:
            if os.path.splitext(one.path)[1].lower() in (".exe", ".lnk", ".bat", ".cmd", ".msi"):
                m.addAction("Exécuter en tant qu'administrateur",
                            lambda: self.open_entry(win, one, "runas"))
            m.addAction("Afficher dans l'Explorateur", lambda: win32.show_in_explorer(one.path))
        targets = [(z, t) for z in self.store.zones for t in z.tabs
                   if t.kind == "static" and t is not tab]
        if targets and tab.kind == "static":
            sub = m.addMenu("Ranger dans")
            for _, t in targets:
                sub.addAction(t.title, lambda t=t: self.assign([e.path for e in entries], t))
        dirs = {norm(d) for d in self.desktop_dirs()}
        if tab.kind == "static" and real and all(norm(os.path.dirname(e.path)) not in dirs for e in real):
            m.addAction("Retirer de la zone", lambda: self._forget(tab, real))
        if len(real) == len(entries):
            m.addSeparator()
            m.addAction("Copier le chemin", lambda: QApplication.clipboard().setText(
                "\n".join(e.path for e in entries)))
            if one:
                m.addAction("Renommer…", lambda: self.rename_item(one))
            m.addAction("Mettre à la corbeille", lambda: self.recycle(entries))
            if one:
                m.addSeparator()
                m.addAction("Propriétés", lambda: self.open_entry(win, one, "properties"))
        self._popup(m, pos)

    def _forget(self, tab, entries):
        keys = {norm(e.path) for e in entries}
        tab.items = [p for p in tab.items if norm(p) not in keys]
        self.commit()
        for w in self.windows:
            w.refresh()

    # ------------------------------------------------------------ dialogues
    def _prepare(self, dlg):
        dlg.setWindowFlag(Qt.WindowStaysOnTopHint)
        dlg.setWindowIcon(theme.app_icon())
        win32.set_dark_titlebar(int(dlg.winId()), self.settings.theme != "light")

    def ask(self, title, label, text=""):
        d = QInputDialog()
        d.setWindowTitle(title)
        d.setLabelText(label)
        d.setTextValue(text)
        d.setOkButtonText("Valider")
        d.setCancelButtonText("Annuler")
        d.resize(380, 0)
        self._prepare(d)
        d.show()
        d.activateWindow()
        return d.textValue().strip() if d.exec() else ""

    def confirm(self, title, text, action):
        d = QMessageBox(QMessageBox.NoIcon, title, text)
        ok = d.addButton(action, QMessageBox.AcceptRole)
        d.setDefaultButton(d.addButton("Annuler", QMessageBox.RejectRole))
        self._prepare(d)
        d.exec()
        return d.clickedButton() is ok

    def warn(self, text):
        d = QMessageBox(QMessageBox.NoIcon, APP_NAME, text)
        self._prepare(d)
        d.exec()
