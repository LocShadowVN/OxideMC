use oxidemc_core::config::Language;
use std::fmt;

/// Lightweight compile-time-safe bilingual translator (English default, Vietnamese optional).
#[derive(Debug, Clone, Copy)]
pub struct I18n {
    pub lang: Language,
}

impl I18n {
    pub const fn new(lang: Language) -> Self {
        Self { lang }
    }

    pub const fn is_vi(&self) -> bool {
        matches!(self.lang, Language::Vi)
    }

    /// Return the English string by default, or the Vietnamese string when `Language::Vi` is active.
    #[inline]
    pub const fn t(&self, en: &'static str, vi: &'static str) -> &'static str {
        match self.lang {
            Language::En => en,
            Language::Vi => vi,
        }
    }
}

/// Wrapper for `iced::widget::pick_list` items so dropdown labels switch language live without restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Labeled<V> {
    pub value: V,
    pub label: &'static str,
}

impl<V> Labeled<V> {
    pub const fn new(value: V, label: &'static str) -> Self {
        Self { value, label }
    }
}

impl<V> fmt::Display for Labeled<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}
