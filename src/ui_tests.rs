//! Pilote la vraie interface (sans fenêtre). Les images vont dans target/captures.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use coffre_core::{Kdf, Kind, Vault};
use eframe::egui::{Key, accesskit::Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use super::App;

const LIGHT: Kdf = Kdf {
    memory_kib: 64,
    passes: 1,
};
const PW: &str = "girafe-violette-42";

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("coffre-ui-{}-{name}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn vault(&self) -> PathBuf {
        self.0.join("coffre")
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type H = Harness<'static, App>;

fn launch(dir: &Path) -> H {
    let dir = dir.to_owned();
    let mut h = Harness::builder()
        .with_size(vec2(1180.0, 760.0))
        .build_eframe(move |cc| App::new(cc, dir, LIGHT));
    h.run_steps(3);
    h
}

fn settle(h: &mut H) {
    let t = Instant::now();
    loop {
        h.run_steps(2);
        let busy = h.state().job.is_some()
            || h.state()
                .session
                .as_ref()
                .is_some_and(|s| s.viewer.as_ref().is_some_and(|v| v.loading.is_some()));
        if !busy {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "bloqué");
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(2);
}

fn click(h: &mut H, label: &str) {
    h.get_all_by_role(Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.ends_with(label))
        })
        .unwrap_or_else(|| panic!("bouton « {label} » absent"))
        .click();
    settle(h);
}

fn write(h: &mut H, label: &str, text: &str) {
    let node = h
        .get_all_by_label(label)
        .find(|n| {
            matches!(
                n.accesskit_node().role(),
                Role::TextInput | Role::PasswordInput
            )
        })
        .unwrap_or_else(|| panic!("champ « {label} » absent"));
    node.focus();
    h.run_steps(1);
    h.event(eframe::egui::Event::Text(text.into()));
    h.run_steps(2);
}

fn shot(h: &mut H, name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/captures");
    fs::create_dir_all(&dir).unwrap();
    h.render()
        .unwrap()
        .save(dir.join(format!("{name}.png")))
        .unwrap();
}

#[test]
fn first_launch_to_saved_password() {
    let t = Tmp::new("creation");
    let mut h = launch(&t.vault());
    shot(&mut h, "1-creation");
    write(&mut h, "Mot de passe maître", PW);
    write(&mut h, "Encore une fois", "autre-chose-du-tout");
    click(&mut h, "Créer le coffre");
    assert!(
        h.state().session.is_none(),
        "mots de passe différents acceptés"
    );
    h.state_mut().form.wipe();
    write(&mut h, "Mot de passe maître", PW);
    write(&mut h, "Encore une fois", PW);
    click(&mut h, "Créer le coffre");
    let code = h.state().code.clone().expect("clé de secours affichée");
    shot(&mut h, "2-cle-de-secours");
    click(&mut h, "C'est noté");
    assert!(h.state().code.is_some(), "confirmation vide acceptée");
    write(
        &mut h,
        "Recopie les 4 derniers caractères",
        &code[code.len() - 4..],
    );
    click(&mut h, "C'est noté");
    assert!(h.state().code.is_none());

    click(&mut h, "Nouveau");
    write(&mut h, "Nom", "Discord");
    write(&mut h, "Identifiant", "moi@exemple.fr");
    click(&mut h, "Générer");
    shot(&mut h, "3-mots-de-passe");
    click(&mut h, "Enregistrer");
    shot(&mut h, "3b-fiche");
    click(&mut h, "Verrouiller");
    assert!(h.state().session.is_none());
    drop(h);
    let v = Vault::unlock(&t.vault(), PW, LIGHT).unwrap();
    assert_eq!(v.index().logins.len(), 1);
    assert_eq!(v.index().logins[0].title, "Discord");
    assert_eq!(v.index().logins[0].password.len(), 20);
    drop(v);
    assert!(Vault::unlock_with_recovery(&t.vault(), &code, LIGHT).is_ok());
}

#[test]
fn wrong_password_then_enter_key() {
    let t = Tmp::new("ouverture");
    drop(Vault::create(&t.vault(), PW, LIGHT).unwrap());
    let mut h = launch(&t.vault());
    write(&mut h, "Mot de passe maître", "pas-le-bon-mot-de-passe");
    click(&mut h, "Ouvrir");
    assert!(h.state().session.is_none());
    shot(&mut h, "4-mauvais-mot-de-passe");
    write(&mut h, "Mot de passe maître", PW);
    shot(&mut h, "4c-mot-de-passe-tape");
    h.key_press(Key::Enter);
    settle(&mut h);
    assert!(h.state().session.is_some());
}

#[test]
fn recovery_forces_new_password() {
    let t = Tmp::new("secours");
    let (v, code) = Vault::create(&t.vault(), PW, LIGHT).unwrap();
    drop(v);
    let mut h = launch(&t.vault());
    h.get_by_label("Mot de passe oublié").click();
    h.run_steps(2);
    write(&mut h, "Clé de secours", &code);
    click(&mut h, "Ouvrir");
    write(&mut h, "Nouveau mot de passe maître", "cactus-orange-77");
    write(&mut h, "Encore une fois", "cactus-orange-77");
    click(&mut h, "Changer le mot de passe");
    click(&mut h, "Verrouiller");
    drop(h);
    assert!(Vault::unlock(&t.vault(), "cactus-orange-77", LIGHT).is_ok());
}

#[test]
fn autolock_keeps_the_draft_and_wipes_open_copies() {
    let t = Tmp::new("verrou");
    drop(Vault::create(&t.vault(), PW, LIGHT).unwrap());
    let mut h = launch(&t.vault());
    write(&mut h, "Mot de passe maître", PW);
    click(&mut h, "Ouvrir");
    click(&mut h, "Nouveau");
    write(&mut h, "Nom", "Banque");
    let copy = t.vault().join("ouverts/x");
    fs::create_dir_all(&copy).unwrap();
    fs::write(copy.join("clair.pdf"), b"secret").unwrap();
    h.run_steps(2);
    assert!(h.state().session.is_some());
    h.state_mut().last_action = Instant::now() - Duration::from_secs(3600);
    h.run_steps(2);
    assert!(h.state().session.is_none(), "pas verrouillé");
    assert!(!t.vault().join("ouverts").exists());
    drop(h);
    let v = Vault::unlock(&t.vault(), PW, LIGHT).unwrap();
    assert_eq!(v.index().logins[0].title, "Banque (brouillon)");
}

#[test]
fn settings_change_password_and_recovery_code() {
    let t = Tmp::new("reglages");
    let (v, old_code) = Vault::create(&t.vault(), PW, LIGHT).unwrap();
    drop(v);
    let mut h = launch(&t.vault());
    write(&mut h, "Mot de passe maître", PW);
    click(&mut h, "Ouvrir");
    click(&mut h, "Réglages");
    shot(&mut h, "9-reglages");
    click(&mut h, "Changer");
    shot(&mut h, "10-changer-mot-de-passe");
    write(&mut h, "Mot de passe actuel", "pas-le-bon-du-tout");
    write(&mut h, "Nouveau mot de passe maître", "cactus-orange-77");
    write(&mut h, "Encore une fois", "cactus-orange-77");
    click(&mut h, "Changer le mot de passe");
    assert!(
        h.state().toast.as_ref().unwrap().1,
        "mauvais mot de passe actuel accepté"
    );
    h.state_mut().form.current = PW.into();
    click(&mut h, "Changer le mot de passe");
    click(&mut h, "Renouveler");
    write(&mut h, "Mot de passe actuel", "cactus-orange-77");
    click(&mut h, "Créer la nouvelle clé");
    let code = h.state().code.clone().expect("nouvelle clé affichée");
    drop(h);
    assert!(Vault::unlock(&t.vault(), PW, LIGHT).is_err());
    assert!(Vault::unlock(&t.vault(), "cactus-orange-77", LIGHT).is_ok());
    assert!(Vault::unlock_with_recovery(&t.vault(), &old_code, LIGHT).is_err());
    assert!(Vault::unlock_with_recovery(&t.vault(), &code, LIGHT).is_ok());
}

fn unlocked(t: &Tmp) -> H {
    drop(Vault::create(&t.vault(), PW, LIGHT).unwrap());
    let mut h = launch(&t.vault());
    write(&mut h, "Mot de passe maître", PW);
    click(&mut h, "Ouvrir");
    h
}

fn import(h: &mut H, kind: Kind, paths: Vec<PathBuf>) {
    let ctx = h.ctx.clone();
    h.state_mut().import(&ctx, kind, paths);
    settle(h);
}

fn items(h: &H) -> Vec<coffre_core::Item> {
    h.state().session.as_ref().unwrap().vault.index().items.clone()
}

fn failed(h: &H) -> bool {
    h.state().toast.as_ref().is_some_and(|t| t.1)
}

#[test]
fn photos_move_in_and_come_back() {
    let t = Tmp::new("photos");
    let sky: [[f32; 3]; 7] = [
        [250., 170., 110.], [90., 150., 220.], [230., 120., 130.], [120., 190., 180.],
        [240., 200., 120.], [110., 110., 190.], [200., 140., 200.],
    ];
    let mut paths = Vec::new();
    for (n, c) in sky.iter().enumerate() {
        let p = t.0.join(format!("vacances-{n}.png"));
        let (w, hgt) = if n % 3 == 1 { (600, 900) } else { (1200, 800) };
        image::RgbImage::from_fn(w, hgt, |x, y| {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / hgt as f32);
            let hill = 0.62 + 0.12 * (fx * 7.0 + n as f32).sin() + 0.04 * (fx * 19.0).sin();
            let k = if fy > hill { 0.32 } else { 0.65 + 0.45 * fy };
            image::Rgb(c.map(|v| (v * k).min(255.0) as u8))
        })
        .save(&p)
        .unwrap();
        let day = std::time::UNIX_EPOCH + Duration::from_secs(1_790_000_000 - n as u64 / 4 * 86_400 * 40);
        fs::File::options().write(true).open(&p).unwrap().set_modified(day).unwrap();
        paths.push(p);
    }
    paths.push(t.0.join("plage.mp4"));
    fs::write(&paths[7], b"pas une image").unwrap();
    let original = fs::read(&paths[0]).unwrap();
    let date = fs::metadata(&paths[0]).unwrap().modified().unwrap();

    let mut h = unlocked(&t);
    click(&mut h, "Photos");
    shot(&mut h, "4b-photos-vide");
    import(&mut h, Kind::Photo, paths.clone());
    assert!(!failed(&h));
    assert_eq!(items(&h).len(), 8);
    assert!(paths.iter().all(|p| !p.exists()), "un original est encore visible");
    shot(&mut h, "5-photos");
    click(&mut h, "vacances-0.png");
    assert!(h.state().session.as_ref().unwrap().viewer.as_ref().unwrap().image.is_some());
    shot(&mut h, "6-photo-en-grand");
    click(&mut h, "Suivante");
    click(&mut h, "Précédente");
    click(&mut h, "Remettre à sa place");
    assert_eq!(items(&h).len(), 7);
    assert_eq!(fs::read(&paths[0]).unwrap(), original);
    assert_eq!(fs::metadata(&paths[0]).unwrap().modified().unwrap(), date);
}

#[test]
fn documents_expiry_and_delete() {
    let t = Tmp::new("documents");
    let mut docs = Vec::new();
    for n in ["passeport.pdf", "contrat-location.docx", "budget-2026.xlsx", "facture-pc.pdf"] {
        let p = t.0.join(n);
        fs::write(&p, n.repeat(9000)).unwrap();
        docs.push(p);
    }
    let mut h = unlocked(&t);
    click(&mut h, "Documents");
    import(&mut h, Kind::Document, docs.clone());
    assert!(docs.iter().all(|p| !p.exists()));
    import(&mut h, Kind::Document, vec![t.0.join("absent.pdf"), t.vault().join("index.bin")]);
    assert!(failed(&h), "fichier absent ou fichier du coffre accepté");
    assert!(t.vault().join("index.bin").exists());
    assert_eq!(items(&h).len(), 4);

    for (i, cat, days) in [(0, "Identité", 12), (1, "Logement", 400), (3, "Factures", 0)] {
        let mut item = items(&h)[i].clone();
        item.category = cat.into();
        item.expires = (days > 0).then(|| {
            (chrono::Local::now() + chrono::Duration::days(days)).format("%Y-%m-%d").to_string()
        });
        h.state_mut().session.as_mut().unwrap().vault.add_items(vec![item]).unwrap();
    }
    h.state_mut().toast = None;
    h.run_steps(3);
    shot(&mut h, "7-documents");
    click(&mut h, "passeport.pdf");
    shot(&mut h, "7b-document-choisi");
    write(&mut h, "Nom", " (moi)");
    click(&mut h, "contrat-location.docx");
    assert_eq!(items(&h)[0].name, "passeport.pdf (moi).pdf");
    write(&mut h, "Date d'expiration (jj/mm/aaaa)", "n'importe quoi");
    click(&mut h, "budget-2026.xlsx");
    assert!(failed(&h), "date invalide acceptée");
    h.state_mut().session.as_mut().unwrap().edit = None;
    click(&mut h, "Trier par nom");
    click(&mut h, "(moi).pdf");
    click(&mut h, "Supprimer");
    shot(&mut h, "8-suppression");
    click(&mut h, "Supprimer définitivement");
    assert_eq!(items(&h).len(), 3);
    assert!(!docs[0].exists());
}

#[test]
fn files_from_version_0_1_are_completed_not_duplicated() {
    let t = Tmp::new("ancien");
    let p = t.0.join("bail.pdf");
    fs::write(&p, b"contenu").unwrap();
    let (mut v, _) = Vault::create(&t.vault(), PW, LIGHT).unwrap();
    let old = v.store().put(Kind::Document, "bail.pdf", b"contenu", None).unwrap();
    v.add_items(vec![old.clone()]).unwrap();
    drop(v);
    let mut h = launch(&t.vault());
    write(&mut h, "Mot de passe maître", PW);
    click(&mut h, "Ouvrir");
    click(&mut h, "Documents");
    import(&mut h, Kind::Document, vec![p.clone()]);
    assert_eq!(items(&h).len(), 1);
    assert_eq!(items(&h)[0].id, old.id);
    assert!(!p.exists());
    click(&mut h, "bail.pdf");
    click(&mut h, "Remettre à sa place");
    assert_eq!(fs::read(&p).unwrap(), b"contenu");
    assert!(items(&h).is_empty());
}

#[test]
fn read_only_copies_are_wiped() {
    let t = Tmp::new("copies");
    let copy = t.0.join("ouverts/abc");
    fs::create_dir_all(&copy).unwrap();
    let f = copy.join("a.pdf");
    fs::write(&f, b"clair").unwrap();
    let mut p = fs::metadata(&f).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&f, p).unwrap();
    assert!(crate::files::wipe_opened(&t.0));
    assert!(!t.0.join("ouverts").exists());
}

#[test]
fn password_list_and_door() {
    let t = Tmp::new("liste");
    let (mut v, _) = Vault::create(&t.vault(), PW, LIGHT).unwrap();
    for (title, user, pass, url, notes) in [
        ("Discord", "camille", "hLET+wA&hjq@@vULD9q#", "discord.com", "Codes de secours dans l'enveloppe du bureau."),
        ("Steam", "camille_42", "soleil12", "store.steampowered.com", ""),
        ("Impôts", "2 84 11 75", "k9#Vx!pQ2zLm7&Rt", "impots.gouv.fr", ""),
        ("Box internet", "admin", "soleil12", "192.168.1.1", ""),
        ("GitHub", "camille@exemple.fr", "Zr7$wq!Lx0Pn@4Tc", "github.com", ""),
        ("Spotify", "camille@exemple.fr", "yT5&nB8*qW1!eR3^", "spotify.com", ""),
        ("SNCF Connect", "camille@exemple.fr", "aS9(dF4)gH7=jK2?", "sncf-connect.com", ""),
    ] {
        let mut l = coffre_core::Login::default();
        (l.title, l.username, l.password) = (title.into(), user.into(), pass.into());
        (l.url, l.notes) = (url.into(), notes.into());
        v.save_login(l).unwrap();
    }
    drop(v);
    // Images lentes, pour attraper la porte en train de s'ouvrir.
    let dir = t.vault();
    let mut h = Harness::builder()
        .with_size(vec2(1180.0, 760.0))
        .with_step_dt(0.06)
        .build_eframe(move |cc| App::new(cc, dir, LIGHT));
    h.run_steps(3);
    write(&mut h, "Mot de passe maître", PW);
    h.key_press(Key::Enter);
    while h.state().session.is_none() {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(4);
    shot(&mut h, "0-porte");
    h.run_steps(12);
    click(&mut h, "Discord");
    click(&mut h, "Copier le mot de passe");
    shot(&mut h, "3c-liste");
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().session.as_ref().unwrap().draft.as_ref().unwrap().title, "GitHub");
    click(&mut h, "Steam");
    shot(&mut h, "3d-faible");
}

/// Images prises en plein mouvement, et retour au calme ensuite.
#[test]
fn animations_play_then_stop() {
    let t = Tmp::new("animations");
    drop(Vault::create(&t.vault(), PW, LIGHT).unwrap());
    let dir = t.vault();
    let mut h = Harness::builder()
        .with_size(vec2(1180.0, 760.0))
        .with_step_dt(0.03)
        .build_eframe(move |cc| App::new(cc, dir, LIGHT));
    h.run_steps(5);
    shot(&mut h, "a1-jointure");
    write(&mut h, "Mot de passe maître", "pas le bon du tout");
    h.key_press(Key::Enter);
    while h.state().toast.is_none() {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
    shot(&mut h, "a2-refus");
    write(&mut h, "Mot de passe maître", PW);
    h.key_press(Key::Enter);
    settle(&mut h);
    let photos = (0..9).map(|n| {
        let p = t.0.join(format!("p{n}.png"));
        let img = image::RgbImage::from_fn(900, if n % 3 == 1 { 1200 } else { 600 }, |x, y| {
            image::Rgb([(60 + n * 20) as u8, (x / 6) as u8, (y / 6) as u8])
        });
        img.save(&p).unwrap();
        p
    });
    let photos: Vec<_> = photos.collect();
    let ctx = h.ctx.clone();
    h.state_mut().import(&ctx, Kind::Photo, photos);
    settle(&mut h);
    settle(&mut h);
    let tab = |h: &mut H, name: &str| h.get_by_role_and_label(Role::Button, name).click();
    tab(&mut h, "Photos");
    h.run_steps(5);
    shot(&mut h, "a3-vague");
    h.run_steps(30);
    tab(&mut h, "p7.png");
    h.run_steps(4);
    shot(&mut h, "a4-agrandissement");
    settle(&mut h);
    h.run_steps(60);
    let causes = h.ctx.repaint_causes();
    assert!(!h.ctx.has_requested_repaint(), "redessine sans fin : {causes:?}");
}
