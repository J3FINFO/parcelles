//! Menus natifs : chaque entrée porte sa propre action, exécutée hors de tout emprunt de l'état.
use crate::app::{modal, with};
use std::cell::RefCell;
use std::rc::Rc;
use windows::core::HSTRING;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

type Act = Box<dyn FnOnce()>;

pub struct Menu {
    h: HMENU,
    acts: Rc<RefCell<Vec<Option<Act>>>>,
}

impl Menu {
    pub fn new() -> Menu {
        Menu { h: unsafe { CreatePopupMenu().unwrap_or_default() }, acts: Default::default() }
    }

    fn add(&self, label: &str, flags: MENU_ITEM_FLAGS, act: impl FnOnce() + 'static) -> usize {
        let mut a = self.acts.borrow_mut();
        a.push(Some(Box::new(act)));
        unsafe { let _ = AppendMenuW(self.h, MF_STRING | flags, a.len(), &HSTRING::from(label.replace('&', "&&"))); }
        a.len()
    }
    pub fn item(&self, label: &str, act: impl FnOnce() + 'static) {
        self.add(label, MF_ENABLED, act);
    }
    pub fn check(&self, label: &str, on: bool, act: impl FnOnce() + 'static) {
        self.add(label, if on { MF_CHECKED } else { MF_UNCHECKED }, act);
    }
    pub fn radio(&self, label: &str, on: bool, act: impl FnOnce() + 'static) {
        let id = self.add(label, MF_ENABLED, act) as u32;
        if on {
            unsafe { let _ = CheckMenuRadioItem(self.h, id, id, id, MF_BYCOMMAND.0); }
        }
    }
    pub fn separator(&self) {
        unsafe { let _ = AppendMenuW(self.h, MF_SEPARATOR, 0, None); }
    }
    pub fn sub(&self, label: &str) -> Menu {
        let m = Menu { h: unsafe { CreatePopupMenu().unwrap_or_default() }, acts: self.acts.clone() };
        unsafe { let _ = AppendMenuW(self.h, MF_POPUP, m.h.0 as usize, &HSTRING::from(label)); }
        m
    }

    pub fn popup(self, pos: (i32, i32)) {
        let Some(owner) = with(|a| a.hwnd) else { return };
        let id = modal(|| unsafe {
            // Sans fenêtre active, le menu ne se refermerait pas au clic ailleurs.
            let _ = SetForegroundWindow(owner);
            let r = TrackPopupMenuEx(self.h, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pos.0, pos.1, owner, None);
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            r.0 as usize
        });
        unsafe { let _ = DestroyMenu(self.h); }
        let act = id.checked_sub(1).and_then(|i| self.acts.borrow_mut()[i].take());
        if let Some(act) = act {
            act();
        }
    }
}
