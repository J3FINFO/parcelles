//! Chargement asynchrone des icônes et miniatures fournies par Windows.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// (chemin, date de modification, taille en pixels)
pub type Key = (String, u64, i32);

pub struct Pixels {
    pub data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

#[derive(Default)]
struct Shared {
    jobs: Mutex<Option<Vec<Key>>>,
    wake: Condvar,
    done: Mutex<Vec<(Key, Option<Pixels>)>>,
}

pub struct Icons {
    shared: Arc<Shared>,
    pub cache: HashMap<Key, Option<ID2D1Bitmap>>,
    pending: HashSet<Key>,
}

impl Icons {
    pub fn new(target: HWND, msg: u32) -> Icons {
        let shared = Arc::new(Shared { jobs: Mutex::new(Some(vec![])), ..Default::default() });
        let (s, target) = (shared.clone(), target.0 as isize);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            loop {
                let mut jobs = s.jobs.lock().unwrap();
                let key = loop {
                    match jobs.as_mut() {
                        None => return,
                        Some(j) => if let Some(k) = j.pop() { break k },
                    }
                    jobs = s.wake.wait(jobs).unwrap();
                };
                drop(jobs);
                let px = load(&key.0, key.2);
                s.done.lock().unwrap().push((key, px));
                let _ = PostMessageW(Some(HWND(target as _)), msg, WPARAM(0), LPARAM(0));
            }
        });
        Icons { shared, cache: HashMap::new(), pending: HashSet::new() }
    }

    /// Image prête, ou None pendant le chargement.
    pub fn get(&mut self, key: Key) -> Option<ID2D1Bitmap> {
        if let Some(b) = self.cache.get(&key) {
            return b.clone();
        }
        if self.pending.insert(key.clone()) {
            if let Some(j) = self.shared.jobs.lock().unwrap().as_mut() {
                j.push(key);
            }
            self.shared.wake.notify_one();
        }
        None
    }

    /// Récupère les images terminées ; renvoie les chemins concernés.
    pub fn collect(&mut self, gfx: &crate::gfx::Gfx) -> HashSet<String> {
        let done = std::mem::take(&mut *self.shared.done.lock().unwrap());
        if self.cache.len() > 3000 {
            self.cache.clear();
        }
        done.into_iter().map(|(key, px)| {
            self.pending.remove(&key);
            let path = key.0.clone();
            self.cache.insert(key, px.and_then(|p| gfx.bitmap(&p.data, p.w, p.h)));
            path
        }).collect()
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        *self.shared.jobs.lock().unwrap() = None;
        self.shared.wake.notify_all();
    }
}

/// Image BGRA prémultipliée. COM doit être initialisé dans le fil courant.
pub fn load(path: &str, size: i32) -> Option<Pixels> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bmp = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT).ok()?;
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut data = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(data.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if n == 0 {
            return None;
        }
        premultiply(&mut data);
        Some(Pixels { data, w: w as u32, h: h as u32 })
    }
}

/// Windows renvoie, selon la source, une image opaque, prémultipliée ou non : une couleur
/// supérieure à son alpha ne peut exister que dans le dernier cas.
fn premultiply(d: &mut [u8]) {
    if d.chunks_exact(4).all(|p| p[3] == 0) {
        d.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    } else if d.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
        for p in d.chunks_exact_mut(4) {
            for i in 0..3 {
                p[i] = ((p[i] as u32 * p[3] as u32 + 127) / 255) as u8;
            }
        }
    }
}
