//! Quand le coffre se referme-t-il tout seul ? Appelé chaque seconde quand il est ouvert.

use std::time::Duration;

pub struct Situation {
    /// Temps depuis la dernière action (souris ou clavier) dans la fenêtre du coffre.
    pub idle: Duration,
    /// Le coffre est la fenêtre active (sinon, tu es dans une autre appli).
    pub focused: bool,
    pub minimized: bool,
    /// Une photo est affichée en grand.
    pub viewing_photo: bool,
}

pub fn should_lock(s: &Situation) -> bool {
    // TODO(human) : adapte la règle à tes habitudes (réduit, autre fenêtre active, photo affichée…).
    s.idle >= Duration::from_secs(5 * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le filet de sécurité, quelle que soit la règle choisie.
    #[test]
    fn never_stays_open_for_an_hour_and_never_locks_while_in_use() {
        for bits in 0..8 {
            let mut s = Situation {
                idle: Duration::from_secs(3600),
                focused: bits & 1 != 0,
                minimized: bits & 2 != 0,
                viewing_photo: bits & 4 != 0,
            };
            assert!(should_lock(&s));
            s.idle = Duration::ZERO;
            assert!(!should_lock(&s));
        }
    }
}
