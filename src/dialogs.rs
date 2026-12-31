//! Petites boîtes de dialogue modales : saisie, confirmation, avertissement.
use crate::app::{modal, with};
use crate::config::APP_NAME;
use crate::gfx::*;
use crate::lang::tr;
use crate::win;
use std::cell::RefCell;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Dialog {
    text: String,
    ok: String,
    cancel: bool,
    edit: Option<HWND>,
    focus: usize,
    size: (f32, f32),
    scale: f32,
    mouse: (f32, f32),
    press: Option<usize>,
    result: Option<bool>,
    brush: HBRUSH,
    dark: bool,
}

thread_local!(static CURRENT: RefCell<Option<Dialog>> = const { RefCell::new(None) });

impl Dialog {
    /// Boutons : 0 = valider, 1 = annuler.
    fn buttons(&self) -> Vec<Rc> {
        let (w, h) = self.size;
        let mut x = w - 20.0;
        let labels = [self.cancel.then_some((tr("Annuler"), 1)), Some((self.ok.as_str(), 0))];
        let mut out = vec![Rc::default(); if self.cancel { 2 } else { 1 }];
        for (l, i) in labels.into_iter().flatten() {
            let bw = (l.chars().count() as f32 * 7.2 + 32.0).max(92.0);
            x -= bw;
            out[i] = rc(x, h - 52.0, bw, 32.0);
            x -= 8.0;
        }
        out
    }
    fn stops(&self) -> usize {
        self.buttons().len() + self.edit.is_some() as usize
    }
}

fn paint(h: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        CURRENT.with_borrow(|d| {
            let Some(d) = d else { return };
            with(|a| {
                let (t, accent) = (theme(&a.store.settings.theme), a.store.settings.accent.clone());
                let (pw, ph) = ((d.size.0 * d.scale) as i32, (d.size.1 * d.scale) as i32);
                let Ok(s) = Surface::new(pw, ph) else { return };
                let _ = a.gfx.paint(&s, d.scale, |g| {
                    g.fill(rc(0.0, 0.0, d.size.0, d.size.1), 0.0, col(t.bg, 1.0));
                    g.paragraph(&d.text, rc(20.0, 18.0, d.size.0 - 40.0, 0.0), Font::Body, col(t.text, 1.0), Align::Left);
                    if d.edit.is_some() {
                        let r = rc(20.0, 44.0, d.size.0 - 40.0, 34.0);
                        g.fill(r, 7.0, col(t.field, 1.0));
                        g.stroke(r.inset(0.5), 7.0, col(if d.focus == 2 { &accent } else { t.line }, 1.0), 1.2);
                    }
                    for (i, r) in d.buttons().into_iter().enumerate() {
                        let l = if i == 0 { d.ok.as_str() } else { tr("Annuler") };
                        g.button(r, l, t, &accent, i == 0, r.has(d.mouse), d.focus == i && d.edit.is_none(), true);
                    }
                });
                let _ = BitBlt(dc, 0, 0, pw, ph, Some(s.dc), 0, 0, SRCCOPY);
            });
        });
        let _ = EndPaint(h, &ps);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = |d: &Dialog| ((lp.0 as i16) as f32 / d.scale, ((lp.0 >> 16) as i16) as f32 / d.scale);
    let edit = |f: &mut dyn FnMut(&mut Dialog)| {
        CURRENT.with(|c| if let Ok(mut c) = c.try_borrow_mut() { if let Some(d) = c.as_mut() { f(d) } });
        let _ = InvalidateRect(Some(h), None, false);
    };
    match msg {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => edit(&mut |d| d.mouse = point(d)),
        WM_LBUTTONDOWN => edit(&mut |d| d.press = d.buttons().iter().position(|r| r.has(point(d)))),
        WM_LBUTTONUP => edit(&mut |d| {
            let hit = d.buttons().iter().position(|r| r.has(point(d)));
            if hit.is_some() && hit == d.press {
                d.result = Some(hit == Some(0));
            }
            d.press = None;
        }),
        WM_CLOSE => edit(&mut |d| d.result = Some(false)),
        WM_CTLCOLOREDIT => {
            let brush = CURRENT.with(|c| c.try_borrow().ok().and_then(|c| c.as_ref().map(|d| (d.brush, d.dark))));
            if let Some((b, dark)) = brush {
                let t = theme(if dark { "dark" } else { "light" });
                let cr = |hex| { let (r, g, b) = rgb(hex); COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16) };
                SetTextColor(HDC(wp.0 as _), cr(t.text));
                SetBkColor(HDC(wp.0 as _), cr(t.field));
                return LRESULT(b.0 as isize);
            }
        }
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

fn run(title: &str, text: &str, ok: &str, cancel: bool, input: Option<&str>) -> Option<String> {
    let (theme_name, text_h) = with(|a| (a.store.settings.theme.clone(), a.gfx.measure(text, Font::Body, 380.0).1))?;
    let dark = theme_name != "light";
    unsafe {
        let class = w!("ParcellesDialog");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: win::instance(), lpszClassName: class,
                                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let (cx, cy) = win::cursor();
        let screens = win::screens();
        let s = *screens.iter().find(|s| s.full.contains(cx, cy)).or(screens.first())?;
        let size = (420.0, if input.is_some() { 146.0 } else { text_h + 90.0 });
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let mut r = RECT { left: 0, top: 0, right: (size.0 * s.scale) as i32, bottom: (size.1 * s.scale) as i32 };
        let _ = AdjustWindowRect(&mut r, style, false);
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_DLGMODALFRAME, class, &HSTRING::from(title), style,
                                s.work.x + (s.work.w - ww) / 2, s.work.y + (s.work.h - wh) / 2, ww, wh, None, None,
                                Some(win::instance()), None).ok()?;
        win::dark_titlebar(h, dark);
        let (fr, fg, fb) = rgb(theme(&theme_name).field);
        let brush = CreateSolidBrush(COLORREF(fr as u32 | (fg as u32) << 8 | (fb as u32) << 16));
        let px = |v: f32| (v * s.scale) as i32;
        let mut font = HFONT::default();
        let edit = input.and_then(|v| {
            let e = CreateWindowExW(Default::default(), w!("EDIT"), &HSTRING::from(v),
                                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                                    px(30.0), px(52.0), px(size.0 - 60.0), px(19.0), Some(h), None, Some(win::instance()), None).ok()?;
            font = CreateFontW(-px(13.0), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                               CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
            SendMessageW(e, 0xB1, Some(WPARAM(0)), Some(LPARAM(-1))); // EM_SETSEL : tout sélectionner
            Some(e)
        });
        let previous = CURRENT.replace(Some(Dialog {
            text: text.into(), ok: ok.into(), cancel, edit, focus: if edit.is_some() { 2 } else if cancel { 1 } else { 0 },
            size, scale: s.scale, mouse: (-1.0, -1.0), press: None, result: None, brush, dark,
        }));
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        let _ = SetFocus(Some(edit.unwrap_or(h)));
        let accepted = modal(|| {
            let mut m = MSG::default();
            loop {
                if let Some(r) = CURRENT.with_borrow(|d| d.as_ref().and_then(|d| d.result)) {
                    break r;
                }
                let r = GetMessageW(&mut m, None, 0, 0).0;
                if r <= 0 {
                    if r == 0 {
                        PostQuitMessage(m.wParam.0 as i32);
                    }
                    break false;
                }
                if m.message == WM_KEYDOWN && (m.hwnd == h || Some(m.hwnd) == edit) {
                    let key = VIRTUAL_KEY(m.wParam.0 as u16);
                    let handled = CURRENT.with_borrow_mut(|d| {
                        let d = d.as_mut().unwrap();
                        match key {
                            VK_ESCAPE => d.result = Some(false),
                            VK_RETURN => d.result = Some(d.focus != 1),
                            VK_SPACE if d.edit.is_none() => d.result = Some(d.focus != 1),
                            VK_TAB | VK_LEFT | VK_RIGHT if d.edit.is_none() => d.focus = (d.focus + 1) % d.stops(),
                            _ => return false,
                        }
                        true
                    });
                    if handled {
                        let _ = InvalidateRect(Some(h), None, false);
                        continue;
                    }
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        });
        let value = edit.map_or(String::new(), |e| {
            let mut buf = [0u16; 1024];
            let n = GetWindowTextW(e, &mut buf) as usize;
            String::from_utf16_lossy(&buf[..n]).trim().to_string()
        });
        CURRENT.replace(previous);
        let _ = DestroyWindow(h);
        let _ = DeleteObject(brush.into());
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
        accepted.then_some(value)
    }
}

/// Saisie d'un texte ; None si annulé ou vide.
pub fn ask(title: &str, label: &str, value: &str) -> Option<String> {
    run(title, label, tr("Valider"), true, Some(value)).filter(|v| !v.is_empty())
}

pub fn confirm(title: &str, text: &str, action: &str) -> bool {
    run(title, text, action, true, None).is_some()
}

pub fn warn(text: &str) {
    run(APP_NAME, text, tr("Fermer"), false, None);
}
