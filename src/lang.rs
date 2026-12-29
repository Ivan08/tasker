use std::sync::atomic::{AtomicBool, Ordering};
static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn set(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed)
}
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn select(ru: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { ru }
}

#[macro_export]
macro_rules! local_format {
    ($ru:literal,$en:literal $(,$arg:expr)* $(,)?)=>{
        if $crate::lang::english(){format!($en $(,$arg)*)}else{format!($ru $(,$arg)*)}
    };
}

use std::{collections::HashMap, sync::LazyLock};
static EN: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    include_str!("english.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});
pub fn tr(text: &'static str) -> &'static str {
    if english() {
        EN.get(text).copied().unwrap_or(text)
    } else {
        text
    }
}
