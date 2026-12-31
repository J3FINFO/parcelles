"""Couleurs et feuille de style."""
from PySide6.QtCore import QPointF, Qt
from PySide6.QtGui import QColor, QIcon, QPainter, QPen, QPixmap, QPolygonF

DARK = dict(bg="#171A18", card="#1F2421", field="#2A302C", hover="#333A35", line="#363E38",
            text="#E9EDE7", muted="#99A49B", zone="#131714", zone_line="#FFFFFF")
LIGHT = dict(bg="#F1F3EE", card="#FFFFFF", field="#E8EBE4", hover="#DCE1D7", line="#D3D9CE",
             text="#1D231F", muted="#626D64", zone="#F7F9F4", zone_line="#000000")


def tokens(theme: str) -> dict:
    return LIGHT if theme == "light" else DARK


def alpha(color: str, a: int) -> QColor:
    c = QColor(color)
    c.setAlpha(a)
    return c


def on_accent(accent: str) -> str:
    return "#10140F" if QColor(accent).lightnessF() > 0.45 else "#FFFFFF"


def stylesheet(theme: str, accent: str) -> str:
    t = tokens(theme)
    return f"""
    * {{ font-family: "Segoe UI Variable Text", "Segoe UI"; font-size: 13px; }}
    QWidget#window, QDialog, QMessageBox, QInputDialog {{ background: {t['bg']}; color: {t['text']}; }}
    QLabel, QCheckBox {{ color: {t['text']}; background: transparent; }}
    QLabel#title {{ font-family: "Segoe UI Variable Display", "Segoe UI"; font-size: 24px; font-weight: 600; }}
    QLabel#muted {{ color: {t['muted']}; }}
    QLabel#strong {{ font-weight: 600; }}
    QFrame#card {{ background: {t['card']}; border: 1px solid {t['line']}; border-radius: 10px; }}
    QFrame#sep {{ background: {t['line']}; border: none; max-height: 1px; }}
    QScrollArea, QScrollArea > QWidget > QWidget#page {{ background: transparent; border: none; }}
    QListWidget#nav {{ background: transparent; border: none; outline: 0; color: {t['muted']}; }}
    QListWidget#nav::item {{ padding: 9px 12px; border-radius: 8px; margin: 1px 0; }}
    QListWidget#nav::item:hover {{ background: {t['field']}; }}
    QListWidget#nav::item:selected {{ background: {t['field']}; color: {t['text']}; }}
    QPushButton {{ background: {t['field']}; color: {t['text']}; border: 1px solid {t['line']};
                   border-radius: 7px; padding: 7px 14px; }}
    QPushButton:hover {{ background: {t['hover']}; }}
    QPushButton:focus {{ border-color: {accent}; }}
    QPushButton:disabled {{ color: {t['muted']}; }}
    QPushButton#primary {{ background: {accent}; color: {on_accent(accent)}; border-color: {accent}; font-weight: 600; }}
    QPushButton#primary:hover {{ background: {QColor(accent).lighter(112).name()}; }}
    QLineEdit, QComboBox {{ background: {t['field']}; color: {t['text']}; border: 1px solid {t['line']};
                 border-radius: 7px; padding: 6px 9px; selection-background-color: {accent};
                 selection-color: {on_accent(accent)}; }}
    QLineEdit:focus, QComboBox:focus {{ border-color: {accent}; }}
    QComboBox::drop-down {{ border: none; width: 24px; }}
    QComboBox::down-arrow {{ image: none; }}
    QComboBox QAbstractItemView {{ background: {t['card']}; color: {t['text']}; border: 1px solid {t['line']};
                 selection-background-color: {t['hover']}; selection-color: {t['text']}; outline: 0; }}
    QSlider::groove:horizontal {{ height: 4px; background: {t['line']}; border-radius: 2px; }}
    QSlider::sub-page:horizontal {{ background: {accent}; border-radius: 2px; }}
    QSlider::handle:horizontal {{ width: 16px; height: 16px; margin: -6px 0; border-radius: 8px; background: {accent}; }}
    QMenu {{ background: {t['card']}; color: {t['text']}; border: 1px solid {t['line']}; padding: 5px; }}
    QMenu::item {{ padding: 7px 26px 7px 14px; border-radius: 5px; }}
    QMenu::item:selected {{ background: {t['hover']}; }}
    QMenu::item:disabled {{ color: {t['muted']}; }}
    QMenu::separator {{ height: 1px; background: {t['line']}; margin: 5px 8px; }}
    QMenu::indicator {{ width: 8px; height: 8px; left: 5px; border-radius: 4px; }}
    QMenu::indicator:checked {{ background: {accent}; }}
    QToolTip {{ background: {t['card']}; color: {t['text']}; border: 1px solid {t['line']}; padding: 4px 6px; }}
    QScrollBar:vertical {{ background: transparent; width: 8px; margin: 1px; }}
    QScrollBar::handle:vertical {{ background: rgba(140,150,142,120); border-radius: 3px; min-height: 28px; }}
    QScrollBar::handle:vertical:hover {{ background: rgba(140,150,142,200); }}
    QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page {{
        background: transparent; border: none; height: 0; }}
    """


def draw_logo(p: QPainter, size: float, accent: str):
    """Logo : un terrain vu en plan, découpé par des chemins obliques."""
    p.setRenderHint(QPainter.Antialiasing)
    p.setPen(Qt.NoPen)
    s = size / 100
    plots = [([(8, 14), (44, 6), (50, 46), (12, 54)], accent),
             ([(54, 5), (92, 12), (90, 62), (62, 58)], "#E3A94B"),
             ([(13, 64), (51, 56), (56, 94), (16, 90)], "#4FB3A5"),
             ([(63, 69), (89, 73), (86, 92), (67, 94)], "#E2725B")]
    for pts, color in plots:
        p.setBrush(QColor(color))
        p.setPen(QPen(QColor(color), 5 * s, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        p.drawPolygon(QPolygonF([QPointF(x * s, y * s) for x, y in pts]))


def logo_pixmap(size: int, accent: str = "#8DBF67") -> QPixmap:
    pm = QPixmap(size, size)
    pm.fill(Qt.transparent)
    p = QPainter(pm)
    draw_logo(p, size, accent)
    p.end()
    return pm


def app_icon() -> QIcon:
    icon = QIcon()
    for s in (16, 20, 24, 32, 48, 64, 128, 256):
        icon.addPixmap(logo_pixmap(s))
    return icon
