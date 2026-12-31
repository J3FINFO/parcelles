"""Vue des éléments d'une zone : modèle, dessin et glisser-déposer."""
import json
import os
from dataclasses import dataclass

from PySide6.QtCore import (QAbstractListModel, QMimeData, QModelIndex, QPoint, QRect, QRectF,
                            QSize, Qt, QUrl, Signal)
from PySide6.QtGui import QColor, QDrag, QFontMetrics, QPainter, QPixmap, QTextLayout, QTextOption
from PySide6.QtWidgets import QAbstractItemView, QFrame, QListView, QStyle, QStyledItemDelegate

from core import organizer

from . import theme

MIME = "application/x-parcelles-items"


@dataclass
class Entry:
    path: str
    name: str
    is_dir: bool = False
    mtime: float = 0
    size: int = 0


def make_entry(path: str) -> Entry:
    e = Entry(path, organizer.display_name(path))
    if not organizer.is_virtual(path) and not path.startswith("\\\\"):
        try:
            st = os.stat(path)
            e.is_dir, e.mtime, e.size = os.path.isdir(path), st.st_mtime, st.st_size
        except OSError:
            pass
    return e


SORTS = {
    "name": lambda e: (not e.is_dir, e.name.lower()),
    "type": lambda e: (not e.is_dir, os.path.splitext(e.path)[1].lower(), e.name.lower()),
    "date": lambda e: -e.mtime,
    "size": lambda e: -e.size,
}


class ItemModel(QAbstractListModel):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.entries: list[Entry] = []

    def set_paths(self, paths, sort):
        entries = [make_entry(p) for p in paths]
        if sort in SORTS:
            entries.sort(key=SORTS[sort])
        if entries != self.entries:
            self.beginResetModel()
            self.entries = entries
            self.endResetModel()

    def rowCount(self, parent=QModelIndex()):
        return 0 if parent.isValid() else len(self.entries)

    def data(self, index, role=Qt.DisplayRole):
        if not index.isValid():
            return None
        e = self.entries[index.row()]
        if role == Qt.DisplayRole:
            return e.name
        if role == Qt.UserRole:
            return e
        if role == Qt.ToolTipRole:
            return e.name if organizer.is_virtual(e.path) else e.path
        return None

    def flags(self, index):
        return Qt.ItemIsEnabled | Qt.ItemIsSelectable | Qt.ItemIsDragEnabled

    def icon_ready(self, path):
        for i, e in enumerate(self.entries):
            if e.path == path:
                self.dataChanged.emit(self.index(i), self.index(i))


class ItemDelegate(QStyledItemDelegate):
    def __init__(self, view):
        super().__init__(view)
        self.view = view

    def paint(self, p, opt, index):
        v, e = self.view, index.data(Qt.UserRole)
        t = theme.tokens(v.settings.theme)
        r = opt.rect.adjusted(2, 2, -2, -2)
        p.save()
        p.setRenderHint(QPainter.Antialiasing)
        selected, hover = opt.state & QStyle.State_Selected, opt.state & QStyle.State_MouseOver
        if selected or hover:
            p.setPen(Qt.NoPen)
            p.setBrush(theme.alpha(v.accent, 90) if selected else theme.alpha(t["zone_line"], 26))
            p.drawRoundedRect(r, 7, 7)
        size, listing = v.icon_px(), v.mode == "list"
        if listing:
            box = QRect(r.left() + 6, r.center().y() - size // 2 + 1, size, size)
        else:
            top = r.top() + 6 if v.settings.show_labels else r.center().y() - size // 2
            box = QRect(r.center().x() - size // 2, top, size, size)
        dpr = v.devicePixelRatioF()
        pm = v.loader.get(e.path, e.mtime, round(size * dpr))
        if pm is None or pm.isNull():
            p.setPen(Qt.NoPen)
            p.setBrush(theme.alpha(t["zone_line"], 22))
            p.drawRoundedRect(box.adjusted(4, 4, -4, -4), 6, 6)
        else:
            w, h = pm.width() / dpr, pm.height() / dpr
            p.setRenderHint(QPainter.SmoothPixmapTransform)
            p.drawPixmap(QRectF(box.x() + (size - w) / 2, box.y() + (size - h) / 2, w, h), pm,
                         QRectF(pm.rect()))
        dark = v.settings.theme != "light"
        if listing:
            tr = r.adjusted(size + 16, 0, -6, 0)
            text = opt.fontMetrics.elidedText(e.name, Qt.ElideMiddle, tr.width())
            self._text(p, QRectF(tr), text, t, dark, Qt.AlignVCenter | Qt.AlignLeft)
        elif v.settings.show_labels:
            fm = opt.fontMetrics
            y = box.bottom() + 5
            for line in self._lines(e.name, opt.font, fm, r.width() - 6):
                self._text(p, QRectF(r.left(), y, r.width(), fm.height()), line, t, dark,
                           Qt.AlignCenter)
                y += fm.height()
        p.restore()

    @staticmethod
    def _text(p, rect, text, t, dark, align):
        if dark:
            p.setPen(QColor(0, 0, 0, 150))
            p.drawText(rect.translated(0, 1), align | Qt.TextSingleLine, text)
        p.setPen(QColor(t["text"]))
        p.drawText(rect, align | Qt.TextSingleLine, text)

    @staticmethod
    def _lines(text, font, fm, width):
        layout = QTextLayout(text, font)
        layout.setTextOption(QTextOption(Qt.AlignLeft))
        opt = layout.textOption()
        opt.setWrapMode(QTextOption.WrapAtWordBoundaryOrAnywhere)
        layout.setTextOption(opt)
        layout.beginLayout()
        first = layout.createLine()
        first.setLineWidth(width)
        n = first.textLength()
        layout.endLayout()
        rest = text[n:].strip()
        return [text[:n].strip()] + ([fm.elidedText(rest, Qt.ElideRight, width)] if rest else [])

    def sizeHint(self, opt, index):
        return self.view.cell()


class ItemView(QListView):
    opened = Signal(object)
    menu_asked = Signal(object, QPoint)
    dropped = Signal(object, int, bool, bool)     # chemins, ligne, interne, copie demandée
    drag_over = Signal()

    def __init__(self, loader, settings, parent=None):
        super().__init__(parent)
        self.loader, self.settings = loader, settings
        self.mode, self.accent, self.empty_text = "icons", settings.accent, ""
        self.drop_row = -1
        self.setModel(ItemModel(self))
        self.setItemDelegate(ItemDelegate(self))
        self.setFrameShape(QFrame.NoFrame)
        self.setStyleSheet("QListView{background:transparent;border:none;}")
        self.viewport().setAutoFillBackground(False)
        self.setSelectionMode(QAbstractItemView.ExtendedSelection)
        self.setSelectionRectVisible(True)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.setVerticalScrollMode(QAbstractItemView.ScrollPerPixel)
        self.setMouseTracking(True)
        self.setUniformItemSizes(True)
        self.setFocusPolicy(Qt.NoFocus)
        self.doubleClicked.connect(lambda i: self.opened.emit(i.data(Qt.UserRole)))
        loader.loaded.connect(self.model().icon_ready)

    def icon_px(self):
        return 20 if self.mode == "list" else self.settings.icon_size

    def cell(self) -> QSize:
        s = self.settings.icon_size
        if self.mode == "list":
            return QSize(max(60, self.viewport().width() - 2), 32)
        if not self.settings.show_labels:
            return QSize(s + 20, s + 20)
        # Les colonnes se répartissent sur toute la largeur disponible.
        base, avail = s + 36, max(1, self.viewport().width() - 2)
        cols = max(1, avail // base)
        return QSize(avail // cols, s + 18 + 2 * QFontMetrics(self.font()).height())

    def relayout(self):
        listing = self.mode == "list"
        self.setViewMode(QListView.ListMode if listing else QListView.IconMode)
        self.setFlow(QListView.TopToBottom if listing else QListView.LeftToRight)
        self.setWrapping(not listing)
        self.setMovement(QListView.Static)
        self.setResizeMode(QListView.Adjust)
        self.setDragEnabled(True)
        self.setAcceptDrops(True)
        self.viewport().setAcceptDrops(True)
        self.setGridSize(self.cell())
        self.viewport().update()

    def resizeEvent(self, e):
        super().resizeEvent(e)
        if self.gridSize() != self.cell():
            self.setGridSize(self.cell())

    def selected(self) -> list[Entry]:
        return [i.data(Qt.UserRole) for i in sorted(self.selectedIndexes(), key=lambda i: i.row())]

    def contextMenuEvent(self, e):
        idx = self.indexAt(e.pos())
        if idx.isValid() and not self.selectionModel().isSelected(idx):
            self.clearSelection()
            self.setCurrentIndex(idx)
        self.menu_asked.emit(self.selected() if idx.isValid() else [], e.globalPos())

    def paintEvent(self, e):
        super().paintEvent(e)
        t = theme.tokens(self.settings.theme)
        p = QPainter(self.viewport())
        if not self.model().rowCount() and self.empty_text:
            p.setPen(QColor(t["muted"]))
            p.drawText(self.viewport().rect().adjusted(16, 8, -16, -8),
                       Qt.AlignCenter | Qt.TextWordWrap, self.empty_text)
        if self.drop_row >= 0 and self.model().rowCount():
            n = self.model().rowCount()
            r = self.visualRect(self.model().index(min(self.drop_row, n - 1)))
            after = self.drop_row >= n
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(self.accent))
            if self.mode == "list":
                p.drawRoundedRect(r.left(), r.bottom() if after else r.top() - 1, r.width(), 3, 1, 1)
            else:
                p.drawRoundedRect(r.right() if after else r.left() - 1, r.top() + 6, 3,
                                  r.height() - 12, 1, 1)

    # --- glisser-déposer
    def startDrag(self, actions):
        entries = self.selected()
        if not entries:
            return
        mime = QMimeData()
        mime.setData(MIME, json.dumps([e.path for e in entries]).encode())
        urls = [QUrl.fromLocalFile(e.path) for e in entries if not organizer.is_virtual(e.path)]
        if urls:
            mime.setUrls(urls)
        drag = QDrag(self)
        drag.setMimeData(mime)
        e = entries[0]
        size = self.icon_px()
        pm = self.loader.get(e.path, e.mtime, round(size * self.devicePixelRatioF()))
        if pm:
            pm = QPixmap(pm)
            pm.setDevicePixelRatio(self.devicePixelRatioF())
            drag.setPixmap(pm)
            drag.setHotSpot(QPoint(size // 2, size // 2))
        drag.exec(Qt.CopyAction | Qt.MoveAction | Qt.LinkAction, Qt.MoveAction)

    @staticmethod
    def _paths(mime):
        if mime.hasFormat(MIME):
            return json.loads(bytes(mime.data(MIME)).decode()), True
        return [os.path.normpath(u.toLocalFile()) for u in mime.urls() if u.isLocalFile()], False

    def _accept(self, e):
        # Ne jamais répondre « déplacer » : l'Explorateur supprimerait alors l'original.
        possible = e.possibleActions()
        e.setDropAction(Qt.CopyAction if possible & Qt.CopyAction else Qt.LinkAction)
        e.accept()

    def dragEnterEvent(self, e):
        if e.mimeData().hasFormat(MIME) or any(u.isLocalFile() for u in e.mimeData().urls()):
            self._accept(e)
            self.drag_over.emit()
        else:
            e.ignore()

    def dragMoveEvent(self, e):
        idx = self.indexAt(e.position().toPoint())
        row = self.model().rowCount()
        if idx.isValid():
            c, pos = self.visualRect(idx).center(), e.position()
            row = idx.row() + ((pos.y() > c.y()) if self.mode == "list" else (pos.x() > c.x()))
        if row != self.drop_row:
            self.drop_row = row
            self.viewport().update()
        self._accept(e)

    def dragLeaveEvent(self, e):
        self.drop_row = -1
        self.viewport().update()

    def dropEvent(self, e):
        row, self.drop_row = self.drop_row, -1
        paths, internal = self._paths(e.mimeData())
        self._accept(e)
        self.viewport().update()
        if paths:
            self.dropped.emit(paths, row, internal, bool(e.modifiers() & Qt.ControlModifier))
