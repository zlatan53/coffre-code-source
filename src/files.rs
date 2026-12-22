//! Import, aperçus et copies temporaires.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result, bail};
use coffre_core::{Item, Kind, MAX_FILE, Store, to_millis};
use eframe::egui::ColorImage;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

const OPENED: &str = "ouverts";

/// Décode en respectant l'orientation des photos de téléphone.
fn decode(data: &[u8]) -> Result<DynamicImage> {
    let mut d = ImageReader::new(Cursor::new(data))
        .with_guessed_format()?
        .into_decoder()?;
    let o = d.orientation()?;
    let mut img = DynamicImage::from_decoder(d)?;
    img.apply_orientation(o);
    Ok(img)
}

fn thumbnail(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let small = decode(data)?.thumbnail(640, 640).to_rgb8();
    small.write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

pub fn ratio(data: &[u8]) -> Option<f32> {
    let r = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let (w, h) = r.into_dimensions().ok()?;
    Some(w as f32 / h.max(1) as f32)
}

pub fn to_texture(data: &[u8], max: u32) -> Result<ColorImage> {
    let mut img = decode(data)?;
    if img.width() > max || img.height() > max {
        img = img.thumbnail(max, max);
    }
    let img = img.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [img.width() as _, img.height() as _],
        &img,
    ))
}

pub fn import(store: &Store, kind: Kind, path: &Path, known: &[Item]) -> Result<Item> {
    let name = path
        .file_name()
        .context("nom de fichier invalide")?
        .to_string_lossy()
        .into_owned();
    let run = || {
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            bail!("ce n'est pas un fichier");
        }
        if meta.len() > MAX_FILE {
            bail!("plus de 1 Go");
        }
        if store.owns(path) {
            bail!("ce fichier fait partie du coffre");
        }
        let data = zeroize::Zeroizing::new(fs::read(path)?);
        // Déjà dans le coffre, mais sans emplacement (ajouté avec la 0.1) : on complète sa fiche.
        let same = known.iter().find(|i| {
            i.origin.is_none()
                && i.size == data.len() as u64
                && store.read(&i.id).is_ok_and(|d| *d == *data)
        });
        let mut item = match same {
            Some(i) => i.clone(),
            // Pas une image lisible (PDF, HEIC, vidéo…) : gardé quand même, sans aperçu.
            None => store.put(kind, &name, &data, thumbnail(&data).ok().as_deref())?,
        };
        // Un chemin impossible à noter exactement : l'original ne sera pas effacé.
        item.origin = std::path::absolute(path)?.to_str().map(Into::into);
        item.modified = meta.modified().ok().and_then(to_millis);
        Ok(item)
    };
    run().with_context(|| name.clone())
}

pub fn looks_like_photo(path: &Path) -> bool {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ["jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "mp4", "mov"].contains(&ext.as_str())
}

/// OneDrive garde ce qu'on efface dans sa corbeille en ligne.
pub fn in_onedrive(path: &str) -> bool {
    path.split(['\\', '/']).any(|p| p.starts_with("OneDrive"))
}

fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim_matches([' ', '.']);
    if s.is_empty() {
        "fichier".into()
    } else {
        s.into()
    }
}

/// Déchiffre une copie temporaire et l'ouvre avec l'appli habituelle de Windows.
pub fn open_outside(store: &Store, dir: &Path, item: &Item) -> Result<()> {
    let folder = dir.join(OPENED).join(&item.id);
    fs::create_dir_all(&folder)?;
    let path = folder.join(safe_name(&item.name));
    if !path.exists() {
        fs::write(&path, &*store.read(&item.id)?)?;
        // Lecture seule : sinon, des modifications disparaîtraient au verrouillage.
        let mut p = fs::metadata(&path)?.permissions();
        p.set_readonly(true);
        fs::set_permissions(&path, p)?;
    }
    opener::open(&path).context("aucune appli pour ouvrir ce fichier")
}

/// `false` si une copie est encore utilisée par une autre appli (on réessaiera au démarrage).
pub fn wipe_opened(dir: &Path) -> bool {
    let root = dir.join(OPENED);
    let Ok(folders) = fs::read_dir(&root) else {
        return true;
    };
    for f in folders.flatten().filter_map(|d| fs::read_dir(d.path()).ok()).flatten().flatten() {
        if let Ok(meta) = f.metadata() {
            let mut p = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(f.path(), p);
        }
    }
    fs::remove_dir_all(root).is_ok()
}

pub fn human_size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} o"),
        1024..1_048_576 => format!("{} Ko", n / 1024),
        _ => format!("{:.1} Mo", n as f64 / 1_048_576.0).replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_cannot_escape() {
        assert_eq!(safe_name("..\\..\\a.pdf"), "_.._a.pdf");
        assert_eq!(safe_name("C:/x?.pdf"), "C__x_.pdf");
        assert_eq!(safe_name(".."), "fichier");
    }
}
