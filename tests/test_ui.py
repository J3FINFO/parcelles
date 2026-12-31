"""Parcours de l'interface sur un faux Bureau : le vrai n'est jamais lu ni modifié."""
import time

import pytest
from PySide6.QtCore import QMimeData, QPoint, QPointF, Qt, QUrl
from PySide6.QtGui import QDropEvent
from PySide6.QtWidgets import QApplication

from core import win32
from core.models import Tab, Zone
from core.store import Store


@pytest.fixture
def ctl(tmp_path, monkeypatch):
    app = QApplication.instance() or QApplication([])
    app.setQuitOnLastWindowClosed(False)
    desk = tmp_path / "bureau"
    desk.mkdir()
    for n in ("a.pdf", "b.txt", "c.png", "d.zzz"):
        (desk / n).write_text("x")
    (desk / "dossier").mkdir()
    monkeypatch.setenv("PARCELLES_DESKTOP", str(desk))
    monkeypatch.setattr(win32, "set_native_icons", lambda v: None)
    from ui.controller import Controller
    c = Controller(Store(tmp_path / "conf"))
    c.desk = desk
    c.settings.dblclick_hide = c.settings.animations = False
    c.start()
    yield c
    c.shutdown()
    for w in c.windows:
        w.close()
    c.tray.hide()


def wait(cond, s=4):
    end = time.time() + s
    while time.time() < end:
        QApplication.processEvents()
        if cond():
            return True
        time.sleep(.01)
    return False


def items(c):
    return sorted(i for z in c.store.zones for t in z.tabs for i in t.items)


def test_organize_then_new_file_is_routed(ctl):
    ctl.organize()
    assert len(items(ctl)) == 5
    (ctl.desk / "nouveau.docx").write_text("x")
    docs = next(z.tab for z in ctl.store.zones if z.tab.title == "Documents")
    assert wait(lambda: any(p.endswith("nouveau.docx") for p in docs.items))


def test_assign_reorders_and_moves(ctl):
    a, b = Tab(title="A"), Tab(title="B")
    ctl.add_zone(Zone(tabs=[a, b]))
    p = [str(ctl.desk / n) for n in ("a.pdf", "b.txt", "c.png")]
    ctl.assign(p, a)
    ctl.assign([p[0]], a, 3)
    assert a.items == [p[1], p[2], p[0]]
    ctl.assign([p[2]], b)
    assert a.items == [p[1], p[0]] and b.items == [p[2]]


def test_external_drop_never_reports_move(ctl):
    ctl.add_zone(Zone(tabs=[Tab()]))
    w = ctl.windows[0]
    mime = QMimeData()
    mime.setUrls([QUrl.fromLocalFile(str(ctl.desk / "a.pdf"))])
    e = QDropEvent(QPointF(20, 20), Qt.CopyAction | Qt.MoveAction, mime, Qt.LeftButton, Qt.NoModifier)
    w.view.dropEvent(e)
    assert e.dropAction() == Qt.CopyAction
    assert w.zone.tab.items == [str(ctl.desk / "a.pdf")] and (ctl.desk / "a.pdf").exists()


def test_portal_navigation_and_real_move(ctl):
    sub = ctl.desk / "dossier"
    (sub / "interne").mkdir()
    ctl.add_zone(Zone(tabs=[Tab(kind="portal", path=str(sub), sort="name")]))
    w = ctl.windows[0]
    assert wait(lambda: w.view.model().rowCount() == 1)
    w.navigate(str(sub / "interne"))
    assert w.can_go_back()
    w.go_back()
    assert not w.can_go_back() and w.folder() == str(sub)
    ctl.drop(w, [str(ctl.desk / "b.txt")], 0, True, False)
    assert wait(lambda: (sub / "b.txt").exists() and not (ctl.desk / "b.txt").exists())
    assert wait(lambda: w.view.model().rowCount() == 2)


def test_merge_detach_remove_restore(ctl, monkeypatch):
    ctl.organize()
    n, before = len(ctl.store.zones), items(ctl)
    ctl.merge(ctl.windows[0], ctl.store.zones[1])
    assert len(ctl.windows) == n - 1 and items(ctl) == before
    win = next(w for w in ctl.windows if len(w.zone.tabs) == 2)
    ctl.detach(win, 0)
    assert len(ctl.windows) == n and items(ctl) == before
    ctl.settings.hide_native = True
    monkeypatch.setattr(ctl, "confirm", lambda *a: True)
    for z in list(ctl.store.zones):
        ctl.remove_tab(z, 0)
    assert items(ctl) == before          # rien ne disparaît quand Windows masque ses icônes
    ctl.restore(ctl.store.snapshots[-1])
    assert ctl.windows


def test_rename_keeps_place(ctl, monkeypatch):
    a = Tab()
    ctl.add_zone(Zone(tabs=[a]))
    ctl.assign([str(ctl.desk / "a.pdf"), str(ctl.desk / "b.txt")], a)
    monkeypatch.setattr(ctl, "ask", lambda *x: "z.pdf")
    ctl.rename_item(ctl.windows[0].view.model().entries[0])
    assert a.items == [str(ctl.desk / "z.pdf"), str(ctl.desk / "b.txt")]


def test_fold_move_and_settings_pages(ctl):
    ctl.organize()
    w = ctl.windows[0]
    h = w.height()
    w.toggle_collapsed()
    assert w.height() == 36
    w.temporary_expand()
    assert w.height() == h and w.zone.collapsed
    w._begin(QPoint(0, 0)); w._move(QPoint(300, 200)); w._end()
    assert (w.zone.x, w.zone.y) == (w.x(), w.y())
    ctl.open_settings()
    s = ctl.settings_window
    for i in range(s.stack.count()):
        s.nav.setCurrentRow(i)
        QApplication.processEvents()
        assert not s.grab().isNull()
    s.close()


def test_icons_load_and_zorder(ctl):
    ctl.organize()
    assert wait(lambda: len(ctl.loader.cache) >= 5)
    assert all(not p.isNull() for p in ctl.loader.cache.values())
    ctl._tick()
    ids = [int(w.winId()) for w in ctl.windows]
    host, u = win32.find_desktop()[0], win32.user32
    above, h = [], u.GetWindow(host, 3)
    while h and len(above) < len(ids):
        if u.IsWindowVisible(h):
            above.append(h)
        h = u.GetWindow(h, 3)
    assert set(above) == set(ids)
