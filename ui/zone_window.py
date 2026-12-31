"""Fenêtre d'une zone : en-tête à onglets, repli, déplacement, redimensionnement."""
from PySide6.QtCore import (QEasingCurve, QPoint, QPointF, QRect, QRectF, Qt, QTimer,
                            QVariantAnimation, Signal)
from PySide6.QtGui import QColor, QCursor, QFont, QFontMetrics, QPainter, QPen
from PySide6.QtWidgets import QApplication, QWidget

from core import geometry, win32
from core.constants import ANIM_MS, HEADER_H, MIN_H, MIN_W

from . import theme
from .items import ItemView

EDGE = 7
RADIUS = 8


class Header(QWidget):
    """En-tête entièrement dessiné : retour, onglets, repli et menu."""
    tab_clicked = Signal(int)
    toggled = Signal()
    menu_asked = Signal(QPoint, int)
    back = Signal()
    drag_started = Signal(QPoint)
    drag_moved = Signal(QPoint)
    drag_ended = Signal()

    def __init__(self, win):
        super().__init__(win)
        self.win, self.hover, self.press, self.dragging = win, QPoint(-1, -1), None, False
        self.setMouseTracking(True)
        self.setAcceptDrops(True)
        self.title_font = QFont("Segoe UI Variable Text")
        self.title_font.setPixelSize(13)
        self.title_font.setWeight(QFont.DemiBold)

    def layout_rects(self):
        z, h = self.win.zone, self.height()
        rects, x = {}, 12
        rects["menu"] = QRect(self.width() - 34, (h - 26) // 2, 26, 26)
        rects["fold"] = QRect(self.width() - 62, (h - 26) // 2, 26, 26)
        if self.win.can_go_back():
            rects["back"] = QRect(6, (h - 26) // 2, 26, 26)
            x = 36
        fm = QFontMetrics(self.title_font)
        room = max(20, rects["fold"].left() - 6 - x)
        want = [fm.horizontalAdvance(self.win.tab_title(i)) + 20 for i in range(len(z.tabs))]
        scale = min(1.0, room / sum(want))
        for i, w in enumerate(want):
            w = int(w * scale)
            rects[i] = QRect(x - 4, 5, w, h - 10)
            x += w
        return rects

    def hit(self, pos):
        return next((k for k, r in self.layout_rects().items() if r.contains(pos)), None)

    def paintEvent(self, _):
        w = self.win
        t, accent = theme.tokens(w.settings.theme), w.accent()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setFont(self.title_font)
        fm, over, active_win = QFontMetrics(self.title_font), self.hit(self.hover), w.underMouse()
        for key, r in self.layout_rects().items():
            if isinstance(key, int):
                current, several = key == w.zone.active, len(w.zone.tabs) > 1
                if several and (current or key == over):
                    p.setPen(Qt.NoPen)
                    p.setBrush(theme.alpha(t["zone_line"], 30 if current else 16))
                    p.drawRoundedRect(r, 6, 6)
                p.setPen(QColor(t["text"] if current else t["muted"]))
                inner = r.adjusted(9 if several else 4, 0, -4, 0)
                p.drawText(inner, Qt.AlignVCenter | Qt.AlignLeft,
                           fm.elidedText(w.tab_title(key), Qt.ElideRight, inner.width()))
                if current:
                    p.setPen(QPen(QColor(accent), 2, Qt.SolidLine, Qt.RoundCap))
                    y = r.bottom() - 1
                    p.drawLine(QPointF(inner.left() + 1, y), QPointF(inner.left() + 15, y))
                continue
            if key != "back" and not active_win and not (key == "fold" and w.zone.collapsed):
                continue
            if key == over:
                p.setPen(Qt.NoPen)
                p.setBrush(theme.alpha(t["zone_line"], 30))
                p.drawRoundedRect(r, 6, 6)
            c = QPointF(r.center()) + QPointF(.5, .5)
            p.setPen(QPen(QColor(t["text"]), 1.6, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            if key == "menu":
                p.setBrush(QColor(t["text"]))
                p.setPen(Qt.NoPen)
                for dx in (-5, 0, 5):
                    p.drawEllipse(c + QPointF(dx, 0), 1.5, 1.5)
            else:
                pts = ([(2, -4), (-2, 0), (2, 4)] if key == "back"
                       else [(-4, -2), (0, 2), (4, -2)] if w.zone.collapsed
                       else [(-4, 2), (0, -2), (4, 2)])
                p.setBrush(Qt.NoBrush)
                p.drawPolyline([c + QPointF(*q) for q in pts])

    def mousePressEvent(self, e):
        if e.button() == Qt.LeftButton:
            self.press, self.dragging = e.position().toPoint(), False

    def mouseMoveEvent(self, e):
        self.hover = e.position().toPoint()
        self.setCursor(Qt.ArrowCursor)
        if self.press is not None and not self.win.zone.locked:
            if not self.dragging and ((self.hover - self.press).manhattanLength()
                                      >= QApplication.startDragDistance()):
                self.dragging = True
                self.drag_started.emit(e.globalPosition().toPoint())
            if self.dragging:
                self.drag_moved.emit(e.globalPosition().toPoint())
        self.update()

    def mouseReleaseEvent(self, e):
        if e.button() != Qt.LeftButton or self.press is None:
            return
        key, dragging = self.hit(self.press), self.dragging
        self.press, self.dragging = None, False
        if dragging:
            self.drag_ended.emit()
        elif key == "menu":
            self.menu_asked.emit(e.globalPosition().toPoint(), self.win.zone.active)
        elif key == "fold":
            self.toggled.emit()
        elif key == "back":
            self.back.emit()
        elif isinstance(key, int):
            self.tab_clicked.emit(key)

    def mouseDoubleClickEvent(self, e):
        if e.button() == Qt.LeftButton and self.hit(e.position().toPoint()) not in ("menu", "fold", "back"):
            self.toggled.emit()

    def contextMenuEvent(self, e):
        key = self.hit(e.pos())
        self.menu_asked.emit(e.globalPos(), key if isinstance(key, int) else self.win.zone.active)

    def leaveEvent(self, _):
        self.hover = QPoint(-1, -1)
        self.update()

    def dragEnterEvent(self, e):
        # Survoler l'en-tête avec un fichier déplie la zone ou change d'onglet.
        self.win.temporary_expand()
        e.acceptProposedAction()

    def dragMoveEvent(self, e):
        key = self.hit(e.position().toPoint())
        if isinstance(key, int) and key != self.win.zone.active:
            self.tab_clicked.emit(key)

    def dropEvent(self, e):
        self.win.view.drop_row = self.win.view.model().rowCount()
        self.win.view.dropEvent(e)


class ZoneWindow(QWidget):
    changed = Signal()
    geometry_edited = Signal()

    def __init__(self, zone, app):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.NoDropShadowWindowHint)
        self.zone, self.app, self.settings = zone, app, app.store.settings
        self.nav = {}             # sous-dossier affiché, par onglet portail
        self.expanded = False     # déplié temporairement au survol
        self.resizing = self.start = None
        self.setWindowTitle("Parcelles – zone")
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setMouseTracking(True)
        self.setMinimumSize(1, 1)

        self.header = Header(self)
        self.view = ItemView(app.loader, self.settings, self)
        self.header.tab_clicked.connect(self.set_tab)
        self.header.toggled.connect(self.toggle_collapsed)
        self.header.back.connect(self.go_back)
        self.header.menu_asked.connect(lambda pos, i: app.zone_menu(self, i, pos))
        self.header.drag_started.connect(self._begin)
        self.header.drag_moved.connect(self._move)
        self.header.drag_ended.connect(self._end)
        self.view.opened.connect(lambda e: app.open_entry(self, e))
        self.view.menu_asked.connect(lambda sel, pos: app.item_menu(self, sel, pos))
        self.view.dropped.connect(lambda *a: app.drop(self, *a))
        self.view.selectionModel().selectionChanged.connect(lambda s, _: s and app.clear_others(self))

        self.anim = QVariantAnimation(self, duration=ANIM_MS, easingCurve=QEasingCurve.OutCubic)
        self.anim.valueChanged.connect(lambda h: self.resize(self.width(), int(h)))
        self.hover_timer = QTimer(self, singleShot=True, interval=220, timeout=self.temporary_expand)
        self.leave_timer = QTimer(self, interval=250, timeout=self._check_leave)

        win32.set_no_activate(int(self.winId()))
        self.apply_style()
        self.place()

    # --- état
    def accent(self):
        return self.zone.accent or self.settings.accent

    def folder(self) -> str:
        return self.nav.get(self.zone.tab.id, self.zone.tab.path)

    def can_go_back(self):
        t = self.zone.tab
        return t.kind == "portal" and self.nav.get(t.id, t.path) != t.path

    def tab_title(self, i):
        t = self.zone.tabs[i]
        if i == self.zone.active and self.can_go_back():
            return self.folder().rstrip("\\/").replace("/", "\\").split("\\")[-1]
        return t.title

    def apply_style(self):
        v, t = self.view, self.zone.tab
        v.mode, v.accent = t.view, self.accent()
        v.empty_text = ("Dossier vide ou inaccessible" if t.kind == "portal"
                        else "Glissez ici des fichiers, des dossiers ou des raccourcis")
        v.relayout()
        win32.set_blur(int(self.winId()), self.settings.blur)
        self.header.update()
        self.update()

    def refresh(self):
        t = self.zone.tab
        if t.kind == "portal":
            self.app.list_portal(self, self.folder())
        else:
            self.view.model().set_paths(t.items, t.sort)
        self.header.update()

    def portal_ready(self, folder, paths):
        if self.zone.tab.kind == "portal" and folder == self.folder():
            sort = self.zone.tab.sort
            self.view.model().set_paths(paths, "name" if sort == "manual" else sort)

    def set_tab(self, i):
        if i != self.zone.active:
            self.zone.active = i
            self.view.clearSelection()
            self.apply_style()
            self.refresh()
            self.changed.emit()

    def navigate(self, folder):
        self.nav[self.zone.tab.id] = folder
        self.view.scrollToTop()
        self.refresh()
        self.app.update_watcher()

    def go_back(self):
        parent = self.folder().rstrip("\\/").rpartition("\\")[0]
        root = self.zone.tab.path
        self.navigate(parent if len(parent) > len(root.rstrip("\\/")) else root)

    # --- géométrie
    def place(self):
        z = self.zone
        x, y, w, h = geometry.fit((z.x, z.y, z.w, z.h), self.app.screens())
        self.anim.stop()
        self.setGeometry(x, y, w, HEADER_H if z.collapsed and not self.expanded else h)

    def toggle_collapsed(self):
        self.zone.collapsed = not self.zone.collapsed
        self.expanded = False
        self.leave_timer.stop()
        self._animate(HEADER_H if self.zone.collapsed else self.zone.h)
        self.changed.emit()

    def temporary_expand(self):
        if self.zone.collapsed and not self.expanded:
            self.expanded = True
            self._animate(self.zone.h)
            self.leave_timer.start()

    def _check_leave(self):
        if (self.geometry().contains(QCursor.pos()) or QApplication.activePopupWidget()
                or QApplication.mouseButtons() != Qt.NoButton):
            return
        self.leave_timer.stop()
        if self.expanded:
            self.expanded = False
            self._animate(HEADER_H)

    def _animate(self, h):
        self.anim.stop()
        if self.settings.animations:
            self.anim.setStartValue(float(self.height()))
            self.anim.setEndValue(float(h))
            self.anim.start()
        else:
            self.resize(self.width(), h)

    def _begin(self, pos):
        self.anim.stop()
        self.start = (pos, self.geometry())

    def _move(self, pos):
        if not self.start:
            return
        g = self.start[1].translated(pos - self.start[0])
        rect = (g.x(), g.y(), g.width(), g.height())
        if self.settings.snap:
            rect = geometry.snap_move(rect, self.app.other_rects(self), self.app.screens())
        self.move(rect[0], rect[1])

    def _end(self):
        self.start = None
        self.zone.x, self.zone.y = self.x(), self.y()
        self.geometry_edited.emit()

    def _edges(self, pos):
        if self.zone.locked:
            return ""
        e = "l" if pos.x() < EDGE else "r" if pos.x() >= self.width() - EDGE else ""
        folded = self.zone.collapsed and not self.expanded
        return e + ("b" if pos.y() >= self.height() - EDGE and not folded else "")

    def mousePressEvent(self, e):
        if e.button() == Qt.LeftButton:
            self.resizing = self._edges(e.position().toPoint())
            if self.resizing:
                self._begin(e.globalPosition().toPoint())

    def mouseMoveEvent(self, e):
        if not self.resizing:
            self.setCursor({"l": Qt.SizeHorCursor, "r": Qt.SizeHorCursor, "b": Qt.SizeVerCursor,
                            "lb": Qt.SizeBDiagCursor, "rb": Qt.SizeFDiagCursor}
                           .get(self._edges(e.position().toPoint()), Qt.ArrowCursor))
            return
        d, g = e.globalPosition().toPoint() - self.start[0], self.start[1]
        x, y, w, h = g.x(), g.y(), g.width(), g.height()
        if "l" in self.resizing:
            x, w = x + d.x(), w - d.x()
        if "r" in self.resizing:
            w += d.x()
        if "b" in self.resizing:
            h += d.y()
        if self.settings.snap:
            x, y, w, h = geometry.snap_resize((x, y, w, h), self.resizing,
                                              self.app.other_rects(self), self.app.screens())
        if w < MIN_W:
            x, w = (g.right() + 1 - MIN_W if "l" in self.resizing else x), MIN_W
        if "b" in self.resizing:
            h = max(MIN_H, h)
        self.setGeometry(x, y, w, h)

    def mouseReleaseEvent(self, e):
        if self.resizing:
            g, z = self.geometry(), self.zone
            z.x, z.y, z.w = g.x(), g.y(), g.width()
            if "b" in self.resizing:
                z.h = g.height()
            self.start = None
            self.geometry_edited.emit()
        self.resizing = None

    def resizeEvent(self, e):
        w, h = self.width(), self.height()
        self.header.setGeometry(EDGE, 0, max(1, w - 2 * EDGE), min(h, HEADER_H))
        body = h - HEADER_H - EDGE
        self.view.setVisible(body > 8)
        if body > 8:
            self.view.setGeometry(EDGE, HEADER_H, max(1, w - 2 * EDGE), body)

    def enterEvent(self, _):
        self.header.update()
        if self.zone.collapsed and self.settings.hover_expand:
            self.hover_timer.start()

    def leaveEvent(self, _):
        self.header.update()
        self.hover_timer.stop()

    def paintEvent(self, _):
        t = theme.tokens(self.settings.theme)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        r = QRectF(self.rect()).adjusted(.5, .5, -.5, -.5)
        # Jamais totalement transparent : un pixel d'alpha nul laisserait passer les clics.
        p.setBrush(theme.alpha(t["zone"], max(3, round(self.settings.opacity * 2.55))))
        p.setPen(QPen(theme.alpha(t["zone_line"], 38), 1))
        p.drawRoundedRect(r, RADIUS, RADIUS)
