# Coffre

Coffre local pour Windows : mots de passe, photos et documents, chiffrés sur le disque.
Rien ne sort du PC : l'appli ne se connecte jamais à Internet.

## Installer

Lancer `CoffreSetup.exe`. Pas besoin de droits administrateur. L'installateur n'est pas signé par
un certificat payant : Windows peut afficher « Windows a protégé votre ordinateur »
(Informations complémentaires, puis Exécuter quand même).

Désinstaller (Paramètres de Windows, Applications installées) ne touche pas au coffre : les fichiers
restent chiffrés dans `%USERPROFILE%\Coffre`.

## Compiler soi-même

Pour ne pas dépendre de l'installateur tout fait. Il faut Windows 10 ou 11, plusieurs Go libres et un peu de patience.

1. Installer les outils, une seule fois, dans PowerShell (Rust, Git et le compilateur C++ de Microsoft) :

   ```powershell
   winget install -e --id Rustlang.Rustup
   winget install -e --id Git.Git
   winget install -e --id Microsoft.VisualStudio.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```

2. Fermer PowerShell, le rouvrir, puis récupérer le code :

   ```powershell
   git clone https://github.com/zlatan53/coffre-code-source.git
   cd coffre-code-source
   ```

3. Compiler, puis lancer l'installateur obtenu :

   ```powershell
   cargo build --locked --profile dist -p coffre
   Copy-Item target\dist\coffre.exe target\dist\CoffreSetup.exe
   .\target\dist\CoffreSetup.exe
   ```

Si Rust est déjà installé : `rustup update` (version 1.96 au moins). Pour mettre à jour Coffre : `git pull`, puis l'étape 3.

Le « Contrôle intelligent des applications » de Windows 11, s'il est activé, peut aussi bloquer un programme compilé
sur le PC, car il n'est pas signé.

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
