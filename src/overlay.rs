//! Voile plein écran sur lequel on trace la nouvelle zone.
use crate::app::{dispatch, App};
use crate::config::{Tab, Zone};
use crate::dialogs::ask;
use crate::geometry::{rect, Rect};
use crate::gfx::*;
use crate::lang::tr;
use crate::win::{self, Screen};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, BLENDFUNCTION};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Overlay {
    hwnd: HWND,
    screen: Screen,
    surface: Surface,
    from: Option<(i32, i32)>,
    to: (i32, i32),
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

impl Overlay {
    fn rect(&self) -> Option<Rect> {
        let (a, b) = (self.from?, self.to);
        Some(rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()))
    }

    fn paint(&self, gfx: &Gfx, accent: &str) {
        let (s, f) = (self.screen.scale, self.screen.full);
        let _ = gfx.paint(&self.surface, s, |g| {
            let all = rc(0.0, 0.0, f.w as f32 / s, f.h as f32 / s);
            g.fill(all, 0.0, col("#0A0E0B", 0.45));
            g.text(tr("Tracez la zone en maintenant le bouton gauche. Échap pour annuler."), rc(0.0, 60.0, all.w, 24.0),
                   Font::Strong, col("#FFFFFF", 1.0), Align::Center);
            if let Some(r) = self.rect() {
                let r = rc(r.x as f32 / s, r.y as f32 / s, r.w as f32 / s, r.h as f32 / s);
                g.fill(r, 8.0, col(accent, 0.25));
                g.stroke(r, 8.0, col(accent, 1.0), 2.0);
            }
        });
        unsafe {
            let blend = BLENDFUNCTION { SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&POINT { x: f.x, y: f.y }), Some(&SIZE { cx: f.w, cy: f.h }),
                                        Some(self.surface.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl App {
    pub fn draw_zone(&mut self) {
        self.overlays.clear();
        unsafe {
            let class = w!("ParcellesOverlay");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: win::instance(), lpszClassName: class,
                                        hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), ..Default::default() });
            for screen in win::screens() {
                let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class, w!("Parcelles – tracé"),
                                               WS_POPUP, 0, 0, 1, 1, None, None, Some(win::instance()), None) else { continue };
                let Ok(surface) = Surface::new(screen.full.w, screen.full.h) else { continue };
                let o = Overlay { hwnd, screen, surface, from: None, to: (0, 0) };
                o.paint(&self.gfx, &self.store.settings.accent);
                self.overlays.push(o);
            }
            if let Some(o) = self.overlays.first() {
                let h = o.hwnd;
                self.overlays.iter().for_each(|o| { let _ = ShowWindow(o.hwnd, SW_SHOW); });
                self.defer(move || { let _ = SetForegroundWindow(h); });
            }
        }
    }

    fn overlay_up(&mut self, i: usize) {
        let o = &mut self.overlays[i];
        let (r, s) = (o.rect().unwrap_or_default(), o.screen);
        o.from = None;
        let min = (40.0 * s.scale) as i32;
        if r.w < min || r.h < min {
            o.paint(&self.gfx, &self.store.settings.accent);
            return;
        }
        self.overlays.clear();
        let (x, y) = win::to_logical(r.x + s.full.x, r.y + s.full.y, &self.screens);
        let (w, h) = (((r.w as f32 / s.scale) as i32).max(180), ((r.h as f32 / s.scale) as i32).max(120));
        self.defer(move || {
            if let Some(name) = ask(tr("Nouvelle zone"), tr("Nom de la zone"), tr("Nouvelle zone")) {
                dispatch(|a| a.add_zone(Zone { x, y, w, h, tabs: vec![Tab::named(&name)], ..Default::default() }));
            }
        });
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let c = ((lp.0 as i16) as i32, ((lp.0 >> 16) as i16) as i32);
    let on = |f: &dyn Fn(&mut App, usize)| dispatch(|a| if let Some(i) = a.overlays.iter().position(|o| o.hwnd == h) { f(a, i) });
    match msg {
        WM_LBUTTONDOWN => {
            SetCapture(h);
            on(&|a, i| { a.overlays[i].from = Some(c); a.overlays[i].to = c });
        }
        WM_MOUSEMOVE => on(&|a, i| if a.overlays[i].from.is_some() {
            a.overlays[i].to = c;
            a.overlays[i].paint(&a.gfx, &a.store.settings.accent);
        }),
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            on(&|a, i| a.overlay_up(i));
        }
        WM_RBUTTONUP | WM_CLOSE => on(&|a, _| a.overlays.clear()),
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => on(&|a, _| a.overlays.clear()),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}
