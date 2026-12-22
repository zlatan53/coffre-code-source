use super::*;

const LIGHT: Kdf = Kdf {
    memory_kib: 64,
    passes: 1,
};
const PW: &str = "girafe-violette-42";

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "coffre-test-{}",
            crypto::hex(&crypto::random::<8>().unwrap())
        ));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn all_bytes(dir: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        out.extend(e.file_name().to_string_lossy().bytes());
        if e.path().is_dir() {
            out.extend(all_bytes(&e.path()));
        } else if e.file_name() != LOCK {
            out.extend(fs::read(e.path()).unwrap());
        }
    }
    out
}

fn filled(dir: &Path) -> (Vault, Zeroizing<String>, String) {
    let (mut v, code) = Vault::create(dir, PW, LIGHT).unwrap();
    let mut l = Login::default();
    l.title = "SITE-SECRET".into();
    l.password = "MDP-SECRET".into();
    v.save_login(l).unwrap();
    let item = v
        .store()
        .put(
            Kind::Document,
            "passeport.pdf",
            b"CONTENU-SECRET",
            Some(b"MINIATURE-SECRET"),
        )
        .unwrap();
    let id = item.id.clone();
    v.add_items(vec![item]).unwrap();
    (v, code, id)
}

#[test]
fn nothing_readable_on_disk() {
    let t = Tmp::new();
    let _v = filled(&t.0);
    let raw = all_bytes(&t.0);
    for s in [
        "SITE-SECRET",
        "MDP-SECRET",
        "passeport",
        "CONTENU-SECRET",
        "MINIATURE-SECRET",
        PW,
    ] {
        assert!(
            !raw.windows(s.len()).any(|w| w == s.as_bytes()),
            "{s} est lisible sur le disque"
        );
    }
}

#[test]
fn reopen_with_password_only() {
    let t = Tmp::new();
    let (v, _, id) = filled(&t.0);
    drop(v);
    assert!(Vault::unlock(&t.0, "mauvais-mot-de-passe", LIGHT).is_err());
    let v = Vault::unlock(&t.0, PW, LIGHT).unwrap();
    assert_eq!(v.index().logins[0].password, "MDP-SECRET");
    assert_eq!(&**v.store().read(&id).unwrap(), b"CONTENU-SECRET");
}

#[test]
fn recovery_then_new_password() {
    let t = Tmp::new();
    let (v, code, id) = filled(&t.0);
    drop(v);
    let sloppy = code
        .to_lowercase()
        .replace('-', " ")
        .replace('0', "o")
        .replace('1', "l");
    let mut v = Vault::unlock_with_recovery(&t.0, &sloppy, LIGHT).unwrap();
    v.set_password("un-nouveau-mot-de-passe").unwrap();
    drop(v);
    assert!(Vault::unlock(&t.0, PW, LIGHT).is_err());
    let mut v = Vault::unlock(&t.0, "un-nouveau-mot-de-passe", LIGHT).unwrap();
    assert!(v.store().read(&id).is_ok());
    let new_code = v.renew_recovery().unwrap();
    drop(v);
    assert!(Vault::unlock_with_recovery(&t.0, &code, LIGHT).is_err());
    assert!(Vault::unlock_with_recovery(&t.0, &new_code, LIGHT).is_ok());
}

#[test]
fn tampering_and_swapping_are_detected() {
    let t = Tmp::new();
    let (mut v, _, id) = filled(&t.0);
    let other = v.store().put(Kind::Document, "b", b"autre", None).unwrap();
    let oid = other.id.clone();
    v.add_items(vec![other]).unwrap();
    let good = fs::read(v.store().blob(&id)).unwrap();
    fs::copy(v.store().blob(&oid), v.store().blob(&id)).unwrap();
    assert!(
        v.store().read(&id).is_err(),
        "échange de fichiers non détecté"
    );
    let mut bad = good;
    *bad.last_mut().unwrap() ^= 1;
    fs::write(v.store().blob(&id), bad).unwrap();
    assert!(v.store().read(&id).is_err(), "modification non détectée");
}

#[test]
fn backup_and_restore() {
    let (t, usb, back) = (Tmp::new(), Tmp::new(), Tmp::new());
    let (v, code, id) = filled(&t.0);
    let saved = v.store().backup(&usb.0, "sauvegarde").unwrap();
    assert!(
        v.store().backup(&usb.0, "sauvegarde").is_err(),
        "écraserait une sauvegarde"
    );
    assert!(v.store().backup(&t.0, "dedans").is_err());
    restore(&saved, &back.0).unwrap();
    assert!(restore(&saved, &back.0).is_err(), "écraserait un coffre");
    let r = Vault::unlock(&back.0, PW, LIGHT).unwrap();
    assert_eq!(&**r.store().read(&id).unwrap(), b"CONTENU-SECRET");
    assert_eq!(&**r.store().read_thumb(&id).unwrap(), b"MINIATURE-SECRET");
    drop(r);
    assert!(Vault::unlock_with_recovery(&back.0, &code, LIGHT).is_ok());
}

#[test]
fn damaged_vault_gives_no_backup() {
    let (t, usb) = (Tmp::new(), Tmp::new());
    let (v, _, id) = filled(&t.0);
    fs::write(v.store().blob(&id), b"abime").unwrap();
    assert!(v.store().backup(&usb.0, "s").is_err());
    assert!(!usb.0.join("s").exists());
}

#[test]
fn one_window_at_a_time_and_no_overwrite() {
    let t = Tmp::new();
    let (v, ..) = filled(&t.0);
    assert!(Vault::unlock(&t.0, PW, LIGHT).is_err());
    drop(v);
    assert!(Vault::create(&t.0, PW, LIGHT).is_err());
    assert!(Vault::unlock(&t.0, PW, LIGHT).is_ok());
}

#[test]
fn removed_file_leaves_the_disk() {
    let t = Tmp::new();
    let (mut v, _, id) = filled(&t.0);
    v.remove_item(&id).unwrap();
    assert_eq!(fs::read_dir(t.0.join(BLOBS)).unwrap().count(), 0);
}

#[test]
fn short_master_password_refused() {
    let t = Tmp::new();
    assert!(Vault::create(&t.0, "court", LIGHT).is_err());
    assert!(!exists(&t.0));
}

#[test]
fn generated_passwords() {
    let a = generate_password(20, true).unwrap();
    assert_eq!(a.len(), 20);
    assert_ne!(*a, *generate_password(20, true).unwrap());
    assert!(
        generate_password(30, false)
            .unwrap()
            .chars()
            .all(|c| c.is_ascii_alphanumeric())
    );
}

/// Un fichier importé, comme le fait l'appli.
fn moved_in(v: &mut Vault, path: &Path, data: &[u8]) -> Item {
    fs::write(path, data).unwrap();
    let mut item = v.store().put(Kind::Document, "contrat.pdf", data, None).unwrap();
    item.origin = Some(path.to_str().unwrap().into());
    item.modified = Some(1_600_000_000_000);
    v.add_items(vec![item.clone()]).unwrap();
    item
}

#[test]
fn file_moves_in_and_back_to_its_place() {
    let (t, docs) = (Tmp::new(), Tmp::new());
    let (mut v, _) = Vault::create(&t.0, PW, LIGHT).unwrap();
    let folder = docs.0.join("Papiers");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("contrat.pdf");
    let item = moved_in(&mut v, &path, b"original");
    v.store().retire_original(&item).unwrap();
    assert!(!path.exists());
    // Même si le dossier a été supprimé entre-temps.
    fs::remove_dir(&folder).unwrap();
    assert_eq!(v.store().write_out(&item, &path).unwrap(), path);
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(to_millis(fs::metadata(&path).unwrap().modified().unwrap()), item.modified);
}

#[test]
fn original_is_kept_when_anything_is_wrong() {
    let (t, docs) = (Tmp::new(), Tmp::new());
    let (mut v, _) = Vault::create(&t.0, PW, LIGHT).unwrap();
    let path = docs.0.join("a.pdf");
    let item = moved_in(&mut v, &path, b"original");
    fs::write(&path, b"modifie entre-temps").unwrap();
    assert!(v.store().retire_original(&item).is_err());
    assert!(path.exists());
    fs::write(&path, b"original").unwrap();
    fs::write(v.store().blob(&item.id), b"abime").unwrap();
    assert!(v.store().retire_original(&item).is_err());
    assert!(path.exists());
    assert!(v.store().write_out(&item, &docs.0.join("b.pdf")).is_err());
    assert!(!docs.0.join("b.pdf").exists());
}

#[test]
fn putting_back_never_overwrites() {
    let (t, docs) = (Tmp::new(), Tmp::new());
    let (mut v, _) = Vault::create(&t.0, PW, LIGHT).unwrap();
    let path = docs.0.join("a.pdf");
    let item = moved_in(&mut v, &path, b"original");
    fs::write(&path, b"un autre fichier").unwrap();
    assert_eq!(v.store().write_out(&item, &path).unwrap(), docs.0.join("a (2).pdf"));
    assert_eq!(fs::read(&path).unwrap(), b"un autre fichier");
}

#[test]
fn vault_refuses_its_own_files() {
    let t = Tmp::new();
    let (v, _) = Vault::create(&t.0, PW, LIGHT).unwrap();
    assert!(v.store().owns(&t.0.join(INDEX)));
    assert!(!v.store().owns(&std::env::temp_dir()));
}

#[test]
fn vaults_from_version_0_1_still_open() {
    let t = Tmp::new();
    let (v, ..) = filled(&t.0);
    // L'index tel que la 0.1 l'écrivait : sans origin, modified ni last_backup.
    let mut json = serde_json::to_value(v.index()).unwrap();
    json.as_object_mut().unwrap().remove("last_backup");
    for i in json["items"].as_array_mut().unwrap() {
        i.as_object_mut().unwrap().remove("origin");
        i.as_object_mut().unwrap().remove("modified");
    }
    let sealed = crypto::seal(&v.store().key, "index", &serde_json::to_vec(&json).unwrap()).unwrap();
    fs::write(t.0.join(INDEX), sealed).unwrap();
    drop(v);
    let v = Vault::unlock(&t.0, PW, LIGHT).unwrap();
    assert_eq!(v.index().items[0].name, "passeport.pdf");
    assert!(v.index().items[0].origin.is_none());
}
