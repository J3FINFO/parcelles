//! Recherche d'une nouvelle version sur GitHub.
//!
//! Seul le numéro de la dernière version est lu. Rien n'est téléchargé ni installé : l'utilisateur
//! est envoyé vers la page de téléchargement, dont l'adresse est fixe et ne vient jamais de la réponse.
use crate::config::VERSION;
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

pub const PAGE: &str = "https://github.com/J3FINFO/parcelles/releases/latest";
/// Une réponse de GitHub pèse quelques Ko ; au-delà, elle est anormale.
const MAX_REPLY: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Done,
    Failed,
}

fn parse(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

/// `tag` s'il désigne une version plus récente que `current`, sous la forme « 1.2.3 ».
pub fn newer(tag: &str, current: &str) -> Option<String> {
    let v = parse(tag)?;
    (v > parse(current)?).then(|| v.map(|n| n.to_string()).join("."))
}

/// Nouvelle version à proposer, d'après le dernier numéro connu.
pub fn available(tag: &str) -> Option<String> {
    newer(tag, VERSION)
}

/// Numéro de la dernière version publiée. Bloquant : à appeler hors du fil de l'interface.
pub fn latest() -> Option<String> {
    let reply: serde_json::Value = serde_json::from_slice(&get(w!("api.github.com"), w!("/repos/J3FINFO/parcelles/releases/latest"))?).ok()?;
    let tag = reply.get("tag_name")?.as_str()?;
    parse(tag)?;
    Some(tag.to_string())
}

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Option<Handle> {
        (!h.is_null()).then_some(Handle(h))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { let _ = WinHttpCloseHandle(self.0); }
    }
}

fn get(host: PCWSTR, path: PCWSTR) -> Option<Vec<u8>> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Parcelles"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000).ok()?;
        let server = Handle::new(WinHttpConnect(session.0, host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None,
                            Some(&mut status as *mut _ as _), &mut size, std::ptr::null_mut()).ok()?;
        if status != 200 {
            return None;
        }
        let (mut out, mut buf) = (vec![], [0u8; 8192]);
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).ok()?;
            if n == 0 {
                return Some(out);
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > MAX_REPLY {
                return None;
            }
        }
    }
}
