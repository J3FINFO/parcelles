//! Aimantation et recadrage des zones, en pixels physiques.
pub const GAP: i32 = 10;
const SNAP: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

struct Lines {
    x0: Vec<i32>,
    x1: Vec<i32>,
    y0: Vec<i32>,
    y1: Vec<i32>,
}

/// Lignes d'accroche : débuts et fins possibles sur chaque axe.
fn lines(r: Rect, others: &[Rect], screens: &[Rect], s: f32) -> Lines {
    let gap = (GAP as f32 * s).round() as i32;
    let near = gap + (SNAP as f32 * s) as i32;
    let mut l = Lines { x0: vec![], x1: vec![], y0: vec![], y1: vec![] };
    for c in screens {
        l.x0.push(c.x + gap);
        l.x1.push(c.right() - gap);
        l.y0.push(c.y + gap);
        l.y1.push(c.bottom() - gap);
    }
    for o in others {
        if r.y < o.bottom() + near && o.y < r.bottom() + near {
            l.x0.extend([o.x, o.right() + gap]);
            l.x1.extend([o.right(), o.x - gap]);
        }
        if r.x < o.right() + near && o.x < r.right() + near {
            l.y0.extend([o.y, o.bottom() + gap]);
            l.y1.extend([o.bottom(), o.y - gap]);
        }
    }
    l
}

fn nearest(edge: i32, targets: impl Iterator<Item = i32>, s: f32) -> i32 {
    targets.map(|t| t - edge).filter(|d| d.abs() as f32 <= SNAP as f32 * s).min_by_key(|d| d.abs()).unwrap_or(0)
}

pub fn snap_move(r: Rect, others: &[Rect], screens: &[Rect], s: f32) -> Rect {
    let l = lines(r, others, screens, s);
    let dx = nearest(r.x, l.x0.into_iter().chain(l.x1.iter().map(|v| v - r.w)), s);
    let dy = nearest(r.y, l.y0.into_iter().chain(l.y1.iter().map(|v| v - r.h)), s);
    rect(r.x + dx, r.y + dy, r.w, r.h)
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub bottom: bool,
}

impl Edges {
    pub fn any(self) -> bool {
        self.left || self.right || self.bottom
    }
}

pub fn snap_resize(mut r: Rect, e: Edges, others: &[Rect], screens: &[Rect], s: f32) -> Rect {
    let l = lines(r, others, screens, s);
    if e.left {
        let d = nearest(r.x, l.x0.into_iter(), s);
        r.x += d;
        r.w -= d;
    }
    if e.right {
        r.w += nearest(r.right(), l.x1.into_iter(), s);
    }
    if e.bottom {
        r.h += nearest(r.bottom(), l.y1.into_iter(), s);
    }
    r
}

/// Ramène dans l'écran le plus proche une zone qui n'y est plus.
pub fn fit(r: Rect, screens: &[Rect]) -> Rect {
    let overlap = |s: &Rect| {
        (r.right().min(s.right()) - r.x.max(s.x)).max(0) as i64 * (r.bottom().min(s.bottom()) - r.y.max(s.y)).max(0) as i64
    };
    let Some(s) = screens.iter().max_by_key(|s| (overlap(s), -((r.x - s.x).abs() + (r.y - s.y).abs()))) else {
        return r;
    };
    let (w, h) = (r.w.min(s.w), r.h.min(s.h));
    rect(r.x.min(s.right() - w).max(s.x), r.y.min(s.bottom() - h).max(s.y), w, h)
}
