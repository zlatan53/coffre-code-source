//! Les briques de chiffrement. Rien d'inventé ici : Argon2id et AES-256-GCM.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

const NONCE: usize = 12;

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|e| anyhow!("générateur aléatoire indisponible : {e}"))?;
    Ok(out)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> Result<Vec<u8>> {
    if !s.is_ascii() || s.len() % 2 != 0 {
        bail!("donnée illisible");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| anyhow!("donnée illisible")))
        .collect()
}

/// Chiffre : nonce aléatoire + données + signature. `context` n'est pas secret, mais il est
/// vérifié au déchiffrement : on ne peut pas échanger deux fichiers du coffre.
pub fn seal(key: &Key, context: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<NONCE>()?;
    let sealed = Aes256Gcm::new(&(**key).into())
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: plain,
                aad: context.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("échec du chiffrement"))?;
    let mut out = Vec::with_capacity(NONCE + sealed.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Échoue si la clé est mauvaise OU si un seul bit a changé.
pub fn open(key: &Key, context: &str, data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (nonce, sealed) = data
        .split_first_chunk::<NONCE>()
        .ok_or_else(|| anyhow!("fichier chiffré incomplet"))?;
    Aes256Gcm::new(&(**key).into())
        .decrypt(
            &Nonce::from(*nonce),
            Payload {
                msg: sealed,
                aad: context.as_bytes(),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| anyhow!("mauvaise clé ou fichier modifié"))
}

/// Coût d'Argon2id : ce que chaque essai de mot de passe coûte à un voleur.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Kdf {
    pub memory_kib: u32,
    pub passes: u32,
}

impl Default for Kdf {
    fn default() -> Self {
        Self {
            memory_kib: 128 * 1024,
            passes: 3,
        }
    }
}

/// La clé du coffre, elle-même chiffrée par un secret (mot de passe ou clé de secours).
#[derive(Clone, Serialize, Deserialize)]
pub struct Slot {
    kdf: Kdf,
    salt: String,
    wrapped: String,
}

fn derive(secret: &str, salt: &[u8], kdf: Kdf) -> Result<Key> {
    // L'en-tête n'est pas chiffré : une valeur trafiquée ne doit pas saturer la mémoire.
    if kdf.memory_kib > 1024 * 1024 || kdf.passes > 20 {
        bail!("en-tête du coffre invalide");
    }
    let params = argon2::Params::new(kdf.memory_kib, kdf.passes, 1, Some(32))
        .map_err(|e| anyhow!("en-tête du coffre invalide : {e}"))?;
    let mut key = Zeroizing::new([0u8; 32]);
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(secret.as_bytes(), salt, &mut *key)
        .map_err(|e| anyhow!("dérivation de la clé : {e}"))?;
    Ok(key)
}

impl Slot {
    pub fn wrap(key: &Key, secret: &str, context: &str, kdf: Kdf) -> Result<Self> {
        let salt = random::<16>()?;
        let wrapped = seal(&derive(secret, &salt, kdf)?, context, &**key)?;
        Ok(Self {
            kdf,
            salt: hex(&salt),
            wrapped: hex(&wrapped),
        })
    }

    /// `Ok(None)` : mauvais secret.
    pub fn unwrap(&self, secret: &str, context: &str) -> Result<Option<Key>> {
        let kek = derive(secret, &unhex(&self.salt)?, self.kdf)?;
        let Ok(plain) = open(&kek, context, &unhex(&self.wrapped)?) else {
            return Ok(None);
        };
        let mut key = Zeroizing::new([0u8; 32]);
        if plain.len() != key.len() {
            bail!("en-tête du coffre invalide");
        }
        key.copy_from_slice(&plain);
        Ok(Some(key))
    }
}

/// Un index au hasard, sans favoriser aucun caractère (`octet % n` serait biaisé).
fn pick(n: usize) -> Result<usize> {
    let limit = 256 - 256 % n;
    loop {
        let b = random::<1>()?[0] as usize;
        if b < limit {
            return Ok(b % n);
        }
    }
}

/// Sans I, L, O, U : rien à confondre quand on recopie à la main.
const BASE32: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Clé de secours : 160 bits, en 8 groupes de 4.
pub fn recovery_code() -> Result<Zeroizing<String>> {
    let mut s = Zeroizing::new(String::with_capacity(40));
    for i in 0..32 {
        if i > 0 && i % 4 == 0 {
            s.push('-');
        }
        s.push(BASE32[pick(32)?] as char);
    }
    Ok(s)
}

/// Tolère minuscules, espaces, tirets oubliés, et O/0, I/L/1.
pub fn normalize_recovery(s: &str) -> Zeroizing<String> {
    Zeroizing::new(
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .map(|c| match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            })
            .collect(),
    )
}

pub fn generate_password(len: usize, symbols: bool) -> Result<Zeroizing<String>> {
    let len = len.max(8);
    let mut sets: Vec<&[u8]> = vec![
        b"abcdefghijkmnopqrstuvwxyz",
        b"ABCDEFGHJKLMNPQRSTUVWXYZ",
        b"23456789",
    ];
    if symbols {
        sets.push(b"!@#$%&*+-_=?.");
    }
    let all = sets.concat();
    loop {
        let mut s = Zeroizing::new(String::with_capacity(len));
        for _ in 0..len {
            s.push(all[pick(all.len())?] as char);
        }
        // On retire au sort tant qu'il manque un type de caractère exigé par les sites.
        if sets.iter().all(|set| s.bytes().any(|b| set.contains(&b))) {
            return Ok(s);
        }
    }
}
