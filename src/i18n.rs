//! Sprache der Oberfläche (Deutsch / Englisch).
//!
//! Texte stehen direkt im Code: `t!("Deutsch", "English")`, mit Werten `tf!("… {x}", "… {x}")`.


use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    #[default]
    De,
    En,
}

impl Lang {
    /// Sprache des Systems (Windows-Anzeigesprache bzw. LANG); Deutsch, sonst Englisch.
    pub fn system() -> Lang {
        if crate::desktop::system_lang_is_german() { Lang::De } else { Lang::En }
    }
}

pub fn set(l: Lang) {
    EN.store(l == Lang::En, Ordering::Relaxed);
}

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

#[macro_export]
macro_rules! t {
    ($de:literal, $en:literal) => {
        if $crate::i18n::en() { $en } else { $de }
    };
}

#[macro_export]
macro_rules! tf {
    ($de:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::en() { format!($en $(, $a)*) } else { format!($de $(, $a)*) }
    };
}

