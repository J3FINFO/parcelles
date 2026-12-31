"""Aimantation et recadrage des zones. Rectangles sous la forme (x, y, w, h)."""
from .constants import GAP, SNAP_DISTANCE


def _nearest(edges, targets):
    best = None
    for e in edges:
        for t in targets:
            d = t - e
            if abs(d) <= SNAP_DISTANCE and (best is None or abs(d) < abs(best)):
                best = d
    return best or 0


def _targets(rect, others, screens):
    """Lignes d'accroche : (débuts, fins) pour chaque axe."""
    x, y, w, h = rect
    x0, x1, y0, y1 = [], [], [], []
    for sx, sy, sw, sh in screens:
        x0.append(sx + GAP); x1.append(sx + sw - GAP)
        y0.append(sy + GAP); y1.append(sy + sh - GAP)
    near = SNAP_DISTANCE + GAP
    for ox, oy, ow, oh in others:
        if y < oy + oh + near and oy < y + h + near:
            x0 += [ox, ox + ow + GAP]; x1 += [ox + ow, ox - GAP]
        if x < ox + ow + near and ox < x + w + near:
            y0 += [oy, oy + oh + GAP]; y1 += [oy + oh, oy - GAP]
    return x0, x1, y0, y1


def snap_move(rect, others, screens):
    x, y, w, h = rect
    x0, x1, y0, y1 = _targets(rect, others, screens)
    dx = _nearest([x], x0 + [v - w for v in x1])
    dy = _nearest([y], y0 + [v - h for v in y1])
    return x + dx, y + dy, w, h


def snap_resize(rect, edges, others, screens):
    """edges : sous-ensemble de « l », « r », « b »."""
    x, y, w, h = rect
    x0, x1, _, y1 = _targets(rect, others, screens)
    if "l" in edges:
        d = _nearest([x], x0); x += d; w -= d
    if "r" in edges:
        w += _nearest([x + w], x1)
    if "b" in edges:
        h += _nearest([y + h], y1)
    return x, y, w, h


def fit(rect, screens):
    """Ramène dans l'écran le plus proche une zone qui n'y est plus."""
    x, y, w, h = rect

    def overlap(s):
        return (max(0, min(x + w, s[0] + s[2]) - max(x, s[0]))
                * max(0, min(y + h, s[1] + s[3]) - max(y, s[1])))
    if not screens:
        return rect
    s = max(screens, key=lambda s: (overlap(s), -abs(x - s[0]) - abs(y - s[1])))
    w, h = min(w, s[2]), min(h, s[3])
    return (max(s[0], min(x, s[0] + s[2] - w)), max(s[1], min(y, s[1] + s[3] - h)), w, h)
