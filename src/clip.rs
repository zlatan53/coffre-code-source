//! Presse-papiers : la valeur copiée s'efface toute seule et n'entre pas dans l'historique Windows.

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

pub const KEEP: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Clip {
    copied: Option<(Zeroizing<String>, Instant)>,
}

impl Clip {
    pub fn copy(&mut self, text: &str) -> anyhow::Result<()> {
        set(text)?;
        self.copied = Some((Zeroizing::new(text.into()), Instant::now()));
        Ok(())
    }

    pub fn tick(&mut self) {
        if self
            .copied
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() >= KEEP)
        {
            self.clear();
        }
    }

    /// N'efface que ce qu'on a mis : si tu as copié autre chose depuis, on n'y touche pas.
    pub fn clear(&mut self) {
        if let Some((text, at)) = &self.copied {
            // Presse-papiers occupé par une autre appli : on réessaie à la prochaine seconde.
            if clear_if(text).is_ok() || at.elapsed() > KEEP * 4 {
                self.copied = None;
            }
        }
    }
}

// Les tests ne touchent jamais au vrai presse-papiers.
#[cfg(test)]
fn set(_: &str) -> anyhow::Result<()> {
    Ok(())
}
#[cfg(test)]
fn clear_if(_: &str) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(test))]
fn set(text: &str) -> anyhow::Result<()> {
    use arboard::SetExtWindows;
    arboard::Clipboard::new()?
        .set()
        .exclude_from_monitoring()
        .exclude_from_cloud()
        .exclude_from_history()
        .text(text)?;
    Ok(())
}

#[cfg(not(test))]
fn clear_if(text: &str) -> anyhow::Result<()> {
    let mut c = arboard::Clipboard::new()?;
    match c.get_text() {
        Ok(now) if now == text => c.clear()?,
        Ok(_) | Err(arboard::Error::ContentNotAvailable) => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
