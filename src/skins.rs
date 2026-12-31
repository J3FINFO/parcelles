//! Skins : l'habillage des zones. Chacun est une simple ligne de données ; `frame` sait tous les dessiner.
use crate::config::Settings;
use crate::gfx::*;
use crate::lang::tr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Thin,
    /// Trait épais.
    Thick,
    Double,
    /// Halo lumineux autour du trait.
    Glow,
    /// Relief en deux tons, façon années 90.
    Bevel,
    /// Trait épais et ombre portée nette.
    Shadow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    /// Pas de bandeau : le titre est posé sur le fond.
    Bare,
    Fill,
    /// Dégradé horizontal.
    Fade,
    /// Dégradé vertical avec reflet.
    Gloss,
    /// Rayures horizontales de part et d'autre du titre.
    Stripes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Plain,
    Scan,
    Grid,
    Lines,
    Dots,
    Stars,
}
use {Edge::*, Head::*, Pattern::*};

#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub name: &'static str,
    pub family: &'static str,
    pub dark: bool,
    /// Fond, du haut vers le bas.
    pub bg: (&'static str, &'static str),
    pub text: &'static str,
    pub accent: &'static str,
    pub line: &'static str,
    pub head: Head,
    pub bar: (&'static str, &'static str),
    pub title: &'static str,
    pub radius: f32,
    pub edge: Edge,
    pub pattern: Pattern,
    /// Vide : police de Windows.
    pub font: &'static str,
    pub opacity: i32,
    pub blur: bool,
}

pub const FAMILIES: [&str; 5] = ["Moderne", "Fluo", "Classique", "Old school", "Fantaisie"];
const UI: &str = "";
const MONO: &str = "Consolas";
const LUCIDA: &str = "Lucida Console";
const TAHOMA: &str = "Tahoma";

#[allow(clippy::too_many_arguments)]
const fn s(f: usize, name: &'static str, dark: bool, bg: (&'static str, &'static str), text: &'static str, accent: &'static str,
           line: &'static str, head: Head, bar: (&'static str, &'static str), title: &'static str, radius: f32, edge: Edge,
           pattern: Pattern, font: &'static str, opacity: i32, blur: bool) -> Skin {
    Skin { name, family: FAMILIES[f], dark, bg, text, accent, line, head, bar, title, radius, edge, pattern, font, opacity, blur }
}

const NONE: (&str, &str) = ("#000000", "#000000");

#[rustfmt::skip]
pub const SKINS: [Skin; 50] = [
    // Moderne
    s(0, "Verre fumé", true, ("#2A2F3A", "#12151C"), "#F2F4F8", "#7FB2FF", "#8A93A6", Bare, NONE, "#FFFFFF", 8.0, Thin, Plain, UI, 45, true),
    s(0, "Verre givré", false, ("#FFFFFF", "#E6ECF5"), "#1B2230", "#2F6FED", "#FFFFFF", Bare, NONE, "#1B2230", 8.0, Thin, Plain, UI, 55, true),
    s(0, "Minuit", true, ("#141B33", "#0A0E1C"), "#E3E9FF", "#6C8CFF", "#2B3766", Bare, NONE, "#FFFFFF", 12.0, Thin, Plain, UI, 88, false),
    s(0, "Graphite", true, ("#2B2D31", "#2B2D31"), "#E8E9EB", "#5EC2B7", "#404349", Fill, ("#1E1F22", "#1E1F22"), "#FFFFFF", 8.0, Thin, Plain, UI, 94, false),
    s(0, "Papier blanc", false, ("#FFFFFF", "#FFFFFF"), "#202124", "#1A73E8", "#DADCE0", Bare, NONE, "#202124", 12.0, Thin, Plain, UI, 96, false),
    s(0, "Nordique", true, ("#3B4252", "#2E3440"), "#ECEFF4", "#88C0D0", "#4C566A", Bare, NONE, "#ECEFF4", 8.0, Thin, Plain, UI, 92, false),
    s(0, "Aurore", true, ("#3A1C71", "#0F4C5C"), "#F5F0FF", "#7CF5C4", "#8E7CC3", Bare, NONE, "#FFFFFF", 14.0, Thin, Plain, UI, 82, false),
    s(0, "Pêche", false, ("#FFE3D3", "#FFC9C9"), "#4A2A2A", "#E8604C", "#FFB59E", Bare, NONE, "#4A2A2A", 16.0, Thin, Plain, UI, 92, false),
    s(0, "Néo-brutal", false, ("#FFF4D6", "#FFF4D6"), "#111111", "#E5383B", "#111111", Fill, ("#FFD23F", "#FFD23F"), "#111111", 0.0, Shadow, Plain, "Bahnschrift", 100, false),
    s(0, "Monochrome", true, ("#0B0B0B", "#0B0B0B"), "#F5F5F5", "#FFFFFF", "#F5F5F5", Bare, NONE, "#FFFFFF", 0.0, Thin, Plain, "Bahnschrift", 90, false),
    // Fluo
    s(1, "Cyberpunk", true, ("#1A0B2E", "#0A0414"), "#F6E9FF", "#FF2BD6", "#FF2BD6", Fade, ("#7A00FF", "#FF2BD6"), "#FFFFFF", 4.0, Glow, Scan, "Bahnschrift", 88, false),
    s(1, "Néon cyan", true, ("#04141A", "#020A0E"), "#D8FBFF", "#00F0FF", "#00F0FF", Bare, NONE, "#7DF9FF", 10.0, Glow, Plain, UI, 85, false),
    s(1, "Néon rose", true, ("#1C0614", "#0E030A"), "#FFE3F4", "#FF3EA5", "#FF3EA5", Bare, NONE, "#FF9BD2", 10.0, Glow, Plain, UI, 85, false),
    s(1, "Vert acide", true, ("#0D1405", "#070A02"), "#F0FFD6", "#B6FF00", "#B6FF00", Bare, NONE, "#CBFF4D", 6.0, Glow, Plain, UI, 88, false),
    s(1, "Orange électrique", true, ("#1C0D02", "#0F0600"), "#FFEBD9", "#FF7A00", "#FF7A00", Bare, NONE, "#FFB066", 8.0, Glow, Plain, UI, 88, false),
    s(1, "Ultraviolet", true, ("#12062B", "#080214"), "#EADFFF", "#9D4DFF", "#9D4DFF", Bare, NONE, "#C9A0FF", 12.0, Glow, Dots, UI, 88, false),
    s(1, "Synthwave", true, ("#2B1055", "#D53A9D"), "#FFF1FB", "#FFD319", "#FF6EC7", Bare, NONE, "#FFD319", 6.0, Glow, Grid, "Bahnschrift", 86, false),
    s(1, "Grille laser", true, ("#020B1A", "#041B33"), "#DDF1FF", "#19B5FF", "#19B5FF", Fill, ("#06294D", "#06294D"), "#8FDcFF", 0.0, Glow, Grid, MONO, 90, false),
    s(1, "Surligneur", false, ("#FBFF7A", "#E9FF3D"), "#1B1E00", "#FF1F8F", "#1B1E00", Bare, NONE, "#1B1E00", 6.0, Thick, Plain, UI, 94, false),
    s(1, "Rave", true, ("#000000", "#12001F"), "#FFFFFF", "#39FF14", "#39FF14", Fade, ("#39FF14", "#00E5FF"), "#000000", 8.0, Glow, Stars, "Bahnschrift", 90, false),
    // Classique
    s(2, "Ardoise", true, ("#37474F", "#263238"), "#ECEFF1", "#FFB300", "#546E7A", Fill, ("#1F2A30", "#1F2A30"), "#ECEFF1", 6.0, Thin, Plain, UI, 94, false),
    s(2, "Ivoire", false, ("#FBF7EC", "#F3ECD9"), "#3B3326", "#9C6B30", "#D8CBAA", Bare, NONE, "#3B3326", 6.0, Double, Plain, "Georgia", 96, false),
    s(2, "Acajou", true, ("#4A2318", "#2C130C"), "#F7E7D6", "#E0A458", "#8C5A3C", Gloss, ("#7A3B26", "#4A2115"), "#FBE9CF", 5.0, Double, Plain, "Georgia", 96, false),
    s(2, "Bordeaux et or", true, ("#4B0F1E", "#2E0812"), "#F8E9E0", "#D4AF37", "#D4AF37", Fill, ("#2E0812", "#2E0812"), "#E9CB6B", 3.0, Double, Plain, "Palatino Linotype", 95, false),
    s(2, "Bleu marine", true, ("#13294B", "#0D1D36"), "#EAF0FA", "#E9B44C", "#3A5A8C", Fill, ("#0A1730", "#0A1730"), "#FFFFFF", 4.0, Thin, Plain, "Trebuchet MS", 95, false),
    s(2, "Vert anglais", true, ("#16382B", "#0E261D"), "#EEF3E6", "#C9A24B", "#C9A24B", Bare, NONE, "#EBD9A0", 4.0, Double, Plain, "Georgia", 95, false),
    s(2, "Journal", false, ("#F4F1EA", "#F4F1EA"), "#1C1C1C", "#8B0000", "#1C1C1C", Bare, NONE, "#1C1C1C", 0.0, Double, Plain, "Times New Roman", 98, false),
    s(2, "Bureau gris", false, ("#ECECEC", "#DADADA"), "#222222", "#3B6EA5", "#9A9A9A", Gloss, ("#FAFAFA", "#C9C9C9"), "#222222", 5.0, Thin, Plain, TAHOMA, 97, false),
    s(2, "Cuir", true, ("#6B4226", "#4B2D18"), "#FBEBD7", "#F0B565", "#2E1A0D", Bare, NONE, "#FBEBD7", 10.0, Thick, Dots, "Palatino Linotype", 97, false),
    s(2, "Aluminium", false, ("#E3E6EA", "#B9BFC7"), "#1D2329", "#D2572B", "#8B939D", Gloss, ("#F7F9FB", "#AEB5BE"), "#1D2329", 7.0, Thin, Lines, UI, 96, false),
    // Old school
    s(3, "Bureau 95", false, ("#C0C0C0", "#C0C0C0"), "#000000", "#000080", "#C0C0C0", Fill, ("#000080", "#000080"), "#FFFFFF", 0.0, Bevel, Plain, TAHOMA, 100, false),
    s(3, "Bureau 98", false, ("#D4D0C8", "#D4D0C8"), "#000000", "#0A246A", "#D4D0C8", Fade, ("#0A246A", "#A6CAF0"), "#FFFFFF", 0.0, Bevel, Plain, TAHOMA, 100, false),
    s(3, "Luna bleue", false, ("#ECE9D8", "#ECE9D8"), "#000000", "#316AC5", "#0831D9", Gloss, ("#3C8CF5", "#0A4BD0"), "#FFFFFF", 7.0, Thick, Plain, TAHOMA, 100, false),
    s(3, "Luna olive", false, ("#F4F1DE", "#ECE8CF"), "#1F2410", "#8AA34B", "#6D8234", Gloss, ("#849A52", "#5C702E"), "#FFFFFF", 7.0, Thick, Plain, TAHOMA, 100, false),
    s(3, "Aqua", false, ("#FFFFFF", "#EEF3FA"), "#1A1A1A", "#2E7FE8", "#8FA6C4", Gloss, ("#EAF3FF", "#9CC4F2"), "#1A1A1A", 9.0, Thin, Lines, "Lucida Sans Unicode", 96, false),
    s(3, "Platine", false, ("#DDDDDD", "#DDDDDD"), "#000000", "#6666CC", "#555555", Stripes, ("#CCCCCC", "#888888"), "#000000", 0.0, Bevel, Plain, "Verdana", 100, false),
    s(3, "Bitmap noir et blanc", false, ("#FFFFFF", "#FFFFFF"), "#000000", "#000000", "#000000", Stripes, ("#FFFFFF", "#000000"), "#000000", 0.0, Shadow, Plain, "Verdana", 100, false),
    s(3, "Workbench", true, ("#0055AA", "#0055AA"), "#FFFFFF", "#FF8800", "#FFFFFF", Fill, ("#FFFFFF", "#FFFFFF"), "#0055AA", 0.0, Thick, Plain, LUCIDA, 100, false),
    s(3, "Phosphore vert", true, ("#001A05", "#000D02"), "#4DFF7C", "#33FF66", "#1F9E40", Bare, NONE, "#8CFFAB", 4.0, Thin, Scan, LUCIDA, 95, false),
    s(3, "Phosphore ambre", true, ("#1A0F00", "#0D0700"), "#FFB84D", "#FFB000", "#A66F00", Bare, NONE, "#FFD58A", 4.0, Thin, Scan, LUCIDA, 95, false),
    // Fantaisie
    s(4, "Commandant bleu", true, ("#0000A8", "#0000A8"), "#55FFFF", "#FFFF55", "#55FFFF", Fill, ("#00A8A8", "#00A8A8"), "#000000", 0.0, Double, Plain, LUCIDA, 100, false),
    s(4, "Console portable", false, ("#9BBC0F", "#8BAC0F"), "#0F380F", "#306230", "#0F380F", Fill, ("#306230", "#306230"), "#9BBC0F", 2.0, Thick, Grid, LUCIDA, 100, false),
    s(4, "Bande dessinée", false, ("#FFFDF5", "#FFF3B8"), "#141414", "#E63946", "#141414", Fill, ("#37B6FF", "#37B6FF"), "#141414", 10.0, Shadow, Dots, "Comic Sans MS", 100, false),
    s(4, "Cahier d'écolier", false, ("#FEFEFA", "#FEFEFA"), "#1F3A8A", "#D7263D", "#B8C7E8", Bare, NONE, "#D7263D", 3.0, Thin, Lines, "Segoe Print", 98, false),
    s(4, "Tableau noir", true, ("#22372E", "#1A2B24"), "#F3F6EF", "#FFE66D", "#A9793F", Bare, NONE, "#FFE66D", 4.0, Thick, Plain, "Segoe Print", 98, false),
    s(4, "Plan d'architecte", true, ("#0B3C7D", "#0A3570"), "#EAF3FF", "#FFFFFF", "#BFD8FF", Bare, NONE, "#FFFFFF", 0.0, Double, Grid, MONO, 95, false),
    s(4, "Nuit étoilée", true, ("#0B1026", "#2B2F5E"), "#F1F3FF", "#FFE28A", "#4A5192", Bare, NONE, "#FFE28A", 14.0, Thin, Stars, UI, 88, false),
    s(4, "Océan", true, ("#0A5C7A", "#06283D"), "#E6FAFF", "#47E5C5", "#2E8FAE", Bare, NONE, "#FFFFFF", 16.0, Thin, Plain, UI, 86, false),
    s(4, "Forêt", true, ("#2F4A2B", "#16240F"), "#F0F5E6", "#F2B544", "#5C7F4F", Bare, NONE, "#F0F5E6", 12.0, Thin, Plain, "Trebuchet MS", 90, false),
    s(4, "Bonbon", false, ("#FFD6EC", "#CDE7FF"), "#4B2354", "#FF5FA2", "#FF9CCB", Gloss, ("#FFB3DA", "#FF7DB8"), "#5A1240", 16.0, Thick, Dots, "Comic Sans MS", 94, false),
];

/// Habillage d'origine, qui suit le thème sombre ou clair.
fn plain(dark: bool) -> Skin {
    let t = if dark { &DARK } else { &LIGHT };
    s(0, "", dark, (t.zone, t.zone), t.text, "#8DBF67", t.ink, Bare, NONE, t.text, 8.0, Thin, Plain, UI, 62, true)
}

pub fn find(name: &str) -> Option<&'static Skin> {
    SKINS.iter().find(|k| k.name == name)
}

pub fn current(s: &Settings) -> Skin {
    find(&s.skin).copied().unwrap_or_else(|| plain(s.theme != "light"))
}

impl Skin {
    /// Le flou de Windows remplit toute la fenêtre : il déborderait d'un cadre dessiné en retrait.
    pub fn can_blur(&self) -> bool {
        !matches!(self.edge, Glow | Shadow)
    }

    pub fn muted(&self) -> Color {
        col(self.text, 0.7)
    }
}

/// Dessine le cadre d'une zone : fond, motif, bandeau de titre et bordure.
pub fn frame(g: &Gfx, k: &Skin, all: Rc, head_h: f32, opacity: f32) {
    // Jamais totalement transparent : un pixel d'alpha nul laisserait passer les clics.
    let alpha = opacity.max(0.012);
    let r = match k.edge {
        Shadow => rc(all.x, all.y, all.w - 4.0, all.h - 4.0),
        Glow => all.inset(3.0),
        _ => all.inset(0.5),
    };
    match k.edge {
        Shadow => {
            // Pas sous la zone, sinon l'ombre se verrait à travers un fond translucide.
            let c = col(k.line, alpha);
            g.fill(all, 0.0, col("#000000", 0.012));
            g.clip(rc(r.r(), all.y + 4.0, 4.0, all.h - 4.0), || g.fill(rc(r.x + 4.0, r.y + 4.0, r.w, r.h), k.radius, c));
            g.clip(rc(all.x + 4.0, r.b(), r.w - 4.0, 4.0), || g.fill(rc(r.x + 4.0, r.y + 4.0, r.w, r.h), k.radius, c));
        }
        Glow => {
            g.fill(all, 0.0, col("#000000", 0.012));
            for (d, a) in [(3.0, 0.10), (2.0, 0.18), (1.0, 0.32)] {
                g.stroke(r.inset(-d + 0.5), k.radius + d, col(k.line, a), 1.6);
            }
        }
        _ => {}
    }
    g.gradient(r, k.radius, col(k.bg.0, alpha), col(k.bg.1, alpha), true);
    g.clip(r.inset(1.0), || pattern(g, k, r, head_h));

    let bar = rc(r.x, r.y, r.w, head_h.min(all.h) - (r.y - all.y));
    let solid = (alpha * 1.1).min(1.0);
    let (a, b) = (col(k.bar.0, solid), col(k.bar.1, solid));
    // Le bandeau épouse les coins du haut ; replié, il épouse aussi ceux du bas.
    let shape = if all.h <= head_h + 1.0 { r } else { rc(bar.x, bar.y, bar.w, bar.h + k.radius) };
    let bar = if all.h <= head_h + 1.0 { r } else { bar };
    match k.head {
        Bare => {}
        Fill => g.clip(bar, || g.fill(shape, k.radius, a)),
        Fade => g.clip(bar, || g.gradient(shape, k.radius, a, b, false)),
        Gloss => g.clip(bar, || {
            g.gradient(shape, k.radius, a, b, true);
            g.fill(rc(bar.x + 2.0, bar.y + 2.0, bar.w - 4.0, bar.h * 0.42), (k.radius - 2.0).max(0.0), col("#FFFFFF", 0.22));
        }),
        Stripes => g.clip(bar, || {
            g.fill(shape, k.radius, a);
            for i in 0..6 {
                g.fill(rc(bar.x + 6.0, bar.cy() - 11.0 + i as f32 * 4.0, bar.w - 12.0, 1.0), 0.0, b);
            }
        }),
    }
    if k.head != Bare && all.h > head_h + 1.0 {
        g.fill(rc(r.x + 1.0, bar.b() - 1.0, r.w - 2.0, 1.0), 0.0, col(k.line, 0.6));
    }

    match k.edge {
        // Le cadre d'origine reste discret.
        Thin => g.stroke(r, k.radius, col(k.line, if k.name.is_empty() { 0.15 } else { 0.7 }), 1.0),
        Glow => g.stroke(r, k.radius, col(k.line, 1.0), 1.4),
        Thick => g.stroke(r.inset(0.5), k.radius, col(k.line, 1.0), 2.0),
        Shadow => g.stroke(r.inset(1.0), k.radius, col(k.line, 1.0), 2.0),
        Double => {
            g.stroke(r, k.radius, col(k.line, 0.9), 1.0);
            g.stroke(r.inset(3.0), (k.radius - 2.0).max(0.0), col(k.line, 0.55), 1.0);
        }
        Bevel => {
            for (i, (light, shade)) in [("#FFFFFF", "#404040"), ("#EFEFEF", "#808080")].into_iter().enumerate() {
                let q = all.inset(i as f32);
                g.fill(rc(q.x, q.y, q.w, 1.0), 0.0, col(light, 1.0));
                g.fill(rc(q.x, q.y, 1.0, q.h), 0.0, col(light, 1.0));
                g.fill(rc(q.x, q.b() - 1.0, q.w, 1.0), 0.0, col(shade, 1.0));
                g.fill(rc(q.r() - 1.0, q.y, 1.0, q.h), 0.0, col(shade, 1.0));
            }
        }
    }
}

fn pattern(g: &Gfx, k: &Skin, r: Rc, head_h: f32) {
    let rows = |from: f32, step: f32, c: Color| {
        let mut y = r.y + from;
        while y < r.b() {
            g.fill(rc(r.x, y, r.w, 1.0), 0.0, c);
            y += step;
        }
    };
    match k.pattern {
        Plain => {}
        Scan => rows(2.0, 3.0, col("#000000", 0.28)),
        Lines => rows(head_h, if k.font == "Segoe Print" { 22.0 } else { 4.0 }, col(k.line, if k.font == "Segoe Print" { 0.6 } else { 0.16 })),
        Grid => {
            let c = col(k.line, 0.16);
            rows(head_h, 24.0, c);
            let mut x = r.x + 24.0;
            while x < r.r() {
                g.fill(rc(x, r.y, 1.0, r.h), 0.0, c);
                x += 24.0;
            }
        }
        Dots => {
            let (mut y, mut odd) = (r.y + 7.0, false);
            while y < r.b() {
                let mut x = r.x + if odd { 14.0 } else { 7.0 };
                while x < r.r() {
                    g.dot(x, y, 1.3, col(k.accent, 0.2));
                    x += 14.0;
                }
                (y, odd) = (y + 10.0, !odd);
            }
        }
        Stars => {
            // Suite pseudo-aléatoire fixe : le ciel ne scintille pas à chaque redessin.
            let mut n = 7u32;
            let mut next = || {
                n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (n >> 16) as f32 / 65_536.0
            };
            for _ in 0..((r.w * r.h / 1800.0) as usize).min(400) {
                let (x, y, z) = (next(), next(), next());
                g.dot(r.x + x * r.w, r.y + y * r.h, 0.5 + z * 0.8, col("#FFFFFF", 0.25 + z * 0.5));
            }
        }
    }
}

/// Vignette de la galerie : une petite zone sur un fond d'écran factice.
pub fn thumbnail(g: &Gfx, k: &Skin, r: Rc) {
    g.gradient(r, 8.0, col("#5B7FA6", 1.0), col("#B08BA8", 1.0), true);
    let z = r.inset(9.0);
    let head = 26.0;
    frame(g, k, z, head, k.opacity as f32 / 100.0);
    g.with_family(k.font, || {
        let w = (g.measure(tr(k.name), Font::Strong, 9999.0).0 + 10.0).min(z.w - 14.0);
        let t = rc(z.x + 8.0, z.y + 4.0, w, head - 8.0);
        if k.head == Stripes {
            g.fill(t, 0.0, col(k.bar.0, 1.0));
        }
        g.text(tr(k.name), rc(t.x + 4.0, t.y, t.w - 4.0, t.h), Font::Strong, col(k.title, 1.0), Align::Left);
        let cell = (z.w - 12.0) / 3.0;
        for (i, (label, c)) in [(tr("Notes"), "#F2C14E"), (tr("Photos"), "#4FB3A5"), (tr("Jeux"), "#E2725B")].into_iter().enumerate() {
            let b = rc(z.x + 6.0 + i as f32 * cell, z.y + head + 5.0, cell, z.h - head - 11.0);
            if i == 0 {
                g.fill(b.inset(1.0), k.radius.min(7.0), col(k.accent, 0.35));
            }
            g.fill(rc(b.cx() - 10.0, b.y + 5.0, 20.0, 20.0), 5.0, col(c, 1.0));
            g.caption(label, rc(b.x, b.y + 28.0, b.w, 0.0), col(k.text, 1.0), k.dark);
        }
    });
}
