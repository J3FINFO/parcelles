//! Chargement asynchrone des icônes et miniatures fournies par Windows.
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// (chemin, date de modification, taille en pixels)
pub type Key = (String, u64, i32);

#[derive(PartialEq)]
pub struct Pixels {
    pub data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// Nombre de fils de chargement. Le premier ne traite que les icônes attendues à l'écran,
/// pour qu'un fichier lent à lire en arrière-plan ne les retarde jamais.
const WORKERS: usize = 4;
/// Au-delà, on ne précharge plus : la mémoire compte plus que la latence.
const MAX_WARM: usize = 1500;
const DAY: Duration = Duration::from_secs(24 * 3600);

enum Job {
    Show(Key),
    /// Précharger (chemin, taille) pour un onglet inactif.
    Warm(String, i32),
    /// Comparer à Windows une image servie depuis le disque.
    Check(Key),
}

/// Files d'attente, de la plus urgente à la moins urgente.
#[derive(Default)]
struct Queues {
    show: VecDeque<Job>,
    warm: VecDeque<Job>,
    check: VecDeque<Job>,
    closed: bool,
}

struct Shared {
    queues: Mutex<Queues>,
    wake: Condvar,
    done: Mutex<Vec<(Key, Option<Pixels>)>>,
    /// Images gardées d'une session à l'autre : à froid, Windows met des secondes à les fournir.
    folder: PathBuf,
}

impl Shared {
    fn next(&self, urgent_only: bool) -> Option<Job> {
        let mut q = self.queues.lock().unwrap();
        loop {
            if q.closed {
                return None;
            }
            let mut job = q.show.pop_front();
            if !urgent_only {
                job = job.or_else(|| q.warm.pop_front()).or_else(|| q.check.pop_front());
            }
            if job.is_some() {
                return job;
            }
            q = self.wake.wait(q).unwrap();
        }
    }

    fn file(&self, key: &Key) -> PathBuf {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        self.folder.join(format!("{:016x}.{EXT}", h.finish()))
    }

    /// Image à afficher ; celle du disque, s'il y en a une, sera vérifiée plus tard.
    fn fetch(&self, key: Key) -> (Key, Option<Pixels>) {
        let file = self.file(&key);
        if let Some(p) = read(&file) {
            self.queues.lock().unwrap().check.push_back(Job::Check(key.clone()));
            self.wake.notify_all();
            return (key, Some(p));
        }
        let p = load(&key.0, key.2);
        if let Some(p) = &p {
            write(&file, p);
        }
        (key, p)
    }

    /// Nouvelle image si celle du disque est périmée (icône d'un programme mis à jour, par exemple).
    fn check(&self, key: Key) -> Option<(Key, Option<Pixels>)> {
        let (file, new) = (self.file(&key), load(&key.0, key.2)?);
        let same = read(&file).is_some_and(|old| old == new);
        // Réécrire de temps en temps une image encore utile la protège du ménage.
        if !same || age(&file).is_none_or(|a| a > 7 * DAY) {
            write(&file, &new);
        }
        (!same).then_some((key, Some(new)))
    }

    /// Supprime les images qui n'ont plus servi depuis un mois.
    fn clean(&self) {
        for f in std::fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|f| f.path()) {
            if f.extension().is_some_and(|e| e == EXT) && age(&f).is_some_and(|a| a > 30 * DAY) {
                let _ = std::fs::remove_file(f);
            }
        }
    }
}

const EXT: &str = "bgra";

fn age(file: &Path) -> Option<Duration> {
    std::fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()
}

/// Format : largeur, hauteur (u32), puis les pixels. Un fichier tronqué est ignoré.
fn read(file: &Path) -> Option<Pixels> {
    let mut data = std::fs::read(file).ok()?;
    let n = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let (w, h) = (n(0)?, n(4)?);
    if w == 0 || h == 0 || data.len() as u64 != 8 + w as u64 * h as u64 * 4 {
        return None;
    }
    data.drain(..8);
    Some(Pixels { data, w, h })
}

fn write(file: &Path, p: &Pixels) {
    let _ = std::fs::write(file, [&p.w.to_le_bytes()[..], &p.h.to_le_bytes(), &p.data].concat());
}

pub struct Icons {
    shared: Arc<Shared>,
    pub cache: HashMap<Key, Option<ID2D1Bitmap>>,
    pending: HashSet<Key>,
    /// (chemin, taille) déjà chargés ou préchargés.
    known: HashSet<(String, i32)>,
}

impl Icons {
    pub fn new(target: HWND, msg: u32, folder: PathBuf) -> Icons {
        let _ = std::fs::create_dir_all(&folder);
        let shared = Arc::new(Shared { queues: Default::default(), wake: Condvar::new(), done: Default::default(), folder });
        for n in 0..WORKERS {
            let (s, target) = (shared.clone(), target.0 as isize);
            std::thread::spawn(move || {
                unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
                while let Some(job) = s.next(n == 0) {
                    let ready = match job {
                        Job::Show(key) => Some(s.fetch(key)),
                        Job::Warm(path, size) => {
                            let mtime = crate::zone::entry(&path).mtime;
                            Some(s.fetch((path, mtime, size)))
                        }
                        Job::Check(key) => s.check(key),
                    };
                    if let Some(r) = ready {
                        s.done.lock().unwrap().push(r);
                        unsafe { let _ = PostMessageW(Some(HWND(target as _)), msg, WPARAM(0), LPARAM(0)); }
                    }
                }
            });
        }
        let s = shared.clone();
        std::thread::spawn(move || s.clean());
        Icons { shared, cache: HashMap::new(), pending: HashSet::new(), known: HashSet::new() }
    }

    /// Image prête, ou None pendant le chargement.
    pub fn get(&mut self, key: Key) -> Option<ID2D1Bitmap> {
        if let Some(b) = self.cache.get(&key) {
            return b.clone();
        }
        if self.pending.insert(key.clone()) {
            self.known.insert((key.0.clone(), key.2));
            self.shared.queues.lock().unwrap().show.push_back(Job::Show(key));
            self.shared.wake.notify_all();
        }
        None
    }

    /// Charge d'avance les icônes d'éléments pas encore affichés.
    pub fn warm(&mut self, items: impl Iterator<Item = (String, i32)>) {
        let mut q = self.shared.queues.lock().unwrap();
        for (path, size) in items {
            // Un partage réseau éteint bloquerait un fil pendant de longues secondes.
            if self.known.len() < MAX_WARM && !path.starts_with("\\\\") && self.known.insert((path.clone(), size)) {
                q.warm.push_back(Job::Warm(path, size));
            }
        }
        drop(q);
        self.shared.wake.notify_all();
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
        self.shared.queues.lock().unwrap().closed = true;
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
