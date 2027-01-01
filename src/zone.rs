//! Fenêtre d'une zone : en-tête à onglets, éléments, repli, déplacement, redimensionnement.
use crate::app::{dispatch, App};
use crate::config::{Settings, Tab, Zone};
use crate::geometry::{fit, rect, snap_move, snap_resize, Edges, Rect};
use crate::gfx::*;
use crate::lang::tr;
use crate::organizer::{display_name, extension, is_virtual, norm, parent};
use crate::{dnd, win};
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::Ole::RevokeDragDrop;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const HEADER: f32 = 36.0;
const EDGE: f32 = 7.0;
const MIN_W: f32 = 180.0;
const MIN_H: f32 = 120.0;
const ANIM_MS: f32 = 170.0;

const T_ANIM: usize = 1;
const T_TIP: usize = 2;
const T_EXPAND: usize = 3;
const T_LEAVE: usize = 4;
pub const T_TAB: usize = 5;
/// Côté d'une icône en vue liste.
const LIST_ICON: f32 = 20.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub mtime: u64,
    pub size: u64,
}

pub fn entry(path: &str) -> Entry {
    let mut e = Entry { path: path.into(), name: display_name(path), is_dir: false, mtime: 0, size: 0 };
    if !is_virtual(path) && !path.starts_with("\\\\") {
        if let Ok(m) = std::fs::metadata(path) {
            (e.is_dir, e.mtime, e.size) = (m.is_dir(), m.last_write_time(), m.len());
        }
    }
    e
}

pub fn sort_entries(v: &mut [Entry], by: &str) {
    match by {
        "name" => v.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase())),
        "type" => v.sort_by_key(|e| (!e.is_dir, extension(&e.path), e.name.to_lowercase())),
        "date" => v.sort_by_key(|e| std::cmp::Reverse(e.mtime)),
        "size" => v.sort_by_key(|e| std::cmp::Reverse(e.size)),
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Tab(usize),
    Back,
    Fold,
    Menu,
}

enum Press {
    None,
    Header(Option<Key>, (i32, i32)),
    Move((i32, i32), Rect),
    Size((i32, i32), Rect, Edges),
    Item(usize, (i32, i32), bool),
    Rubber((f32, f32), (f32, f32), Vec<bool>),
    Scroll(f32, f32),
}

pub struct ZoneWin {
    pub hwnd: HWND,
    pub id: String,
    /// Sous-dossier affiché, par onglet « dossier ».
    pub nav: HashMap<String, String>,
    pub entries: Vec<Entry>,
    pub sel: Vec<bool>,
    pub drop_row: Option<usize>,
    pub dirty: bool,
    pub expanded: bool,
    pos: (i32, i32),
    w: f32,
    h: f32,
    /// Hauteur réellement affichée (animation de repli comprise).
    shown_h: f32,
    scale: f32,
    scroll: f32,
    mouse: Option<(f32, f32)>,
    anchor: usize,
    press: Press,
    anim: Option<(f32, f32, Instant)>,
    pub surface: Option<Surface>,
}

struct Grid {
    view: Rc,
    cols: usize,
    cw: f32,
    ch: f32,
    total: f32,
    list: bool,
}

impl Grid {
    fn cell(&self, i: usize, scroll: f32) -> Rc {
        rc(self.view.x + (i % self.cols) as f32 * self.cw, self.view.y + (i / self.cols) as f32 * self.ch - scroll, self.cw, self.ch)
    }
    fn max_scroll(&self) -> f32 {
        (self.total - self.view.h).max(0.0)
    }
    fn bar(&self, scroll: f32) -> Option<Rc> {
        (self.max_scroll() > 0.5).then(|| {
            let h = (self.view.h * self.view.h / self.total).max(28.0);
            rc(self.view.r() - 6.0, self.view.y + (self.view.h - h) * scroll / self.max_scroll(), 5.0, h)
        })
    }
}

impl ZoneWin {
    pub fn rect(&self) -> Rect {
        rect(self.pos.0, self.pos.1, self.px(self.w), self.px(self.shown_h))
    }
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }
    /// Taille réelle, en pixels, des icônes d'un onglet.
    pub fn icon_px(&self, t: &Tab, size: f32) -> i32 {
        self.px(if t.view == "list" { LIST_ICON } else { size })
    }
    pub fn folder<'a>(&'a self, z: &'a Zone) -> &'a str {
        self.nav.get(&z.tab().id).unwrap_or(&z.tab().path)
    }
    fn can_go_back(&self, z: &Zone) -> bool {
        z.tab().is_portal() && self.folder(z) != z.tab().path
    }
    fn title(&self, z: &Zone, i: usize) -> String {
        if i == z.active && self.can_go_back(z) { display_name(self.folder(z)) } else { z.tabs[i].title.clone() }
    }
    pub fn selected(&self) -> Vec<Entry> {
        self.entries.iter().zip(&self.sel).filter(|(_, s)| **s).map(|(e, _)| e.clone()).collect()
    }

    fn header(&self, z: &Zone, g: &Gfx, font: &'static str) -> Vec<(Key, Rc)> {
        let y = (HEADER - 26.0) / 2.0;
        let mut v = vec![(Key::Menu, rc(self.w - EDGE - 34.0, y, 26.0, 26.0)), (Key::Fold, rc(self.w - EDGE - 62.0, y, 26.0, 26.0))];
        let mut x = EDGE + 12.0;
        if self.can_go_back(z) {
            v.push((Key::Back, rc(EDGE + 6.0, y, 26.0, 26.0)));
            x = EDGE + 36.0;
        }
        let room = (v[1].1.x - 6.0 - x).max(20.0);
        let want: Vec<f32> = g.with_family(font, || (0..z.tabs.len()).map(|i| g.measure(&self.title(z, i), Font::Strong, 9999.0).0 + 20.0).collect());
        let k = (room / want.iter().sum::<f32>()).min(1.0);
        for (i, w) in want.into_iter().enumerate() {
            v.push((Key::Tab(i), rc(x - 4.0, 5.0, w * k, HEADER - 10.0)));
            x += w * k;
        }
        v
    }

    fn grid(&self, z: &Zone, s: &Settings) -> Grid {
        let view = rc(EDGE, HEADER, self.w - 2.0 * EDGE, (self.shown_h - HEADER - EDGE).max(0.0));
        let (icon, avail) = (s.icon_size as f32, (view.w - 2.0).max(1.0));
        let list = z.tab().view == "list";
        let (cols, cw, ch) = if list {
            (1, avail, 32.0)
        } else if s.show_labels {
            let c = (avail / (icon + 36.0)).floor().max(1.0);
            (c as usize, avail / c, icon + 18.0 + 2.0 * LINE)
        } else {
            ((avail / (icon + 20.0)).floor().max(1.0) as usize, icon + 20.0, icon + 20.0)
        };
        Grid { view, cols, cw, ch, total: self.entries.len().div_ceil(cols) as f32 * ch, list }
    }

    fn item_at(&self, g: &Grid, p: (f32, f32)) -> Option<usize> {
        g.view.has(p).then(|| (0..self.entries.len()).find(|i| g.cell(*i, self.scroll).has(p))).flatten()
    }

    fn row_at(&self, g: &Grid, p: (f32, f32)) -> usize {
        self.item_at(g, p).map_or(self.entries.len(), |i| {
            let c = g.cell(i, self.scroll);
            i + (if g.list { p.1 > c.cy() } else { p.0 > c.cx() }) as usize
        })
    }

    fn edges(&self, z: &Zone, p: (f32, f32)) -> Edges {
        if z.locked {
            return Edges::default();
        }
        Edges { left: p.0 < EDGE, right: p.0 >= self.w - EDGE,
                bottom: p.1 >= self.shown_h - EDGE && (!z.collapsed || self.expanded) }
    }

    pub fn set_entries(&mut self, mut v: Vec<Entry>, sort: &str) {
        sort_entries(&mut v, sort);
        if v != self.entries {
            let keep: Vec<String> = self.selected().into_iter().map(|e| e.path).collect();
            self.sel = v.iter().map(|e| keep.contains(&e.path)).collect();
            self.entries = v;
            self.dirty = true;
        }
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), id, ms, None); }
    }
    fn stop(&self, id: usize) {
        unsafe { let _ = KillTimer(Some(self.hwnd), id); }
    }
}

impl Drop for ZoneWin {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub fn create(id: &str) -> Option<ZoneWin> {
    unsafe {
        let class = w!("ParcellesZone");
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: win::instance(),
                                    lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("Parcelles – zone"),
                                   WS_POPUP, 0, 0, 1, 1, None, None, Some(win::instance()), None).ok()?;
        dnd::register(hwnd);
        Some(ZoneWin { hwnd, id: id.into(), nav: HashMap::new(), entries: vec![], sel: vec![], drop_row: None, dirty: true,
                       expanded: false, pos: (0, 0), w: 0.0, h: 0.0, shown_h: HEADER, scale: 1.0, scroll: 0.0, mouse: None,
                       anchor: 0, press: Press::None, anim: None, surface: None })
    }
}

impl App {
    pub fn index(&self, h: HWND) -> Option<usize> {
        self.zones.iter().position(|z| z.hwnd == h)
    }
    pub fn model(&self, i: usize) -> &Zone {
        self.store.zone(&self.zones[i].id).expect("zone sans modèle")
    }
    pub fn model_mut(&mut self, i: usize) -> &mut Zone {
        self.store.zone_mut(&self.zones[i].id).expect("zone sans modèle")
    }
    fn grid(&self, i: usize) -> Grid {
        self.zones[i].grid(self.model(i), &self.store.settings)
    }
    fn header_hit(&self, i: usize, p: (f32, f32)) -> Option<Key> {
        self.zones[i].header(self.model(i), &self.gfx, crate::skins::current(&self.store.settings).font).into_iter().find(|(_, r)| r.has(p)).map(|(k, _)| k)
    }

    fn tab_at(&self, i: usize, p: (f32, f32)) -> Option<usize> {
        match self.header_hit(i, p).filter(|_| p.1 < HEADER) { Some(Key::Tab(t)) => Some(t), _ => None }
    }

    pub fn place(&mut self, i: usize) {
        let z = self.model(i);
        let (r, scale) = win::to_physical(rect(z.x, z.y, z.w, z.h), &self.screens);
        let (r, collapsed) = (fit(r, &self.work_areas()), z.collapsed);
        let w = &mut self.zones[i];
        (w.pos, w.scale, w.w, w.h) = ((r.x, r.y), scale, r.w as f32 / scale, r.h as f32 / scale);
        w.anim = None;
        w.shown_h = if collapsed && !w.expanded { HEADER } else { w.h };
        w.dirty = true;
    }

    fn store_geometry(&mut self, i: usize) {
        let w = &self.zones[i];
        let ((x, y), ww, hh) = (win::to_logical(w.pos.0, w.pos.1, &self.screens), w.w.round() as i32, w.h.round() as i32);
        let z = self.model_mut(i);
        (z.x, z.y, z.w, z.h) = (x, y, ww, hh);
        self.save_soon();
    }

    fn animate(&mut self, i: usize, to: f32) {
        let on = self.store.settings.animations;
        let w = &mut self.zones[i];
        if on {
            w.anim = Some((w.shown_h, to, Instant::now()));
            w.timer(T_ANIM, 10);
        } else {
            w.shown_h = to;
        }
        w.dirty = true;
    }

    pub fn toggle_collapsed(&mut self, i: usize) {
        let z = self.model_mut(i);
        z.collapsed = !z.collapsed;
        let c = z.collapsed;
        self.zones[i].expanded = false;
        self.zones[i].stop(T_LEAVE);
        self.animate(i, if c { HEADER } else { self.zones[i].h });
        self.save_soon();
    }

    pub fn expand(&mut self, i: usize) {
        if self.model(i).collapsed && !self.zones[i].expanded {
            self.zones[i].expanded = true;
            self.zones[i].timer(T_LEAVE, 250);
            self.animate(i, self.zones[i].h);
        }
    }

    pub fn set_tab(&mut self, i: usize, t: usize) {
        if self.model(i).active != t {
            self.model_mut(i).active = t;
            self.zones[i].scroll = 0.0;
            self.zones[i].entries.clear();
            self.zones[i].sel.clear();
            self.refresh(i);
            self.watch_folders();
            self.save_soon();
        }
    }

    pub fn navigate(&mut self, i: usize, folder: String) {
        let id = self.model(i).tab().id.clone();
        let w = &mut self.zones[i];
        w.nav.insert(id, folder);
        w.scroll = 0.0;
        w.entries.clear();
        w.sel.clear();
        self.refresh(i);
        self.watch_folders();
    }

    pub fn go_back(&mut self, i: usize) {
        let root = self.model(i).tab().path.clone();
        let up = parent(self.zones[i].folder(self.model(i))).to_string();
        self.navigate(i, if norm(&up).len() > norm(&root).len() { up } else { root });
    }

    // ------------------------------------------------------------ dessin
    pub fn paint_zone(&mut self, i: usize) {
        let App { store, zones, gfx, icons, .. } = self;
        let (w, s) = (&mut zones[i], &store.settings);
        w.dirty = false;
        let Some(z) = store.zones.iter().find(|z| z.id == w.id) else { return };
        let r = w.rect();
        if w.surface.as_ref().is_none_or(|f| f.w != r.w || f.h != r.h) {
            w.surface = Surface::new(r.w, r.h).ok();
        }
        let grid = w.grid(z, s);
        w.scroll = w.scroll.clamp(0.0, grid.max_scroll());
        let (w, k) = (&*w, crate::skins::current(s));
        let Some(surface) = &w.surface else { return };
        let accent = if z.accent.is_empty() { &s.accent } else { &z.accent };
        let ink = |a: f32| col(if k.dark { "#FFFFFF" } else { "#000000" }, a / 255.0);
        let bar_ink = |a: f32| col(k.title, a / 255.0);
        let round = k.radius.min(7.0);
        let _ = gfx.paint(surface, w.scale, |g| g.with_family(k.font, || {
            let all = rc(0.0, 0.0, w.w, w.shown_h);
            crate::skins::frame(g, &k, all, HEADER, s.opacity as f32 / 100.0);
            let over = w.mouse.and_then(|m| w.header(z, g, k.font).into_iter().find(|(_, r)| r.has(m)).map(|k| k.0));
            for (key, r) in w.header(z, g, k.font) {
                if let Key::Tab(n) = key {
                    let (current, several) = (n == z.active, z.tabs.len() > 1);
                    if k.head == crate::skins::Head::Stripes {
                        g.fill(r, 0.0, col(k.bar.0, 1.0));
                    }
                    if several && (current || over == Some(key)) {
                        g.fill(r, round, bar_ink(if current { 30.0 } else { 16.0 }));
                    }
                    let x = r.x + if several { 9.0 } else { 4.0 };
                    g.text(&w.title(z, n), rc(x, r.y, r.r() - 4.0 - x, r.h), Font::Strong,
                           col(k.title, if current { 1.0 } else { 0.72 }), Align::Left);
                    if current {
                        g.polyline(&[(x + 1.0, r.b() - 1.5), (x + 15.0, r.b() - 1.5)],
                                   // Sur un bandeau coloré, l'accent pourrait se confondre avec le fond.
                                   col(if k.head == crate::skins::Head::Bare { accent } else { k.title }, 1.0), 2.0);
                    }
                    continue;
                }
                if key != Key::Back && w.mouse.is_none() && !(key == Key::Fold && z.collapsed) {
                    continue;
                }
                if k.head == crate::skins::Head::Stripes {
                    g.fill(r, 0.0, col(k.bar.0, 1.0));
                }
                if over == Some(key) {
                    g.fill(r, round, bar_ink(30.0));
                }
                let (x, y, c) = (r.cx(), r.cy(), col(k.title, 1.0));
                let line = |p: [(f32, f32); 3]| g.polyline(&p.map(|(a, b)| (x + a, y + b)), c, 1.6);
                match key {
                    Key::Menu => [-5.0, 0.0, 5.0].iter().for_each(|d| g.dot(x + d, y, 1.5, c)),
                    Key::Back => line([(2., -4.), (-2., 0.), (2., 4.)]),
                    _ if z.collapsed => line([(-4., -2.), (0., 2.), (4., -2.)]),
                    _ => line([(-4., 2.), (0., -2.), (4., 2.)]),
                }
            }
            if grid.view.h < 8.0 {
                return;
            }
            g.clip(grid.view, || {
                if w.entries.is_empty() {
                    let msg = if z.tab().is_portal() { tr("Dossier vide ou inaccessible") }
                              else { tr("Glissez ici des fichiers, des dossiers ou des raccourcis") };
                    let tw = grid.view.w - 32.0;
                    let h = g.measure(msg, Font::Body, tw).1;
                    g.paragraph(msg, rc(grid.view.x + 16.0, grid.view.cy() - h / 2.0, tw, h), Font::Body, k.muted(), Align::Center);
                }
                let hover = w.mouse.filter(|_| matches!(w.press, Press::None)).and_then(|m| w.item_at(&grid, m));
                let icon = if grid.list { LIST_ICON } else { s.icon_size as f32 };
                for (n, e) in w.entries.iter().enumerate() {
                    let cell = grid.cell(n, w.scroll);
                    if cell.b() < grid.view.y || cell.y > grid.view.b() {
                        continue;
                    }
                    let r = cell.inset(2.0);
                    if w.sel[n] {
                        g.fill(r, round, col(accent, 90.0 / 255.0));
                    } else if hover == Some(n) {
                        g.fill(r, round, ink(26.0));
                    }
                    let b = if grid.list { rc(r.x + 6.0, r.cy() - icon / 2.0, icon, icon) }
                            else { rc(r.cx() - icon / 2.0, if s.show_labels { r.y + 6.0 } else { r.cy() - icon / 2.0 }, icon, icon) };
                    match icons.get((e.path.clone(), e.mtime, w.px(icon))) {
                        Some(bmp) => g.image(&bmp, b),
                        None => g.fill(b.inset(4.0), 6.0, ink(22.0)),
                    }
                    if grid.list {
                        let x = b.r() + 10.0;
                        let tr = rc(x, r.y, r.r() - 6.0 - x, r.h);
                        if k.dark {
                            g.text(&e.name, rc(tr.x, tr.y + 1.0, tr.w, tr.h), Font::Body, col("#000000", 0.6), Align::Left);
                        }
                        g.text(&e.name, tr, Font::Body, col(k.text, 1.0), Align::Left);
                    } else if s.show_labels {
                        g.caption(&e.name, rc(r.x + 3.0, b.b() + 4.0, r.w - 6.0, 0.0), col(k.text, 1.0), k.dark);
                    }
                }
                if let (Some(row), false) = (w.drop_row, w.entries.is_empty()) {
                    let last = row >= w.entries.len();
                    let c = grid.cell(row.min(w.entries.len() - 1), w.scroll);
                    let bar = if grid.list { rc(c.x, if last { c.b() - 3.0 } else { c.y - 1.0 }, c.w, 3.0) }
                              else { rc(if last { c.r() - 3.0 } else { c.x }, c.y + 6.0, 3.0, c.h - 12.0) };
                    g.fill(bar, 1.5, col(accent, 1.0));
                }
                if let Press::Rubber(a, b, _) = &w.press {
                    let r = band(*a, *b, w.scroll);
                    g.fill(r, 3.0, col(accent, 0.2));
                    g.stroke(r, 3.0, col(accent, 0.8), 1.0);
                }
                if let (Some(b), true) = (grid.bar(w.scroll), w.mouse.is_some()) {
                    g.fill(b, 2.5, ink(90.0));
                }
            });
        }));
        unsafe {
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(w.hwnd, None, Some(&POINT { x: r.x, y: r.y }), Some(&SIZE { cx: r.w, cy: r.h }),
                                        Some(surface.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    // ------------------------------------------------------------ souris
    fn select(&mut self, i: usize, f: impl Fn(usize, bool) -> bool) {
        let w = &mut self.zones[i];
        w.sel.iter_mut().enumerate().for_each(|(n, s)| *s = f(n, *s));
        w.dirty = true;
        if w.sel.contains(&true) {
            for (_, o) in self.zones.iter_mut().enumerate().filter(|(n, _)| *n != i) {
                if o.sel.contains(&true) {
                    o.sel.fill(false);
                    o.dirty = true;
                }
            }
        }
    }

    pub fn zone_down(&mut self, i: usize, c: (i32, i32)) {
        self.hide_tip();
        let w = &self.zones[i];
        let (p, at) = ((c.0 as f32 / w.scale, c.1 as f32 / w.scale), (w.pos.0 + c.0, w.pos.1 + c.1));
        let edges = w.edges(self.model(i), p);
        let grid = self.grid(i);
        let press = if edges.any() {
            Press::Size(at, w.rect(), edges)
        } else if p.1 < HEADER {
            Press::Header(self.header_hit(i, p), at)
        } else if let Some(b) = grid.bar(w.scroll).filter(|b| p.0 >= b.x - 3.0) {
            Press::Scroll(p.1, if p.1 >= b.y && p.1 < b.b() { w.scroll } else { (p.1 - grid.view.y) / grid.view.h * grid.max_scroll() })
        } else {
            let (ctrl, shift) = (win::key_down(VK_CONTROL), win::key_down(VK_SHIFT));
            match w.item_at(&grid, p) {
                Some(n) => {
                    let (was, anchor) = (w.sel[n], w.anchor.min(w.entries.len() - 1));
                    if shift {
                        self.select(i, |k, s| (ctrl && s) || (anchor.min(n)..=anchor.max(n)).contains(&k));
                    } else {
                        self.zones[i].anchor = n;
                        if ctrl {
                            self.select(i, |k, s| if k == n { !s } else { s });
                        } else if !was {
                            self.select(i, |k, _| k == n);
                        }
                    }
                    Press::Item(n, at, was && !ctrl && !shift)
                }
                None => {
                    if !ctrl {
                        self.select(i, |_, _| false);
                    }
                    let q = (p.0, p.1 + self.zones[i].scroll);
                    Press::Rubber(q, q, self.zones[i].sel.clone())
                }
            }
        };
        self.zones[i].press = press;
        unsafe { SetCapture(self.zones[i].hwnd); }
    }

    pub fn zone_move(&mut self, i: usize, c: (i32, i32)) {
        let grid = self.grid(i);
        let (others, areas, snap) = (self.other_rects(i), self.work_areas(), self.store.settings.snap);
        let k = self.zones[i].scale;
        let tab = self.tab_at(i, (c.0 as f32 / k, c.1 as f32 / k));
        let tab_changed = tab != self.zones[i].mouse.and_then(|m| self.tab_at(i, m));
        let z = self.model(i);
        let (locked, collapsed) = (z.locked, z.collapsed);
        let w = &mut self.zones[i];
        let (p, at) = ((c.0 as f32 / w.scale, c.1 as f32 / w.scale), (w.pos.0 + c.0, w.pos.1 + c.1));
        let entered = w.mouse.is_none();
        let old = w.mouse.and_then(|m| w.item_at(&grid, m));
        w.mouse = Some(p);
        w.dirty = true;
        let far = |a: (i32, i32)| (a.0 - at.0).abs() + (a.1 - at.1).abs() >= 8;
        match &mut w.press {
            Press::Header(_, a) if !locked && far(*a) => {
                let a = *a;
                w.anim = None;
                w.press = Press::Move(a, w.rect());
            }
            Press::Item(_, a, _) if far(*a) => {
                w.press = Press::None;
                let (h, paths) = (w.hwnd, w.selected().into_iter().map(|e| e.path).collect::<Vec<_>>());
                unsafe { let _ = ReleaseCapture(); }
                if !paths.is_empty() {
                    self.defer(move || dnd::start(h, paths));
                }
                return;
            }
            Press::Rubber(a, b, keep) => {
                *b = (p.0, p.1 + w.scroll);
                let r = band(*a, *b, 0.0);
                for n in 0..w.entries.len() {
                    let c = grid.cell(n, 0.0).inset(6.0);
                    w.sel[n] = keep.get(n) == Some(&true) || (c.x < r.r() && r.x < c.r() && c.y < r.b() && r.y < c.b());
                }
            }
            Press::Scroll(from, start) => {
                let bar = grid.bar(0.0).map_or(0.0, |b| b.h);
                w.scroll = (*start + (p.1 - *from) * grid.max_scroll() / (grid.view.h - bar).max(1.0)).clamp(0.0, grid.max_scroll());
            }
            Press::None => {
                let (hwnd, new) = (w.hwnd, w.item_at(&grid, p));
                if entered {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                    if collapsed && self.store.settings.hover_expand {
                        w.timer(T_EXPAND, 220);
                    }
                }
                if tab_changed && self.store.settings.hover_tabs {
                    if tab.is_some() { w.timer(T_TAB, self.store.settings.hover_delay as u32) } else { w.stop(T_TAB) }
                }
                if new != old || entered {
                    if new.is_some() { w.timer(T_TIP, 700) } else { w.stop(T_TIP) }
                    self.hide_tip();
                }
                return;
            }
            _ => {}
        }
        let w = &mut self.zones[i];
        match w.press {
            Press::Move(a, s) => {
                let mut r = rect(s.x + at.0 - a.0, s.y + at.1 - a.1, s.w, s.h);
                if snap {
                    r = snap_move(r, &others, &areas, w.scale);
                }
                w.pos = (r.x, r.y);
            }
            Press::Size(a, s, e) => {
                let (dx, dy) = (at.0 - a.0, at.1 - a.1);
                let mut r = s;
                if e.left {
                    (r.x, r.w) = (s.x + dx, s.w - dx);
                }
                if e.right {
                    r.w += dx;
                }
                if e.bottom {
                    r.h += dy;
                }
                if snap {
                    r = snap_resize(r, e, &others, &areas, w.scale);
                }
                let min = w.px(MIN_W);
                if r.w < min {
                    r.x = if e.left { s.right() - min } else { r.x };
                    r.w = min;
                }
                w.pos = (r.x, r.y);
                w.w = r.w as f32 / w.scale;
                if e.bottom {
                    w.h = (r.h as f32 / w.scale).max(MIN_H);
                    w.shown_h = w.h;
                }
            }
            _ => {}
        }
    }

    pub fn zone_up(&mut self, i: usize, c: (i32, i32)) {
        unsafe { let _ = ReleaseCapture(); }
        let press = std::mem::replace(&mut self.zones[i].press, Press::None);
        self.zones[i].dirty = true;
        let at = (self.zones[i].pos.0 + c.0, self.zones[i].pos.1 + c.1);
        match press {
            Press::Move(..) => {
                self.store_geometry(i);
                self.place(i); // l'échelle change peut-être d'un écran à l'autre
            }
            Press::Size(..) => self.store_geometry(i),
            Press::Item(n, _, true) => self.select(i, |k, _| k == n),
            Press::Header(Some(k), _) => match k {
                Key::Tab(t) => self.set_tab(i, t),
                Key::Back => self.go_back(i),
                Key::Fold => self.toggle_collapsed(i),
                Key::Menu => {
                    let (id, t) = (self.zones[i].id.clone(), self.model(i).active);
                    self.defer(move || crate::app::zone_menu(&id, t, at));
                }
            },
            _ => {}
        }
    }

    pub fn zone_double(&mut self, i: usize, c: (i32, i32)) {
        let s = self.zones[i].scale;
        let p = (c.0 as f32 / s, c.1 as f32 / s);
        if p.1 < HEADER {
            match self.header_hit(i, p) {
                Some(Key::Menu | Key::Fold | Key::Back) => self.zone_down(i, c),
                _ => self.toggle_collapsed(i),
            }
        } else if let Some(n) = self.zones[i].item_at(&self.grid(i), p) {
            let e = self.zones[i].entries[n].clone();
            self.open_entry(i, e, None);
        }
    }

    pub fn zone_right(&mut self, i: usize, c: (i32, i32)) {
        self.hide_tip();
        let w = &self.zones[i];
        let (p, at) = ((c.0 as f32 / w.scale, c.1 as f32 / w.scale), (w.pos.0 + c.0, w.pos.1 + c.1));
        let id = w.id.clone();
        if p.1 >= HEADER {
            if let Some(n) = w.item_at(&self.grid(i), p) {
                if !w.sel[n] {
                    self.zones[i].anchor = n;
                    self.select(i, |k, _| k == n);
                }
                self.defer(move || crate::app::item_menu(&id, at));
                return;
            }
        }
        let t = match self.header_hit(i, p) { Some(Key::Tab(t)) => t, _ => self.model(i).active };
        self.defer(move || crate::app::zone_menu(&id, t, at));
    }

    fn zone_wheel(&mut self, i: usize, delta: i16) {
        self.hide_tip();
        let max = self.grid(i).max_scroll();
        let w = &mut self.zones[i];
        w.scroll = (w.scroll - delta as f32 / 120.0 * 72.0).clamp(0.0, max);
        w.dirty = true;
    }

    fn zone_leave(&mut self, i: usize) {
        self.hide_tip();
        let w = &mut self.zones[i];
        w.mouse = None;
        w.dirty = true;
        w.stop(T_EXPAND);
        w.stop(T_TIP);
        w.stop(T_TAB);
    }

    fn zone_timer(&mut self, i: usize, id: usize) {
        match id {
            T_ANIM => {
                let w = &mut self.zones[i];
                w.dirty = true;
                match w.anim {
                    Some((from, to, t0)) => {
                        let k = (t0.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).min(1.0);
                        w.shown_h = (from + (to - from) * (1.0 - (1.0 - k).powi(3))).round();
                        if k >= 1.0 {
                            w.anim = None;
                        }
                    }
                    None => w.stop(T_ANIM),
                }
            }
            T_EXPAND => {
                self.zones[i].stop(T_EXPAND);
                self.expand(i);
            }
            T_TAB => {
                let w = &self.zones[i];
                w.stop(T_TAB);
                // Un bouton enfoncé annonce un clic ou un déplacement de la zone.
                if self.modal == 0 && matches!(w.press, Press::None) {
                    if let Some(t) = w.mouse.and_then(|m| self.tab_at(i, m)) {
                        self.set_tab(i, t);
                    }
                }
            }
            T_LEAVE => {
                let (x, y) = win::cursor();
                let busy = self.modal > 0 || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
                let w = &mut self.zones[i];
                if !busy && !w.rect().contains(x, y) {
                    w.stop(T_LEAVE);
                    if std::mem::take(&mut w.expanded) {
                        self.animate(i, HEADER);
                    }
                }
            }
            _ => {
                let w = &self.zones[i];
                w.stop(T_TIP);
                if let Some(n) = w.mouse.and_then(|m| w.item_at(&self.grid(i), m)) {
                    let e = &w.entries[n];
                    let text = if is_virtual(&e.path) { e.name.clone() } else { e.path.clone() };
                    self.show_tip(&text);
                }
            }
        }
    }

    pub fn zone_drag_over(&mut self, i: usize, at: (i32, i32)) {
        let w = &self.zones[i];
        let p = ((at.0 - w.pos.0) as f32 / w.scale, (at.1 - w.pos.1) as f32 / w.scale);
        let row = if p.1 < HEADER {
            self.expand(i);
            if let Some(Key::Tab(t)) = self.header_hit(i, p) {
                self.set_tab(i, t);
            }
            self.zones[i].entries.len()
        } else {
            w.row_at(&self.grid(i), p)
        };
        if self.zones[i].drop_row != Some(row) {
            self.zones[i].drop_row = Some(row);
            self.zones[i].dirty = true;
        }
    }

    pub fn zone_drag_leave(&mut self, i: usize) {
        self.zones[i].drop_row = None;
        self.zones[i].dirty = true;
    }

    fn zone_cursor(&self, i: usize) -> windows::core::PCWSTR {
        let w = &self.zones[i];
        let (x, y) = win::cursor();
        let p = ((x - w.pos.0) as f32 / w.scale, (y - w.pos.1) as f32 / w.scale);
        let e = w.edges(self.model(i), p);
        match (e.left, e.right, e.bottom) {
            (true, _, true) => IDC_SIZENESW,
            (_, true, true) => IDC_SIZENWSE,
            (true, ..) | (_, true, _) => IDC_SIZEWE,
            (_, _, true) => IDC_SIZENS,
            _ => IDC_ARROW,
        }
    }
}

fn band(a: (f32, f32), b: (f32, f32), scroll: f32) -> Rc {
    rc(a.0.min(b.0), a.1.min(b.1) - scroll, (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let c = ((lp.0 as i16) as i32, ((lp.0 >> 16) as i16) as i32);
    let on = |f: &dyn Fn(&mut App, usize)| dispatch(|a| if let Some(i) = a.index(h) { f(a, i) });
    // Pendant un dialogue ou un menu, les zones ne réagissent pas aux clics.
    let free = |f: &dyn Fn(&mut App, usize)| dispatch(|a| if a.modal == 0 { if let Some(i) = a.index(h) { f(a, i) } });
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => free(&|a, i| a.zone_move(i, c)),
        WM_MOUSELEAVE => on(&|a, i| a.zone_leave(i)),
        WM_LBUTTONDOWN => free(&|a, i| a.zone_down(i, c)),
        WM_LBUTTONUP => on(&|a, i| a.zone_up(i, c)),
        WM_LBUTTONDBLCLK => free(&|a, i| a.zone_double(i, c)),
        WM_RBUTTONUP => free(&|a, i| a.zone_right(i, c)),
        WM_CAPTURECHANGED => on(&|a, i| if !matches!(a.zones[i].press, Press::None) { a.zones[i].press = Press::None; a.zones[i].dirty = true }),
        WM_MOUSEWHEEL => free(&|a, i| a.zone_wheel(i, (wp.0 >> 16) as i16)),
        WM_TIMER => on(&|a, i| a.zone_timer(i, wp.0)),
        WM_SETCURSOR => {
            let mut shape = IDC_ARROW;
            crate::app::with(|a| if let Some(i) = a.index(h) { shape = a.zone_cursor(i) });
            SetCursor(LoadCursorW(None, shape).ok());
            return LRESULT(1);
        }
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}
