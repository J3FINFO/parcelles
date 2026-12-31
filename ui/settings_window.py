"""Fenêtre des réglages. Chaque changement s'applique immédiatement."""
from PySide6.QtCore import QEasingCurve, QPointF, QRectF, QSize, Qt, QVariantAnimation, Signal
from PySide6.QtGui import QColor, QPainter, QPen
from PySide6.QtWidgets import (QAbstractButton, QComboBox, QFrame, QHBoxLayout, QLabel, QLineEdit,
                               QListWidget, QPushButton, QScrollArea, QSizePolicy, QSlider,
                               QStackedWidget, QVBoxLayout, QWidget)

from core import organizer, win32
from core.constants import ACCENTS, APP_NAME, BUILD_DATE, HOTKEY_HIDE, HOTKEY_PEEK, VERSION
from core.models import Rule

from . import theme


class Switch(QAbstractButton):
    def __init__(self, ctl, checked):
        super().__init__(checkable=True, checked=checked)
        self.ctl, self.pos_ = ctl, float(checked)
        self.setCursor(Qt.PointingHandCursor)
        self.anim = QVariantAnimation(self, duration=130, easingCurve=QEasingCurve.OutCubic)
        self.anim.valueChanged.connect(self._step)
        self.toggled.connect(self._go)

    def sizeHint(self):
        return QSize(42, 24)

    def _step(self, v):
        self.pos_ = v
        self.update()

    def _go(self, on):
        self.anim.stop()
        self.anim.setStartValue(self.pos_)
        self.anim.setEndValue(float(on))
        self.anim.start()

    def paintEvent(self, _):
        s = self.ctl.settings
        t = theme.tokens(s.theme)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        r = QRectF(1, 2, 40, 20)
        on = self.isChecked()
        p.setPen(QPen(QColor(s.accent if on or self.hasFocus() else t["muted"]), 1.4))
        p.setBrush(QColor(s.accent) if on else QColor(t["field"]))
        p.drawRoundedRect(r, 10, 10)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(theme.on_accent(s.accent) if on else t["muted"]))
        p.drawEllipse(QPointF(11 + 20 * self.pos_, 12), 6, 6)


class Combo(QComboBox):
    def paintEvent(self, e):
        super().paintEvent(e)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(QPen(self.palette().text().color(), 1.5, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        c = QPointF(self.width() - 15, self.height() / 2)
        p.drawPolyline([c + QPointF(-4, -2), c + QPointF(0, 2), c + QPointF(4, -2)])


class Swatch(QAbstractButton):
    def __init__(self, ctl, color):
        super().__init__(checkable=True, checked=ctl.settings.accent == color)
        self.ctl, self.color = ctl, color
        self.setAutoExclusive(True)
        self.setCursor(Qt.PointingHandCursor)
        self.setAccessibleName(color)

    def sizeHint(self):
        return QSize(28, 28)

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(self.color))
        p.drawEllipse(QRectF(5, 5, 18, 18))
        if self.isChecked() or self.hasFocus():
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(self.color), 2))
            p.drawEllipse(QRectF(1.5, 1.5, 25, 25))


def label(text, name="", wrap=True):
    w = QLabel(text)
    w.setObjectName(name)
    w.setWordWrap(wrap)
    return w


class Page(QScrollArea):
    def __init__(self, title):
        super().__init__()
        self.setWidgetResizable(True)
        self.setFrameShape(QFrame.NoFrame)
        inner = QWidget()
        inner.setObjectName("page")
        self.box = QVBoxLayout(inner)
        self.box.setContentsMargins(28, 24, 28, 24)
        self.box.setSpacing(12)
        self.box.addWidget(label(title, "title"))
        self.setWidget(inner)
        self.viewport().setAutoFillBackground(False)

    def card(self):
        f = QFrame()
        f.setObjectName("card")
        box = QVBoxLayout(f)
        box.setContentsMargins(16, 6, 16, 6)
        box.setSpacing(0)
        self.box.addWidget(f)
        return box


def row(card, title, hint, *widgets):
    if card.count():
        sep = QFrame()
        sep.setObjectName("sep")
        sep.setFixedHeight(1)
        card.addWidget(sep)
    w = QWidget()
    h = QHBoxLayout(w)
    h.setContentsMargins(0, 10, 0, 10)
    h.setSpacing(8)
    texts = QVBoxLayout()
    texts.setSpacing(2)
    texts.addWidget(label(title))
    if hint:
        texts.addWidget(label(hint, "muted"))
    h.addLayout(texts, 1)
    for x in widgets:
        h.addWidget(x, 0, Qt.AlignVCenter)
    card.addWidget(w)
    return w


def button(text, slot, primary=False):
    b = QPushButton(text)
    b.setObjectName("primary" if primary else "")
    b.setSizePolicy(QSizePolicy.Maximum, QSizePolicy.Fixed)
    b.clicked.connect(lambda: slot())
    return b


def clear(layout):
    while layout.count():
        w = layout.takeAt(0).widget()
        if w:
            w.hide()
            w.deleteLater()


class SettingsWindow(QWidget):
    closed = Signal()

    def __init__(self, ctl):
        super().__init__()
        self.ctl = ctl
        self.setObjectName("window")
        self.setAttribute(Qt.WA_StyledBackground)
        self.setWindowTitle(f"{APP_NAME} – Réglages")
        self.setWindowIcon(theme.app_icon())
        self.resize(860, 640)
        self.setMinimumSize(700, 460)
        self.nav, self.stack = QListWidget(), QStackedWidget()
        self.nav.setObjectName("nav")
        side = QVBoxLayout()
        side.setContentsMargins(14, 20, 6, 14)
        brand = QHBoxLayout()
        logo = QLabel()
        logo.setPixmap(theme.logo_pixmap(26))
        brand.addWidget(logo)
        brand.addWidget(label(APP_NAME, "strong"), 1)
        brand.setContentsMargins(8, 0, 0, 12)
        side.addLayout(brand)
        side.addWidget(self.nav)
        left = QWidget()
        left.setLayout(side)
        left.setFixedWidth(196)
        main = QHBoxLayout(self)
        main.setContentsMargins(0, 0, 0, 0)
        main.setSpacing(0)
        main.addWidget(left)
        main.addWidget(self.stack, 1)
        for name, build in (("Zones", self._zones), ("Apparence", self._look),
                            ("Comportement", self._behaviour), ("Règles de rangement", self._rules),
                            ("Dispositions", self._layouts), ("À propos", self._about)):
            self.nav.addItem(name)
            page = Page(name)
            build(page)
            page.box.addStretch(1)
            self.stack.addWidget(page)
        self.nav.currentRowChanged.connect(self.stack.setCurrentIndex)
        self.nav.setCurrentRow(0)
        ctl.data_changed.connect(lambda: self.isVisible() and self.refresh())
        win32.set_dark_titlebar(int(self.winId()), ctl.settings.theme != "light")

    def refresh(self):
        self._fill_zones()
        self._fill_rules()
        self._fill_layouts()

    # --- briques
    def _switch(self, name, after=None):
        s = Switch(self.ctl, getattr(self.ctl.settings, name))

        def apply(v):
            setattr(self.ctl.settings, name, v)
            (after or self.ctl.settings_edited)()
        s.toggled.connect(apply)
        return s

    def _slider(self, name, lo, hi, step, unit):
        value = QLabel()
        value.setFixedWidth(46)
        value.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        s = QSlider(Qt.Horizontal)
        s.setRange(lo // step, hi // step)
        s.setFixedWidth(200)
        s.setValue(getattr(self.ctl.settings, name) // step)
        value.setText(f"{s.value() * step} {unit}")

        def apply(v):
            setattr(self.ctl.settings, name, v * step)
            value.setText(f"{v * step} {unit}")
            self.ctl.settings_edited()
        s.valueChanged.connect(apply)
        return s, value

    # --- pages
    def _zones(self, page):
        c = page.card()
        row(c, "Ranger mon Bureau", "Crée une zone par type d'élément. Aucun fichier n'est déplacé, "
            "et la disposition actuelle est conservée dans « Dispositions ».",
            button("Ranger", self._organize, True))
        row(c, "Tracer une zone", "Dessinez-la directement sur l'écran.",
            button("Tracer", self.ctl.draw_zone))
        row(c, "Afficher un dossier", "La zone montre en direct le contenu d'un dossier.",
            button("Choisir…", self.ctl.new_portal))
        self.zone_card = page.card()

    def _organize(self):
        self.ctl.organize()
        if not self.ctl.settings.hide_native and self.ctl.confirm(
                "Icônes de Windows", "Vos zones sont prêtes.\n\nMasquer les icônes d'origine du "
                "Bureau pour éviter les doublons ? Elles reviennent dès que vous quittez Parcelles.",
                "Masquer"):
            self.native_switch.setChecked(True)

    def _fill_zones(self):
        clear(self.zone_card)
        zones = self.ctl.store.zones
        if not zones:
            row(self.zone_card, "Aucune zone pour l'instant",
                "Rangez votre Bureau automatiquement ou tracez votre première zone.")
        for z in zones:
            for i, t in enumerate(z.tabs):
                n = len(t.items)
                hint = t.path if t.kind == "portal" else f"{n} élément{'s' if n > 1 else ''}"
                if t.catch_all:
                    hint += " – reçoit les éléments non classés"
                row(self.zone_card, t.title, hint,
                    button("Supprimer", lambda z=z, t=t: self.ctl.remove_tab(z, z.tabs.index(t))))

    def _look(self, page):
        c = page.card()
        theme_box = Combo()
        theme_box.addItem("Sombre", "dark")
        theme_box.addItem("Clair", "light")
        theme_box.setCurrentIndex(self.ctl.settings.theme == "light")

        def set_theme(_):
            self.ctl.settings.theme = theme_box.currentData()
            self.ctl.settings_edited()
        theme_box.currentIndexChanged.connect(set_theme)
        row(c, "Thème", "", theme_box)
        swatches = []
        for color in ACCENTS:
            s = Swatch(self.ctl, color)
            s.clicked.connect(lambda _=False, v=color: (setattr(self.ctl.settings, "accent", v),
                                                       self.ctl.settings_edited()))
            swatches.append(s)
        row(c, "Couleur générale", "", *swatches)
        c = page.card()
        row(c, "Opacité des zones", "", *self._slider("opacity", 0, 100, 1, "%"))
        row(c, "Flou d'arrière-plan", "Adoucit le fond d'écran derrière les zones.",
            self._switch("blur"))
        c = page.card()
        row(c, "Taille des icônes", "", *self._slider("icon_size", 24, 96, 8, "px"))
        row(c, "Afficher les noms", "", self._switch("show_labels"))
        row(c, "Animations", "", self._switch("animations"))

    def _behaviour(self, page):
        c = page.card()
        self.native_switch = self._switch(
            "hide_native", lambda: self.ctl.set_hide_native(self.ctl.settings.hide_native))
        row(c, "Masquer les icônes de Windows", "Tout le Bureau s'affiche alors dans vos zones. "
            "Les icônes d'origine reviennent quand vous quittez Parcelles.", self.native_switch)
        row(c, "Double-clic sur le Bureau", "Masque ou réaffiche toutes les zones.",
            self._switch("dblclick_hide"))
        row(c, "Déplier au survol", "Une zone repliée s'ouvre quand la souris passe dessus.",
            self._switch("hover_expand"))
        row(c, "Aimanter les zones", "Aligne les bords pendant le déplacement.",
            self._switch("snap"))
        c = page.card()
        auto = Switch(self.ctl, win32.autostart_enabled())
        auto.toggled.connect(win32.set_autostart)
        row(c, "Lancer au démarrage de Windows", "", auto)
        c = page.card()
        for i, (keys, title) in enumerate(((HOTKEY_PEEK[0], "Zones au premier plan"),
                                           (HOTKEY_HIDE[0], "Masquer ou afficher les zones")), 1):
            busy = "Raccourci déjà utilisé par un autre logiciel." if i in self.ctl.refused else ""
            row(c, title, busy, label(keys, "muted", False))

    def _rules(self, page):
        page.box.addWidget(label("Les nouveaux éléments du Bureau rejoignent la zone de la première "
                                 "règle qui leur correspond.", "muted"))
        self.rule_card = page.card()
        c = page.card()
        self.rule_cat = Combo()
        self.rule_cat.addItems([x for x in organizer.CATEGORIES if x != "Autres"] + ["Motif"])
        self.rule_pattern = QLineEdit(placeholderText="*.pdf ; facture*")
        self.rule_pattern.setFixedWidth(150)
        self.rule_pattern.setVisible(False)
        self.rule_cat.currentTextChanged.connect(
            lambda v: self.rule_pattern.setVisible(v == "Motif"))
        self.rule_tab = Combo()
        self.rule_tab.setMinimumWidth(130)
        self.rule_add = button("Ajouter", self._add_rule, True)
        row(c, "Nouvelle règle", "Type d'élément, puis zone de destination.", self.rule_add)
        fields = QWidget()
        h = QHBoxLayout(fields)
        h.setContentsMargins(0, 0, 0, 12)
        h.addWidget(self.rule_cat, 1)
        h.addWidget(self.rule_pattern)
        h.addWidget(self.rule_tab, 1)
        c.addWidget(fields)
        row(c, "Appliquer aux éléments présents", "Range à nouveau tout le Bureau selon les règles.",
            button("Appliquer", self.ctl.apply_rules))

    def _add_rule(self):
        cat, pattern = self.rule_cat.currentText(), self.rule_pattern.text().strip()
        if cat == "Motif" and not pattern:
            self.rule_pattern.setFocus()
            return
        self.ctl.store.rules.append(Rule(cat, pattern if cat == "Motif" else "",
                                         self.rule_tab.currentData()))
        self.rule_pattern.clear()
        self.ctl.commit()

    def _fill_rules(self):
        tabs = organizer.static_tabs(self.ctl.store.zones)
        current = self.rule_tab.currentData()
        self.rule_tab.clear()
        for t in tabs.values():
            self.rule_tab.addItem(t.title, t.id)
        self.rule_tab.setCurrentIndex(max(0, self.rule_tab.findData(current)))
        self.rule_add.setEnabled(bool(tabs))
        clear(self.rule_card)
        rules = self.ctl.store.rules
        if not rules:
            row(self.rule_card, "Aucune règle", "Ajoutez-en une ci-dessous." if tabs
                else "Créez d'abord une zone.")
        for r in rules:
            target = tabs[r.tab_id].title if r.tab_id in tabs else "zone supprimée"
            what = r.pattern if r.category == "Motif" else r.category
            up = button("Monter", lambda r=r: self._raise_rule(r))
            up.setEnabled(r is not rules[0])
            row(self.rule_card, what, f"Vers « {target} »", up,
                button("Supprimer", lambda r=r: self._drop_rule(r)))

    def _index(self, rule):
        return next(i for i, r in enumerate(self.ctl.store.rules) if r is rule)

    def _raise_rule(self, rule):
        i, rules = self._index(rule), self.ctl.store.rules
        rules[i - 1], rules[i] = rules[i], rules[i - 1]
        self.ctl.commit()

    def _drop_rule(self, rule):
        self.ctl.store.rules.pop(self._index(rule))
        self.ctl.commit()

    def _layouts(self, page):
        c = page.card()
        row(c, "Enregistrer la disposition actuelle", "Zones, onglets, contenus et règles.",
            button("Enregistrer…", self._save_layout, True))
        self.layout_card = page.card()

    def _save_layout(self):
        name = self.ctl.ask("Enregistrer la disposition", "Nom", "Ma disposition")
        if name:
            self.ctl.store.take_snapshot(name)
            self.ctl.commit()

    def _fill_layouts(self):
        clear(self.layout_card)
        snaps = self.ctl.store.snapshots
        if not snaps:
            row(self.layout_card, "Aucune disposition enregistrée", "")
        for s in snaps:
            n = len(s["zones"])
            kind = " – automatique" if s.get("auto") else ""
            row(self.layout_card, s["name"], f"{s['date']} – {n} zone{'s' if n > 1 else ''}{kind}",
                button("Restaurer", lambda s=s: self.ctl.restore(s)),
                button("Supprimer", lambda s=s: self._drop_layout(s)))

    def _drop_layout(self, snap):
        if self.ctl.confirm("Supprimer", f"Supprimer la disposition « {snap['name']} » ?", "Supprimer"):
            self.ctl.store.snapshots = [s for s in self.ctl.store.snapshots if s is not snap]
            self.ctl.commit()

    def _about(self, page):
        c = page.card()
        logo = QLabel()
        logo.setPixmap(theme.logo_pixmap(56))
        row(c, f"{APP_NAME} {VERSION}", f"Version du {BUILD_DATE}", logo)
        row(c, "Vos fichiers restent à leur place", "Une zone classique ne fait que référencer les "
            "éléments. Seul un dépôt dans une zone « dossier » les déplace ou les copie réellement.")
        row(c, "Quitter Parcelles", "Les icônes de Windows sont rétablies.",
            button("Quitter", self._quit))

    def _quit(self):
        from PySide6.QtWidgets import QApplication
        QApplication.quit()
