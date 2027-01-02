//! Compressed on-device cartridge-face cache. No GL calls, no ROM writes.
//! The renderer reads on background workers; a separate bounded writer stores
//! new faces atomically. Cache corruption simply falls back to rerendering.
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, time::SystemTime};
use ring::digest::{digest, SHA256};
use slot_store::Cart;
use slot_ui::CartFace;

const MAGIC: &[u8;8] = b"SLOTCF02";
// The tallest cart (the Game Boy Camera) on a 1080-pixel panel is 3.5 MB,
// a plain Game Boy one 2.1 MB: at 2 MB they were drawn again every time.
const MAX_FACE_BYTES: usize = 8 * 1024 * 1024;
// Room for a whole library's faces (3.2 perf: 400 faces were a shelf or
// two, and the rest were drawn again from their labels each time).
const MAX_DISK_BYTES: u64 = 320 * 1024 * 1024;
const MAX_DISK_FILES: usize = 3000;

pub(crate) struct DiskCache {
    dir: PathBuf,
    /// The biggest picture kept: a cart face, or the cold renderer's
    /// full-screen bezels (2.5 MB on a 960x640 panel, never kept at 2 MB).
    max_face: usize,
}

/// The cold renderer's biggest picture: a bezel on a 1920x1080 panel.
const MAX_START_PICTURE_BYTES: usize = 16 * 1024 * 1024;
/// Whether [bytes] of RGBA fit a face whose logical size is [w] x [h]: one
/// texel per point, or more on a dense panel (the KPA's 4:3 density: the
/// cart shadows were never kept, 3.4.0-beta3), within [max].
fn face_size_fits(w: u32, h: u32, bytes: usize, max: usize) -> bool {
    let logical = (w as u64).saturating_mul(h as u64).saturating_mul(4);
    w > 0 && h > 0 && bytes.is_multiple_of(4) && bytes as u64 >= logical && (4..=max).contains(&bytes)
}

impl DiskCache {
    pub fn new(root: &Path) -> Self {
        Self {
            dir: root.join("Cache").join("cartridge-faces-qa102"),
            max_face: MAX_FACE_BYTES,
        }
    }
    /// A cache of other pictures in [dir] (the cold renderer's, beta42).
    pub fn at(dir: PathBuf) -> Self {
        Self { dir, max_face: MAX_START_PICTURE_BYTES }
    }
    pub fn key(&self, cart: &Cart) -> String {
        // Rust Cart debug covers URI, platform, name, code, label and shell.
        // The revision invalidates old faces when rendering algorithms change.
        let mut input = format!("KONKR-cart-r102-v9-edge:{cart:?}").into_bytes();
        // The 3.0 systems' carts are drawn anew once their materials change
        // (3.0.0-materials2); the other systems keep their faces.
        use slot_store::Platform::*;
        if matches!(cart.platform, Sms | Gg | Ngp | Ws | Lynx | Pokemini) {
            input.extend_from_slice(b"materials-3");
        }
        // 3.0's home shells (SNES, Mega Drive, the NES back to 2.5's, the
        // Master System's cleaned corners): drawn anew once (3.0.0-rc6).
        if matches!(cart.platform, Nes | Snes | Md | Sms) {
            input.extend_from_slice(b"shells-rc6");
        }
        // The Game Boy family's bigger carts (3.5.0), and the strip or logo
        // kept beside their label.
        let mut beside = None;
        if let slot_ui::Body::Special(mould) = slot_ui::body_of(cart) {
            input.extend_from_slice(format!("special-1 {mould:?}").as_bytes());
            beside = cart.label.as_deref().and_then(slot_ui::beside_label);
        }
        // A cart with no label is written by hand since 2.4.1: its old face
        // (a printed text label) is drawn again, the others are kept.
        if cart.label.as_deref().is_none_or(|label| fs::metadata(label).is_err()) {
            input.extend_from_slice(b"hand-1");
        }
        for path in [Some(cart.rom.as_path()), cart.label.as_deref(), beside.as_deref()].into_iter().flatten() {
            if let Ok(metadata)=fs::metadata(path) {
                input.extend_from_slice(&metadata.len().to_le_bytes());
                if let Ok(time)=metadata.modified().and_then(|m|
                    m.duration_since(SystemTime::UNIX_EPOCH)
                        .map_err(io::Error::other))
                {
                    input.extend_from_slice(&time.as_nanos().to_le_bytes());
                }
            }
        }
        let hash=digest(&SHA256,&input);
        hash.as_ref().iter().map(|b|format!("{b:02x}")).collect()
    }
    fn path(&self, key: &str) -> PathBuf { self.dir.join(format!("{key}.rgba.lz4")) }
    pub fn read(&self, key: &str) -> Option<CartFace> {
        let path=self.path(key);
        if fs::metadata(&path).ok()?.len() > self.max_face as u64 + 64 {
            return None;
        }
        let data=fs::read(path).ok()?;
        if data.len()<20 || &data[..8]!=MAGIC {return None;}
        let w=u32::from_le_bytes(data[8..12].try_into().ok()?);
        let h=u32::from_le_bytes(data[12..16].try_into().ok()?);
        let size=u32::from_le_bytes(data[16..20].try_into().ok()?) as usize;
        if !face_size_fits(w, h, size, self.max_face) {return None;}
        let expected=size;
        let rgba=lz4_flex::decompress_size_prepended(&data[16..]).ok()?;
        if rgba.len()!=expected{return None;}
        // Used now: trim() lets the faces used longest ago go first, not
        // the ones written first (3.2 perf). Best effort.
        if let Ok(file)=fs::File::options().write(true).open(self.path(key)) {
            let _=file.set_modified(SystemTime::now());
        }
        Some(CartFace {rgba,w,h})
    }
    /// A face for [key] is kept (not read: the whole-library fill skips it).
    pub fn contains(&self, key: &str) -> bool { self.path(key).is_file() }
    pub fn write(&self, key:&str, face:&CartFace) -> io::Result<()> {
        if !face_size_fits(face.w, face.h, face.rgba.len(), self.max_face) {
            return Err(io::Error::new(io::ErrorKind::InvalidData,"bad face pixels"));
        }
        fs::create_dir_all(&self.dir)?;
        let target=self.path(key);
        let temporary=self.dir.join(format!("{key}.tmp"));
        let packed=lz4_flex::compress_prepend_size(&face.rgba);
        let mut file=fs::File::create(&temporary)?;
        file.write_all(MAGIC)?;
        file.write_all(&face.w.to_le_bytes())?;
        file.write_all(&face.h.to_le_bytes())?;
        file.write_all(&packed)?;
        drop(file);
        if let Err(e)=fs::rename(&temporary,&target) {
            let _=fs::remove_file(&temporary);
            return Err(e);
        }
        Ok(())
    }
    /// Eviction is off the render/GLES thread; touch only this cache's files.
    pub fn trim(&self) {
        let Ok(files)=fs::read_dir(&self.dir) else {return};
        let mut entries=Vec::new();
        let mut bytes=0u64;
        for file in files.flatten() {
            if !file.file_name().to_string_lossy().ends_with(".rgba.lz4") {continue}
            let Ok(meta)=file.metadata() else {continue};
            if !meta.is_file() {continue}
            bytes=bytes.saturating_add(meta.len());
            entries.push((file.path(),meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),meta.len()));
        }
        if entries.len()<=MAX_DISK_FILES && bytes<=MAX_DISK_BYTES {return}
        entries.sort_by_key(|entry|entry.1);
        let mut count=entries.len();
        for (path,_,size) in entries {
            if count<=MAX_DISK_FILES && bytes<=MAX_DISK_BYTES {break}
            if fs::remove_file(path).is_ok() {
                count-=1;
                bytes=bytes.saturating_sub(size);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Cart {
        Cart {
            platform:slot_store::Platform::Gba,
            stem:"Metroid Fusion".into(),
            title:"Metroid Fusion".into(),
            code:"AMTE".into(),
            rom:"content://roms/metroid.gba".into(),
            shell:None, battery: false,label:None,
        }
    }
    #[test]
    fn cache_roundtrip_and_invalid_keys() {
        let root=std::env::temp_dir().join(format!("slot-cart-qa102-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let cache=DiskCache::new(&root);
        let cart=sample();
        let key=cache.key(&cart);
        let face=CartFace {rgba:vec![1,2,3,255,4,5,6,200],w:2,h:1};
        cache.write(&key,&face).unwrap();
        let restored=cache.read(&key).unwrap();
        assert_eq!((restored.w,restored.h,restored.rgba),(2,1,face.rgba.clone()));
        let mut renamed=sample();renamed.stem.push('!');
        assert_ne!(cache.key(&renamed),key);
        let mut shell=sample();shell.code="BPRE".into();
        assert_ne!(cache.key(&shell),key);
        assert!(cache.read(&cache.key(&renamed)).is_none());
        fs::write(cache.path(&key),b"broken").unwrap();
        assert!(cache.read(&key).is_none());
        fs::remove_dir_all(root).unwrap();
    }
    /// They were over the limit: drawn again each time the shelf came back.
    #[test]
    fn a_game_boy_carts_face_is_kept_on_a_1080_panel() {
        let root=std::env::temp_dir().join(format!("slot-cart-1080-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let cache=DiskCache::at(root.clone());
        slot_ui::density::with_scale(2.25, || for body in [slot_ui::Body::Gb(slot_ui::GbShell::Notched),
            slot_ui::Body::Special(slot_ui::Special::GbCamera)] {
            let (w,h)=slot_ui::body_box(body);
            let face=CartFace {rgba:vec![9;(slot_ui::density::px(w)*slot_ui::density::px(h)*4) as usize],w,h};
            let key=format!("{w}x{h}");
            cache.write(&key,&face).unwrap();
            assert_eq!(cache.read(&key).map(|f|f.rgba.len()),Some(face.rgba.len()),"{body:?}");
        });
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_dense_face_is_kept_and_read_back() {
        let root=std::env::temp_dir().join(format!("slot-cart-dense-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let cache=DiskCache::at(root.clone());
        // 3 x 2 points drawn at 4:3, as on the KPA's panel: 4 x 3 texels.
        let face=CartFace {rgba:(0..48).collect(),w:3,h:2};
        cache.write("dense",&face).unwrap();
        let back=cache.read("dense").unwrap();
        assert_eq!((back.w,back.h,back.rgba),(3,2,face.rgba));
        assert!(cache.write("short",&CartFace {rgba:vec![0;20],w:3,h:2}).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn corrupt_large_length_never_allocates() {
        let root=std::env::temp_dir().join(format!("slot-cart-bad-qa102-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let cache=DiskCache::new(&root);
        fs::create_dir_all(&cache.dir).unwrap();
        let key="bad";
        let mut payload=MAGIC.to_vec();
        payload.extend_from_slice(&u32::MAX.to_le_bytes());
        payload.extend_from_slice(&u32::MAX.to_le_bytes());
        payload.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(cache.path(key),payload).unwrap();
        assert!(cache.read(key).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
