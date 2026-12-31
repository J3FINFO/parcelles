import json

from core import geometry, organizer as o
from core.models import Rule, Tab, Zone
from core.store import Store


def make(tmp_path, *names):
    for n in names:
        p = tmp_path / n
        p.mkdir() if "." not in n else p.write_text("x")
    return o.list_folder(str(tmp_path))


def everything(zones):
    return sorted(i for t in o.static_tabs(zones).values() for i in t.items)


def test_auto_layout_places_every_item_once(tmp_path):
    items = make(tmp_path, "a.pdf", "b.lnk", "c.png", "dossier", "x.zzz", "z.zip", "m.mp3")
    zones, rules = o.auto_layout(items, (0, 0, 1920, 1080))
    assert everything(zones) == sorted(items)
    assert sum(t.catch_all for t in o.static_tabs(zones).values()) == 1
    rects = [(z.x, z.y, z.w, z.h) for z in zones]
    for i, a in enumerate(rects):
        assert a[0] >= 0 and a[0] + a[2] <= 1920 and a[1] + a[3] <= 1080
        for b in rects[i + 1:]:
            assert (a[0] + a[2] <= b[0] or b[0] + b[2] <= a[0]
                    or a[1] + a[3] <= b[1] or b[1] + b[3] <= a[1])


def test_reconcile_prunes_routes_and_adopts(tmp_path):
    items = make(tmp_path, "a.pdf", "b.qqq")
    docs = Tab(title="Docs", items=[str(tmp_path / "disparu.txt")])
    zones = [Zone(tabs=[docs])]
    rules = [Rule("Documents", "", docs.id)]
    assert o.reconcile(zones, rules, items, [str(tmp_path)], adopt_all=False)
    assert docs.items == [str(tmp_path / "a.pdf")]
    assert o.reconcile(zones, rules, items, [str(tmp_path)], adopt_all=True)
    assert everything(zones) == sorted(items) and zones[-1].tab.catch_all
    assert not o.reconcile(zones, rules, items, [str(tmp_path)], adopt_all=True)


def test_reconcile_keeps_items_of_unplugged_drive(tmp_path):
    t = Tab(items=["Q:\\absent\\film.mkv"])
    assert not o.reconcile([Zone(tabs=[t])], [], [], [str(tmp_path)], True)


def test_pattern_rule_and_apply(tmp_path):
    items = make(tmp_path, "Facture_1.pdf", "autre.pdf")
    a, b = Tab(items=list(items)), Tab()
    zones = [Zone(tabs=[a, b])]
    o.apply_rules(zones, [Rule("Motif", "facture*; *.bak", b.id)], items)
    assert [o.display_name(i) for i in b.items] == ["Facture_1.pdf"]
    assert [o.display_name(i) for i in a.items] == ["autre.pdf"]


def test_store_roundtrip_and_corruption(tmp_path):
    s = Store(tmp_path)
    s.zones = [Zone(x=5, tabs=[Tab(title="Été"), Tab(title="B")], active=1)]
    s.take_snapshot("un")
    s.zones[0].x = 99
    s.save()
    s2 = Store(tmp_path)
    assert s2.zones[0].x == 99 and s2.zones[0].tab.title == "B"
    s2.restore_snapshot(s2.snapshots[0])
    assert s2.zones[0].x == 5 and s2.snapshots[0]["auto"]
    s.file.write_text("{cassé", encoding="utf-8")
    assert Store(tmp_path).zones == []
    assert list(tmp_path.glob("config.abime-*"))
    s.file.write_text(json.dumps({"zones": [{"tabs": [], "futur": 1, "active": 9}]}))
    assert Store(tmp_path).zones[0].tab


def test_snap_and_fit():
    scr = [(0, 0, 1000, 800)]
    assert geometry.snap_move((4, 300, 200, 100), [], scr)[0] == 10
    assert geometry.snap_move((315, 98, 200, 100), [(100, 100, 200, 100)], scr)[:2] == (310, 100)
    assert geometry.snap_resize((100, 100, 885, 100), "r", [], scr)[2] == 890
    assert geometry.fit((5000, 100, 300, 200), scr) == (700, 100, 300, 200)
