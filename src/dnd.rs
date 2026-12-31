//! Glisser-déposer OLE, compatible avec l'Explorateur dans les deux sens.
use crate::app::{dispatch, modal, with};
use std::path::Path;
use windows::core::{implement, Ref, Result, HSTRING};
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

#[implement(IDropTarget)]
pub struct DropTarget {
    pub hwnd: HWND,
    pub helper: Option<IDropTargetHelper>,
}

/// Ne jamais répondre « déplacer » : l'Explorateur supprimerait alors l'original.
pub fn answer(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else { DROPEFFECT(allowed.0 & DROPEFFECT_LINK.0) }
}

fn files(data: &IDataObject) -> Vec<String> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1,
                             tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = data.GetData(&format) else { return vec![] };
        let g = m.u.hGlobal;
        let drop = HDROP(GlobalLock(g));
        let out = (0..DragQueryFileW(drop, u32::MAX, None)).map(|i| {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            String::from_utf16_lossy(&buf[..n])
        }).collect();
        let _ = GlobalUnlock(g);
        ReleaseStgMedium(&mut m);
        out
    }
}

impl DropTarget_Impl {
    fn hover(&self, pt: &POINTL) {
        let (h, p) = (self.hwnd, (pt.x, pt.y));
        dispatch(|a| if let Some(i) = a.index(h) { a.zone_drag_over(i, p) });
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let e = data.as_ref().map_or(DROPEFFECT_NONE, |d| {
                if files(d).is_empty() && with(|a| a.drag.is_none()) != Some(false) { DROPEFFECT_NONE } else { answer(*effect) }
            });
            *effect = e;
            if e != DROPEFFECT_NONE {
                self.hover(pt);
            }
            if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
                let _ = h.DragEnter(self.hwnd, d, &POINT { x: pt.x, y: pt.y }, e);
            }
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = answer(*effect);
            self.hover(pt);
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, *effect);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        let h = self.hwnd;
        dispatch(|a| if let Some(i) = a.index(h) { a.zone_drag_leave(i) });
        if let Some(h) = &self.helper {
            unsafe { let _ = h.DragLeave(); }
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = answer(*effect);
            if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
                let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, *effect);
            }
            let outside = data.as_ref().map(files).unwrap_or_default();
            let (h, copy) = (self.hwnd, keys.0 & MK_CONTROL.0 != 0);
            dispatch(|a| {
                let paths = a.drag.clone().unwrap_or(outside);
                if let Some(i) = a.index(h) {
                    let row = a.zones[i].drop_row.take();
                    a.drop_paths(i, paths, row, copy);
                }
            });
        }
        Ok(())
    }
}

pub fn register(hwnd: HWND) {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = DropTarget { hwnd, helper }.into();
        let _ = RegisterDragDrop(hwnd, &t);
    }
}

/// Objet de données de l'Explorateur pour ces chemins.
pub fn data_object(paths: &[String]) -> Result<IDataObject> {
    unsafe {
        let mut ids: Vec<*const ITEMIDLIST> = vec![];
        for p in paths.iter().filter(|p| p.starts_with("::") || Path::new(p).exists()) {
            let mut id = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut id, 0, None).is_ok() {
                ids.push(id);
            }
        }
        let data = SHCreateShellItemArrayFromIDLists(&ids).and_then(|a| a.BindToHandler(None, &BHID_DataObject));
        ids.iter().for_each(|i| ILFree(Some(*i)));
        data
    }
}

/// Glisse des éléments hors d'une zone. Bloque jusqu'au dépôt.
pub fn start(hwnd: HWND, paths: Vec<String>) {
    with(|a| a.drag = Some(paths.clone()));
    if let Ok(data) = data_object(&paths) {
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        modal(|| unsafe { let _ = SHDoDragDrop(Some(hwnd), &data, None, all); });
    }
    dispatch(|a| {
        a.drag = None;
        a.sync_soon();
    });
}
