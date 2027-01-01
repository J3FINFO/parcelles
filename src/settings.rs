//! Fenêtre des réglages, en mode immédiat : chaque événement redessine la page et
//! récolte l'action du composant concerné. Tout changement s'applique aussitôt.
use crate::app::{self, dispatch, App, Preview, HOTKEYS};
use crate::config::{Rule, Settings, ACCENTS, APP_NAME, BUILD_DATE, MAX_HOVER_DELAY, VERSION};
use crate::dialogs::{ask, confirm};
use crate::gfx::*;
use crate::lang::{count, tr, trf, LANGUAGES};
use crate::menu::Menu;
use crate::organizer::{rule_categories, static_tabs, CATEGORIES, PATTERN};
use crate::skins::{self, Skin, FAMILIES, SKINS};
use crate::update::{self, State};
use crate::win;
use std::collections::HashMap;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const PAGES: [&str; 7] = ["Zones", "Apparence", "Skins", "Comportement", "Règles de rangement", "Dispositions", "À propos"];
const NAV_W: f32 = 196.0;

type Act = Box<dyn FnOnce(&mut App)>;

enum Widget {
    Button(String, bool, bool, Act),
    Switch(bool, Act),
    /// valeur, min, max, pas, unité
    Slider(i32, i32, i32, i32, &'static str, Box<dyn Fn(&mut App, i32)>),
    /// texte, largeur (0 = automatique), avec chevron
    Combo(String, f32, bool, Act),
    Swatches(String),
    Text(String),
    Logo,
}
use Widget::*;

struct Row {
    title: String,
    hint: String,
    widgets: Vec<Widget>,
}

enum Block {
    Note(&'static str),
    Card(Vec<Row>),
    Heading(&'static str),
    /// Vignettes cliquables, et nom du skin en service.
    Gallery(Vec<&'static Skin>, String),
}

fn row(title: &str, hint: &str, widgets: Vec<Widget>) -> Row {
    Row { title: title.into(), hint: hint.into(), widgets }
}
fn button(l: &str, f: impl FnOnce(&mut App) + 'static) -> Widget {
    Button(l.into(), false, true, Box::new(f))
}
fn primary(l: &str, f: impl FnOnce(&mut App) + 'static) -> Widget {
    Button(l.into(), true, true, Box::new(f))
}

pub struct SettingsWin {
    pub hwnd: HWND,
    pub surface: Option<Surface>,
    pub page: usize,
    scroll: f32,
    max_scroll: f32,
    mouse: (f32, f32),
    press: Option<u32>,
    focus: Option<u32>,
    stops: u32,
    knobs: HashMap<u32, f32>,
    pub rule_cat: String,
    rule_pattern: String,
    rule_tab: String,
    /// Rangement proposé, en attente de confirmation.
    pub preview: Option<Preview>,
}

impl Drop for SettingsWin {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ev {
    Paint,
    Move,
    Down,
    Up,
    Activate,
    Arrow(i32),
}

/// Contexte d'une passe de dessin.
struct Ui<'a> {
    g: &'a Gfx,
    t: &'static Theme,
    accent: &'a str,
    s: &'a mut SettingsWin,
    ev: Ev,
    clip: Rc,
    next: u32,
    acts: Vec<Act>,
    moving: bool,
    animate: bool,
}

struct Hit {
    id: u32,
    hover: bool,
    focus: bool,
    clicked: bool,
}

impl Ui<'_> {
    fn hit(&mut self, r: Rc) -> Hit {
        let id = self.next;
        self.next += 1;
        let hover = r.has(self.s.mouse) && self.clip.has(self.s.mouse);
        if self.ev == Ev::Down && hover {
            self.s.press = Some(id);
            self.s.focus = None;
        }
        let focus = self.s.focus == Some(id);
        // Garde l'élément atteint au clavier dans la partie visible.
        if focus && self.clip.x > 0.0 {
            if r.y < self.clip.y + 10.0 {
                self.s.scroll -= self.clip.y + 10.0 - r.y;
            } else if r.b() > self.clip.b() - 10.0 {
                self.s.scroll += r.b() - self.clip.b() + 10.0;
            }
        }
        let clicked = (self.ev == Ev::Up && hover && self.s.press == Some(id)) || (self.ev == Ev::Activate && focus);
        Hit { id, hover: hover && self.s.press.is_none_or(|p| p == id), focus, clicked }
    }

    fn width(&self, w: &Widget) -> f32 {
        match w {
            Button(l, p, ..) => self.g.measure(l, if *p { Font::Strong } else { Font::Body }, 9999.0).0 + 30.0,
            Switch(..) => 42.0,
            Slider(..) => 254.0,
            Combo(l, w, ..) => if *w > 0.0 { *w } else { (self.g.measure(l, Font::Body, 9999.0).0 + 44.0).clamp(96.0, 260.0) },
            Swatches(_) => 8.0 * 36.0 - 8.0,
            Text(l) => self.g.measure(l, Font::Body, 9999.0).0,
            Logo => 56.0,
        }
    }

    fn widget(&mut self, w: Widget, x: f32, cy: f32, width: f32) {
        let (g, t, accent) = (self.g, self.t, self.accent);
        match w {
            Button(l, primary, enabled, act) => {
                let r = rc(x, cy - 16.0, width, 32.0);
                let h = self.hit(r);
                g.button(r, &l, t, accent, primary, h.hover && enabled, h.focus, enabled);
                if h.clicked && enabled {
                    self.acts.push(act);
                }
            }
            Switch(on, act) => {
                let r = rc(x + 1.0, cy - 10.0, 40.0, 20.0);
                let h = self.hit(rc(x, cy - 14.0, 42.0, 28.0));
                let goal = on as i32 as f32;
                let k = self.s.knobs.entry(h.id).or_insert(goal);
                *k = if self.animate { *k + (goal - *k).clamp(-0.15, 0.15) } else { goal };
                self.moving |= *k != goal;
                let k = *k;
                g.fill(r, 10.0, col(if on { accent } else { t.field }, 1.0));
                g.stroke(r, 10.0, col(if h.focus { t.text } else if on { accent } else { t.muted }, 1.0), 1.4);
                g.dot(x + 11.0 + 20.0 * k, cy, 6.0, col(if on { on_accent(accent) } else { t.muted }, 1.0));
                if h.clicked {
                    self.acts.push(act);
                }
            }
            Slider(v, min, max, step, unit, set) => {
                let h = self.hit(rc(x, cy - 14.0, 200.0, 28.0));
                let k = (v - min) as f32 / (max - min) as f32;
                let kx = x + 8.0 + 184.0 * k;
                g.fill(rc(x, cy - 2.0, 200.0, 4.0), 2.0, col(t.line, 1.0));
                g.fill(rc(x, cy - 2.0, kx - x, 4.0), 2.0, col(accent, 1.0));
                g.dot(kx, cy, if h.hover { 9.0 } else { 8.0 }, col(accent, 1.0));
                if h.focus {
                    g.stroke(rc(kx - 11.0, cy - 11.0, 22.0, 22.0), 11.0, col(t.text, 1.0), 1.4);
                }
                g.text(&format!("{v} {unit}"), rc(x + 204.0, cy - 10.0, 50.0, 20.0), Font::Body, col(t.text, 1.0), Align::Right);
                let wanted = match self.ev {
                    Ev::Down | Ev::Move if self.s.press == Some(h.id) => {
                        let k = ((self.s.mouse.0 - x - 8.0) / 184.0).clamp(0.0, 1.0);
                        min + ((max - min) as f32 * k / step as f32).round() as i32 * step
                    }
                    Ev::Arrow(d) if h.focus => (v + d * step).clamp(min, max),
                    _ => v,
                };
                if wanted != v {
                    self.acts.push(Box::new(move |a| set(a, wanted)));
                }
            }
            Combo(l, _, chevron, act) => {
                let r = rc(x, cy - 16.0, width, 32.0);
                let h = self.hit(r);
                g.fill(r, 7.0, col(if h.hover { t.hover } else { t.field }, 1.0));
                g.stroke(r.inset(0.5), 7.0, col(if h.focus { accent } else { t.line }, 1.0), if h.focus { 1.6 } else { 1.0 });
                g.text(&l, rc(x + 11.0, r.y, width - if chevron { 36.0 } else { 22.0 }, r.h), Font::Body, col(t.text, 1.0), Align::Left);
                if chevron {
                    let c = r.r() - 15.0;
                    g.polyline(&[(c - 4.0, cy - 2.0), (c, cy + 2.0), (c + 4.0, cy - 2.0)], col(t.text, 1.0), 1.5);
                }
                if h.clicked {
                    self.acts.push(act);
                }
            }
            Swatches(current) => {
                for (i, (c, _)) in ACCENTS.iter().enumerate() {
                    let cx = x + 14.0 + i as f32 * 36.0;
                    let r = rc(cx - 14.0, cy - 14.0, 28.0, 28.0);
                    let h = self.hit(r);
                    g.dot(cx, cy, 9.0, col(c, 1.0));
                    if current == *c || h.focus || h.hover {
                        g.stroke(r.inset(1.5), 13.0, col(c, if current == *c || h.focus { 1.0 } else { 0.5 }), 2.0);
                    }
                    if h.clicked {
                        self.acts.push(Box::new(move |a| {
                            a.store.settings.accent = c.to_string();
                            a.restyle();
                        }));
                    }
                }
            }
            Text(l) => g.text(&l, rc(x, cy - 10.0, width + 2.0, 20.0), Font::Body, col(t.muted, 1.0), Align::Left),
            Logo => g.logo(x, cy - 28.0, 56.0),
        }
    }

    /// Dessine les vignettes en grille et renvoie le bas atteint.
    fn gallery(&mut self, x: f32, y: f32, w: f32, list: Vec<&'static Skin>, current: &str) -> f32 {
        const H: f32 = 112.0;
        let cols = (w / 190.0).floor().max(1.0);
        let cw = (w - 12.0 * (cols - 1.0)) / cols;
        let mut bottom = y;
        for (i, k) in list.into_iter().enumerate() {
            let (c, l) = (i % cols as usize, i / cols as usize);
            let r = rc(x + c as f32 * (cw + 12.0), y + l as f32 * (H + 12.0), cw, H);
            bottom = r.b();
            let h = self.hit(r);
            // Hors de la vue : inutile de dessiner.
            if r.b() > self.clip.y && r.y < self.clip.b() {
                skins::thumbnail(self.g, k, r);
                let on = k.name == current;
                if on || h.hover || h.focus {
                    self.g.stroke(r.inset(-2.0), 10.0, col(if on || h.focus { self.accent } else { self.t.muted }, 1.0), if on { 3.0 } else { 2.0 });
                }
            }
            if h.clicked {
                self.acts.push(Box::new(move |a| a.set_skin(k.name)));
            }
        }
        bottom
    }

    /// Dessine une carte et renvoie le bas atteint.
    fn card(&mut self, x: f32, y: f32, w: f32, rows: Vec<Row>) -> f32 {
        let inner = w - 32.0;
        let sized: Vec<(Row, Vec<f32>, f32, f32, f32)> = rows.into_iter().map(|r| {
            let ws: Vec<f32> = r.widgets.iter().map(|w| self.width(w)).collect();
            let right = ws.iter().sum::<f32>() + 8.0 * ws.len().saturating_sub(1) as f32;
            let tw = inner - right - if ws.is_empty() { 0.0 } else { 12.0 };
            let th = if r.title.is_empty() { 0.0 } else { self.g.measure(&r.title, Font::Body, tw).1 };
            let hh = if r.hint.is_empty() { 0.0 } else { self.g.measure(&r.hint, Font::Body, tw).1 + 2.0 };
            let wh = r.widgets.iter().map(|w| match w { Logo => 56.0, Text(_) => 18.0, Switch(..) => 24.0, _ => 32.0 }).fold(0.0, f32::max);
            (r, ws, th, hh, (th + hh).max(wh) + 22.0)
        }).collect();
        let total: f32 = sized.iter().map(|r| r.4).sum::<f32>() + 10.0;
        let frame = rc(x, y, w, total);
        self.g.fill(frame, 10.0, col(self.t.card, 1.0));
        self.g.stroke(frame.inset(0.5), 10.0, col(self.t.line, 1.0), 1.0);
        let mut ry = y + 5.0;
        for (i, (r, ws, th, hh, h)) in sized.into_iter().enumerate() {
            if i > 0 {
                self.g.fill(rc(x + 16.0, ry, inner, 1.0), 0.0, col(self.t.line, 1.0));
            }
            let right = ws.iter().sum::<f32>() + 8.0 * ws.len().saturating_sub(1) as f32;
            let tw = inner - right - if ws.is_empty() { 0.0 } else { 12.0 };
            let ty = ry + (h - th - hh) / 2.0;
            self.g.paragraph(&r.title, rc(x + 16.0, ty, tw, th), Font::Body, col(self.t.text, 1.0), Align::Left);
            self.g.paragraph(&r.hint, rc(x + 16.0, ty + th + 2.0, tw, hh), Font::Body, col(self.t.muted, 1.0), Align::Left);
            let mut wx = x + 16.0 + inner - right;
            for (wd, ww) in r.widgets.into_iter().zip(ws) {
                self.widget(wd, wx, ry + h / 2.0, ww);
                wx += ww + 8.0;
            }
            ry += h;
        }
        y + total
    }
}

/// Interrupteur lié à un réglage.
fn switch(s: &Settings, get: fn(&mut Settings) -> &mut bool, after: fn(&mut App)) -> Widget {
    let mut copy = s.clone();
    let on = *get(&mut copy);
    Switch(on, Box::new(move |a| {
        *get(&mut a.store.settings) = !on;
        after(a);
    }))
}

/// Ouvre un menu de choix sous le curseur, puis applique le résultat.
fn choose(a: &mut App, options: Vec<(String, String)>, current: String, set: fn(&mut App, String)) {
    a.defer(move || {
        let m = Menu::new();
        for (value, label) in options {
            m.radio(&label, value == current, move || dispatch(|a| {
                set(a, value);
                a.settings_dirty = true;
            }));
        }
        m.popup(win::cursor());
    });
}

/// Ce que « Ranger » va faire, élément par élément.
fn preview(p: &Preview) -> Vec<Block> {
    let mut v = vec![row(tr("Voici ce que Parcelles va faire"), tr("Rien n'est encore déplacé. Vos zones actuelles seront remplacées, sauf celles qui affichent un dossier. Vous pourrez annuler."), vec![
        button(tr("Annuler"), |a| a.show_page(0)),
        primary(tr("Ranger"), |a| { a.show_page(0); a.organize() }),
    ])];
    if p.files > 0 {
        v.push(row(&count(p.files, "{} fichier quitte le Bureau", "{} fichiers quittent le Bureau"), &trf("Vers {}", &p.files_dir), vec![]));
    }
    if p.shortcuts > 0 {
        v.push(row(&count(p.shortcuts, "{} raccourci quitte le Bureau", "{} raccourcis quittent le Bureau"), &trf("Vers {}", &p.reserve), vec![]));
    }
    if p.folders > 0 {
        v.push(row(&count(p.folders, "{} dossier reste sur le Bureau", "{} dossiers restent sur le Bureau"), "", vec![]));
    }
    let zone = |tabs: &Vec<(String, Vec<String>)>| Block::Card(tabs.iter().map(|(title, names)| row(title, &names.join(", "), vec![Text(names.len().to_string())])).collect());
    [Block::Card(v)].into_iter().chain(p.zones.iter().map(zone)).collect()
}

/// Version en service, nouvelle version éventuelle et recherche.
fn updates(a: &App) -> Vec<Row> {
    let s = &a.store.settings;
    let new = update::available(&s.latest);
    let status = match a.update {
        State::Checking => tr("Vérification en cours…"),
        State::Failed => tr("Vérification impossible. Réessayez plus tard."),
        State::Done if new.is_none() => tr("Parcelles est à jour."),
        _ => "",
    };
    let mut v = vec![];
    if let Some(n) = new {
        v.push(row(&trf("La version {} est disponible", &n), &trf("Vous utilisez la version {}.", VERSION), vec![primary(tr("Télécharger"), |a| a.defer(app::open_download))]));
    }
    v.push(row(tr("Mises à jour"), status, vec![button(tr("Vérifier maintenant"), App::check_update)]));
    v.push(row(tr("Vérifier automatiquement"), tr("Une fois par jour, Parcelles demande à GitHub le numéro de la dernière version. Rien n'est téléchargé ni installé sans vous."),
               vec![switch(s, |s| &mut s.check_updates, App::commit)]));
    v
}

fn pages(a: &mut App, s: &SettingsWin) -> Vec<Block> {
    let set = a.store.settings.clone();
    match s.page {
        0 if s.preview.is_some() => preview(s.preview.as_ref().unwrap()),
        0 => {
            let mut tabs = vec![];
            for t in a.store.zones.iter().flat_map(|z| &z.tabs) {
                let hint = if t.is_portal() { t.path.clone() }
                           else { count(t.items.len(), "{} élément", "{} éléments") + if t.catch_all { tr(" – reçoit les éléments non classés") } else { "" } };
                let id = t.id.clone();
                tabs.push(row(&t.title, &hint, vec![button(tr("Supprimer"), |a| a.defer(|| app::confirm_remove(id)))]));
            }
            if tabs.is_empty() {
                tabs.push(row(tr("Aucune zone pour l'instant"), tr("Rangez votre Bureau automatiquement ou tracez votre première zone."), vec![]));
            }
            let mut first = vec![
                row(tr("Ranger mon Bureau"), tr("Crée une zone par type d'élément, avec des onglets par usage, et y transfère les raccourcis ainsi que les fichiers, déplacés dans « Documents\\Parcelles ». Les dossiers restent sur le Bureau, sauf si vous les glissez vous-même dans une zone. La disposition actuelle est conservée dans « Dispositions »."),
                    vec![primary(tr("Ranger"), |a| {
                    let p = a.preview();
                    if let Some(s) = &mut a.settings { s.preview = p }
                    a.settings_dirty = true;
                })]),
                row(tr("Tracer une zone"), tr("Dessinez-la directement sur l'écran."), vec![button(tr("Tracer"), App::draw_zone)]),
                row(tr("Afficher un dossier"), tr("La zone montre en direct le contenu d'un dossier."), vec![button(tr("Choisir…"), |a| a.defer(|| app::new_portal(None)))]),
            ];
            if a.store.undo.is_some() {
                first.insert(1, row(tr("Annuler le dernier rangement"), tr("Les zones et les règles d'avant sont rétablies. Ce que le rangement a retiré du Bureau y revient."),
                                    vec![button(tr("Rétablir"), |a| a.defer(app::confirm_undo))]));
            }
            if static_tabs(&mut a.store.zones).any(|t| !t.items.is_empty()) {
                first.push(row(tr("Tout remettre sur le Bureau"), tr("Vide et supprime les zones, sauf celles qui affichent un dossier. À faire avant de désinstaller Parcelles."),
                               vec![button(tr("Tout remettre"), |a| a.defer(app::confirm_put_back))]));
            }
            vec![
                Block::Card(first),
                Block::Card(tabs),
            ]
        }
        1 => vec![
            Block::Card(vec![row(tr("Langue"), if tr("Langue") == "Language" { "" } else { "Language" }, vec![
                Combo(LANGUAGES.iter().find(|l| l.0 == set.language).map_or(tr("Automatique (langue de Windows)"), |l| l.1).into(), 0.0, true, Box::new(move |a| {
                    let v = [(String::new(), tr("Automatique (langue de Windows)").to_string())].into_iter()
                        .chain(LANGUAGES.iter().map(|l| (l.0.to_string(), l.1.to_string()))).collect();
                    choose(a, v, set.language, |a, v| a.set_language(&v))
                }))])]),
            Block::Card(vec![
                row(tr("Thème"), "", vec![Combo(if set.theme == "light" { tr("Clair") } else { tr("Sombre") }.into(), 0.0, true, Box::new(move |a| {
                    choose(a, vec![("dark".into(), tr("Sombre").into()), ("light".into(), tr("Clair").into())], set.theme, |a, v| {
                        a.store.settings.theme = v;
                        // Un skin a ses propres couleurs : choisir un thème revient à l'habillage d'origine.
                        a.store.settings.skin.clear();
                        a.restyle();
                    })
                }))]),
                row(tr("Couleur générale"), "", vec![Swatches(set.accent.clone())]),
            ]),
            Block::Card(vec![
                row(tr("Opacité des zones"), "", vec![Slider(set.opacity, 0, 100, 1, "%", Box::new(|a, v| { a.store.settings.opacity = v; a.restyle() }))]),
                row(tr("Flou d'arrière-plan"), tr("Adoucit le fond d'écran derrière les zones."), vec![switch(&a.store.settings, |s| &mut s.blur, App::restyle)]),
            ]),
            Block::Card(vec![
                row(tr("Taille des icônes"), "", vec![Slider(set.icon_size, 24, 96, 8, "px", Box::new(|a, v| { a.store.settings.icon_size = v; a.restyle() }))]),
                row(tr("Afficher les noms"), "", vec![switch(&a.store.settings, |s| &mut s.show_labels, App::restyle)]),
                row(tr("Animations"), "", vec![switch(&a.store.settings, |s| &mut s.animations, App::restyle)]),
            ]),
        ],
        2 => {
            let mut v = vec![
                Block::Note(tr("Cliquez sur un skin pour l'appliquer aussitôt à toutes les zones. L'opacité et la couleur restent réglables dans « Apparence ».")),
                Block::Card(vec![row(tr("Habillage d'origine"), tr("Sobre, il suit le thème sombre ou clair."), vec![
                    Button(if set.skin.is_empty() { tr("Actif") } else { tr("Rétablir") }.into(), false, !set.skin.is_empty(), Box::new(|a| a.set_skin("")))])]),
            ];
            for f in FAMILIES {
                v.push(Block::Heading(tr(f)));
                v.push(Block::Gallery(SKINS.iter().filter(|k| k.family == f).collect(), set.skin.clone()));
            }
            v
        }
        3 => {
            let auto = win::autostart_enabled();
            let keys = HOTKEYS.iter().zip(a.refused).map(|((k, title), refused)| {
                row(tr(title), if refused { tr("Raccourci déjà utilisé par un autre logiciel.") } else { "" }, vec![Text(k.to_string())])
            }).collect();
            vec![
                Block::Card(vec![
                    row(tr("Masquer les icônes de Windows"), tr("Tout le Bureau s'affiche alors dans vos zones. Les icônes d'origine reviennent quand vous quittez Parcelles."),
                        vec![Switch(set.hide_native, Box::new(move |a| a.set_hide_native(!set.hide_native)))]),
                    row(tr("Double-clic sur le Bureau"), tr("Masque ou réaffiche toutes les zones."), vec![switch(&a.store.settings, |s| &mut s.dblclick_hide, App::commit)]),
                    row(tr("Déplier au survol"), tr("Une zone repliée s'ouvre quand la souris passe dessus."), vec![switch(&a.store.settings, |s| &mut s.hover_expand, App::commit)]),
                    row(tr("Changer d'onglet au survol"), tr("Affiche un onglet quand la souris s'y arrête, sans cliquer."), vec![switch(&a.store.settings, |s| &mut s.hover_tabs, App::commit)]),
                    row(tr("Délai avant de changer d'onglet"), "", vec![Slider(set.hover_delay, 0, MAX_HOVER_DELAY, 50, "ms", Box::new(|a, v| { a.store.settings.hover_delay = v; a.commit() }))]),
                    row(tr("Aimanter les zones"), tr("Aligne les bords pendant le déplacement."), vec![switch(&a.store.settings, |s| &mut s.snap, App::commit)]),
                ]),
                Block::Card(vec![row(tr("Lancer au démarrage de Windows"), "", vec![Switch(auto, Box::new(move |_| win::set_autostart(!auto)))])]),
                Block::Card(keys),
            ]
        }
        4 => {
            let tabs: Vec<(String, String)> = static_tabs(&mut a.store.zones).map(|t| (t.id.clone(), t.title.clone())).collect();
            let name = |id: &str| tabs.iter().find(|t| t.0 == id).map(|t| t.1.clone());
            let mut rules: Vec<Row> = a.store.rules.iter().enumerate().map(|(i, r)| {
                let target = name(&r.tab_id).map_or(tr("Zone supprimée").into(), |n| trf("Vers « {} »", &n));
                row(if r.category == PATTERN { &r.pattern } else { tr(&r.category) }, &target, vec![
                    Button(tr("Monter").into(), false, i > 0, Box::new(move |a| { a.store.rules.swap(i - 1, i); a.commit() })),
                    button(tr("Supprimer"), move |a| { a.store.rules.remove(i); a.commit() }),
                ])
            }).collect();
            if rules.is_empty() {
                rules.push(row(tr("Aucune règle"), if tabs.is_empty() { tr("Créez d'abord une zone.") } else { tr("Ajoutez-en une ci-dessous.") }, vec![]));
            }
            let target = if name(&s.rule_tab).is_some() { s.rule_tab.clone() } else { tabs.first().map_or(String::new(), |t| t.0.clone()) };
            let (cat, pattern, is_pattern) = (s.rule_cat.clone(), s.rule_pattern.clone(), s.rule_cat == PATTERN);
            let new = Rule { category: cat.clone(), pattern: if is_pattern { pattern.clone() } else { String::new() }, tab_id: target.clone() };
            let mut fields = vec![Combo(if is_pattern { tr("Motif personnalisé").into() } else { tr(&cat).into() }, if is_pattern { 170.0 } else { 260.0 }, true, Box::new(move |a| {
                let v = rule_categories().into_iter().map(|c| (c.to_string(), tr(c).to_string())).chain([(PATTERN.into(), tr("Motif personnalisé").into())]).collect();
                choose(a, v, cat, |a, v| if let Some(s) = &mut a.settings { s.rule_cat = v });
            }))];
            if is_pattern {
                fields.push(Combo(if pattern.is_empty() { "*.pdf ; facture*".into() } else { pattern.clone() }, 160.0, false, Box::new(move |a| a.defer(move || {
                    if let Some(v) = ask(tr("Motif"), tr("Noms acceptés, séparés par des points-virgules (* et ? autorisés)"), if pattern.is_empty() { "*.pdf" } else { &pattern }) {
                        dispatch(|a| { if let Some(s) = &mut a.settings { s.rule_pattern = v } a.settings_dirty = true });
                    }
                }))));
            }
            let (options, current) = (tabs.clone(), target.clone());
            fields.push(Combo(name(&target).unwrap_or(tr("Aucune zone").into()), if is_pattern { 170.0 } else { 260.0 }, true, Box::new(move |a| {
                choose(a, options, current, |a, v| if let Some(s) = &mut a.settings { s.rule_tab = v });
            })));
            let ok = !tabs.is_empty() && !(is_pattern && new.pattern.is_empty());
            vec![
                Block::Note(tr("Les nouveaux éléments du Bureau rejoignent la zone de la première règle qui leur correspond.")),
                Block::Card(rules),
                Block::Card(vec![
                    row(tr("Nouvelle règle"), tr("Type d'élément, puis zone de destination."), vec![Button(tr("Ajouter").into(), ok, ok, Box::new(|a| {
                        a.store.rules.push(new);
                        if let Some(s) = &mut a.settings { s.rule_pattern.clear() }
                        a.commit();
                    }))]),
                    row("", "", fields),
                    row(tr("Appliquer aux éléments présents"), tr("Range à nouveau tout le Bureau selon les règles."), vec![button(tr("Appliquer"), |a| a.defer(app::confirm_rules))]),
                ]),
            ]
        }
        5 => {
            let mut list: Vec<Row> = a.store.snapshots.iter().enumerate().map(|(i, s)| {
                let name = s.name.clone();
                // Le nom des copies automatiques est une clé ; celui de l'utilisateur est à lui.
                row(if s.auto { tr(&s.name) } else { &s.name }, &format!("{} – {}{}", s.date, count(s.zones.len(), "{} zone", "{} zones"), if s.auto { tr(" – automatique") } else { "" }), vec![
                    button(tr("Restaurer"), move |a| a.restore(i)),
                    button(tr("Supprimer"), move |a| a.defer(move || if confirm(tr("Supprimer"), &trf("Supprimer la disposition « {} » ?", &name), tr("Supprimer")) {
                        dispatch(|a| {
                            if a.store.snapshots.get(i).is_some_and(|s| s.name == name) { a.store.snapshots.remove(i); }
                            a.commit();
                        });
                    })),
                ])
            }).collect();
            if list.is_empty() {
                list.push(row(tr("Aucune disposition enregistrée"), "", vec![]));
            }
            vec![
                Block::Card(vec![row(tr("Enregistrer la disposition actuelle"), tr("Zones, onglets, contenus et règles."), vec![primary(tr("Enregistrer…"), |a| a.defer(|| {
                    if let Some(n) = ask(tr("Enregistrer la disposition"), tr("Nom"), tr("Ma disposition")) {
                        dispatch(|a| { a.store.take_snapshot(&n, false); a.commit() });
                    }
                }))])]),
                Block::Card(list),
            ]
        }
        _ => vec![Block::Card([vec![
            row(&format!("{APP_NAME} {VERSION}"), &trf("Version du {}", BUILD_DATE), vec![Logo]),
        ], updates(a), vec![
            row(tr("Raccourcis et fichiers"), tr("Ce que vous placez dans une zone quitte le Bureau et y revient quand la zone est supprimée. Fichiers et dossiers sont gardés dans « Documents\\Parcelles ». Une règle ne déplace jamais un dossier."), vec![]),
            row(tr("Quitter Parcelles"), tr("Les icônes de Windows sont rétablies."), vec![button(tr("Quitter"), |_| app::quit())]),
        ]].into_iter().flatten().collect())],
    }
}

/// Titre de la fenêtre, dans la langue en cours.
pub fn set_title(h: HWND) {
    unsafe { let _ = SetWindowTextW(h, &HSTRING::from(format!("{APP_NAME} – {}", tr("Réglages")))); }
}

impl App {
    pub fn open_settings(&mut self) {
        if self.settings.is_none() {
            unsafe {
                let class = w!("ParcellesSettings");
                RegisterClassW(&WNDCLASSW { style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(proc), hInstance: win::instance(), lpszClassName: class,
                                            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                                            hIcon: LoadIconW(Some(win::instance()), PCWSTR(1 as _)).unwrap_or_default(), ..Default::default() });
                let s = self.screens.iter().find(|s| s.primary).copied().unwrap_or(win::Screen { full: Default::default(), work: Default::default(), scale: 1.0, primary: true });
                let (w, h) = ((876.0 * s.scale) as i32, (680.0 * s.scale) as i32);
                let Ok(hwnd) = CreateWindowExW(Default::default(), class, w!("Parcelles"), WS_OVERLAPPEDWINDOW,
                                               s.work.x + (s.work.w - w) / 2, s.work.y + (s.work.h - h) / 2, w, h.min(s.work.h), None, None, Some(win::instance()), None) else { return };
                set_title(hwnd);
                win::dark_titlebar(hwnd, self.store.settings.theme != "light");
                self.settings = Some(SettingsWin { hwnd, surface: None, page: 0, scroll: 0.0, max_scroll: 0.0, mouse: (-1.0, -1.0), press: None, focus: None,
                                                   stops: 0, knobs: HashMap::new(), rule_cat: CATEGORIES[0].0.into(), rule_pattern: String::new(), rule_tab: String::new(), preview: None });
            }
        }
        let h = self.settings.as_ref().unwrap().hwnd;
        self.settings_dirty = true;
        // Hors emprunt : l'activation envoie des messages à la fenêtre.
        self.defer(move || unsafe {
            if cfg!(test) {
                return;
            }
            let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(h);
        });
    }

    pub fn show_page(&mut self, page: usize) {
        if let Some(s) = &mut self.settings {
            (s.page, s.scroll) = (page, 0.0);
            s.preview = None;
            s.knobs.clear();
        }
        self.settings_dirty = true;
    }

    pub fn paint_settings(&mut self) {
        self.settings_event(Ev::Paint);
    }

    fn settings_event(&mut self, ev: Ev) {
        let Some(mut s) = self.settings.take() else { return };
        let blocks = pages(self, &s);
        let mut c = RECT::default();
        let scale = unsafe {
            let _ = GetClientRect(s.hwnd, &mut c);
            GetDpiForWindow(s.hwnd).max(96) as f32 / 96.0
        };
        if s.surface.as_ref().is_none_or(|f| f.w != c.right.max(1) || f.h != c.bottom.max(1)) {
            s.surface = Surface::new(c.right, c.bottom).ok();
        }
        let Some(surface) = s.surface.take() else { self.settings = Some(s); return };
        let (w, h) = (c.right as f32 / scale, c.bottom as f32 / scale);
        let accent = self.store.settings.accent.clone();
        let (animate, t) = (self.store.settings.animations, theme(&self.store.settings.theme));
        let (mut acts, mut moving, mut goto) = (vec![], false, None);
        let _ = self.gfx.paint(&surface, scale, |g| {
            g.fill(rc(0.0, 0.0, w, h), 0.0, col(t.bg, 1.0));
            let mut ui = Ui { g, t, accent: &accent, s: &mut s, ev, clip: rc(0.0, 0.0, w, h), next: 0, acts: vec![], moving: false, animate };
            g.logo(22.0, 20.0, 26.0);
            g.text(APP_NAME, rc(56.0, 22.0, 130.0, 22.0), Font::Strong, col(t.text, 1.0), Align::Left);
            for (i, p) in PAGES.iter().enumerate() {
                let r = rc(14.0, 64.0 + i as f32 * 38.0, NAV_W - 20.0, 35.0);
                let hit = ui.hit(r);
                if i == ui.s.page || hit.hover {
                    g.fill(r, 8.0, col(t.field, if i == ui.s.page { 1.0 } else { 0.6 }));
                }
                if hit.focus {
                    g.stroke(r.inset(0.5), 8.0, col(&accent, 1.0), 1.6);
                }
                g.text(tr(p), rc(r.x + 12.0, r.y, r.w - 20.0, r.h), Font::Body, col(if i == ui.s.page { t.text } else { t.muted }, 1.0), Align::Left);
                if hit.clicked {
                    goto = Some(i);
                }
            }
            ui.clip = rc(NAV_W, 0.0, w - NAV_W, h);
            g.clip(ui.clip, || {
                let (x, cw) = (NAV_W + 28.0, (w - NAV_W - 56.0).max(200.0));
                let top = 24.0 - ui.s.scroll;
                g.text(tr(PAGES[ui.s.page]), rc(x, top, cw, 34.0), Font::Title, col(t.text, 1.0), Align::Left);
                let mut y = top + 46.0;
                for b in blocks {
                    y = 12.0 + match b {
                        Block::Note(n) => {
                            g.paragraph(n, rc(x, y, cw, 0.0), Font::Body, col(t.muted, 1.0), Align::Left);
                            y + g.measure(n, Font::Body, cw).1
                        }
                        Block::Card(rows) => ui.card(x, y, cw, rows),
                        Block::Heading(n) => {
                            g.text(n, rc(x, y + 6.0, cw, 20.0), Font::Strong, col(t.text, 1.0), Align::Left);
                            y + 24.0
                        }
                        Block::Gallery(skins, current) => ui.gallery(x, y, cw, skins, &current),
                    };
                }
                let total = y - top + 24.0;
                ui.s.max_scroll = (total - h + 24.0).max(0.0);
                if ui.s.max_scroll > 0.0 {
                    let bh = (h * h / (total + 24.0)).max(30.0);
                    g.fill(rc(w - 8.0, (h - bh) * ui.s.scroll / ui.s.max_scroll, 5.0, bh), 2.5, col(t.muted, 0.5));
                }
            });
            ui.s.stops = ui.next;
            (acts, moving) = (std::mem::take(&mut ui.acts), ui.moving);
        });
        s.surface = Some(surface);
        let clamped = s.scroll.clamp(0.0, s.max_scroll);
        self.settings_dirty |= clamped != s.scroll;
        s.scroll = clamped;
        if ev == Ev::Up {
            s.press = None;
        }
        unsafe {
            if moving { SetTimer(Some(s.hwnd), 1, 15, None); } else { let _ = KillTimer(Some(s.hwnd), 1); }
            let _ = InvalidateRect(Some(s.hwnd), None, false);
        }
        self.settings = Some(s);
        if let Some(i) = goto {
            self.show_page(i);
        }
        self.settings_dirty |= !acts.is_empty();
        acts.into_iter().for_each(|f| f(self));
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let scale = || GetDpiForWindow(h).max(96) as f32 / 96.0;
    let mouse = |ev: Ev| {
        let p = ((lp.0 as i16) as f32 / scale(), ((lp.0 >> 16) as i16) as f32 / scale());
        dispatch(|a| if a.modal == 0 {
            if let Some(s) = &mut a.settings { s.mouse = p }
            a.settings_event(ev);
        });
    };
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            app::with(|a| if let Some(f) = a.settings.as_ref().and_then(|s| s.surface.as_ref()) {
                let _ = BitBlt(dc, 0, 0, f.w, f.h, Some(f.dc), 0, 0, SRCCOPY);
            });
            let _ = EndPaint(h, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => dispatch(|a| a.settings_dirty = true),
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(lp.0 as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: (780.0 * scale()) as i32, y: (460.0 * scale()) as i32 };
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            mouse(Ev::Move);
        }
        WM_MOUSELEAVE => dispatch(|a| {
            if let Some(s) = &mut a.settings { s.mouse = (-1.0, -1.0) }
            a.settings_dirty = true;
        }),
        WM_LBUTTONDOWN => {
            SetCapture(h);
            mouse(Ev::Down);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            mouse(Ev::Up);
        }
        WM_MOUSEWHEEL => dispatch(|a| {
            if let Some(s) = &mut a.settings {
                s.scroll = (s.scroll - (wp.0 >> 16) as i16 as f32 / 120.0 * 80.0).clamp(0.0, s.max_scroll);
            }
            a.settings_dirty = true;
        }),
        WM_KEYDOWN => {
            let ev = match VIRTUAL_KEY(wp.0 as u16) {
                VK_TAB => {
                    let back = win::key_down(VK_SHIFT);
                    dispatch(|a| if let Some(s) = &mut a.settings {
                        let n = s.stops.max(1);
                        s.focus = Some(match s.focus { None => 0, Some(f) if back => (f + n - 1) % n, Some(f) => (f + 1) % n });
                    });
                    Ev::Paint
                }
                VK_SPACE | VK_RETURN => Ev::Activate,
                VK_LEFT | VK_DOWN => Ev::Arrow(-1),
                VK_RIGHT | VK_UP => Ev::Arrow(1),
                VK_ESCAPE => {
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    return LRESULT(0);
                }
                _ => return LRESULT(0),
            };
            dispatch(|a| a.settings_event(ev));
        }
        WM_TIMER => dispatch(|a| a.settings_dirty = true),
        WM_CLOSE => { let _ = ShowWindow(h, SW_HIDE); }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

