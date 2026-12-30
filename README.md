# Coffre

Coffre local pour Windows : mots de passe, photos et documents, chiffrés sur le disque.
Rien ne sort du PC : l'appli ne se connecte jamais à Internet.

## Installer

Lancer `CoffreSetup.exe`. Pas besoin de droits administrateur. L'installateur n'est pas signé par
un certificat payant : Windows peut afficher « Windows a protégé votre ordinateur »
(Informations complémentaires, puis Exécuter quand même).

Désinstaller (Paramètres de Windows, Applications installées) ne touche pas au coffre : les fichiers
restent chiffrés dans `%USERPROFILE%\Coffre`.

## Développer

- Lancer : `cargo run --release`
- Tests : `cargo test --workspace` (captures d'écran dans `target/captures`)
- Installateur : `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1`
- Essayer sans toucher à son vrai coffre : variable `COFFRE_DIR` ; `COFFRE_ESSAI_INSTALL` fait
  pareil pour l'installation.

`core/` est le moteur (Argon2id + AES-256-GCM), sans interface. `src/` est l'appli egui :
`views/` les écrans, `motion.rs` les animations, `install.rs` l'installation, `autolock.rs` la règle
de verrouillage automatique. Un seul exécutable : nommé `CoffreSetup.exe`, il s'installe.

## Limites

- Aucun audit externe. Un virus actif pendant que le coffre est ouvert peut tout lire.
- « Ouvrir avec Windows » crée une copie en clair, en lecture seule, effacée au verrouillage.
- Ajouter un fichier le **déplace** : l'original est effacé après comparaison avec la copie du coffre.
  « Remettre à sa place » fait l'inverse, sans jamais écraser un fichier existant.
- Effacement simple : un logiciel de récupération peut parfois retrouver un original effacé.
- HEIC et vidéos : stockés, mais sans aperçu. 1 Go maximum par fichier.

## Licence

[GPL-3.0](LICENSE) : tu peux utiliser, modifier et partager ce code ; une version modifiée que tu distribues
doit rester sous la même licence, avec son code source.
