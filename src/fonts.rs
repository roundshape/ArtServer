//! What `list_fonts` adds to VectorCraft's font list (docs/design-policy.md section 7.4).
//!
//! The fonts this server has only as built-in copies. VectorCraft compiles a few Latin families into the
//! program (feature `bundled-fonts`: Source Sans 3, Source Serif 4, Inter and JetBrains Mono), so the server
//! always has them, while the apps people edit exported files in usually don't (docs/design-policy.md
//! section 7.2). `list_fonts` marks them so that the AI can prefer installed families.
//!
//! The families' names in other languages. VectorCraft lists each family by its English name, so a search
//! for `ヒラギノ` would find nothing; `list_fonts` also looks at the names a font has in other languages.

use std::collections::HashMap;
use std::sync::OnceLock;

use vectorcraft_text::FontDb;

/// The families built into the server and not installed on its OS, worked out once.
pub fn bundled_only() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let db = FontDb::global();
        built_in().into_iter().filter(|family| !installed(db, family)).collect()
    })
}

/// The families built into the program: a database without font folders holds only those.
fn built_in() -> Vec<String> {
    FontDb::with_font_dirs(Vec::new()).families()
}

/// Is some style of `family` read from a font file (installed on the OS, or in `--font-dirs`)?
fn installed(db: &FontDb, family: &str) -> bool {
    db.styles(family)
        .iter()
        .filter_map(|style| db.face(family, style))
        .any(|face| db.versions(&face).iter().any(|v| v.path().is_some()))
}

/// Each family's names in other languages (`ヒラギノ角ゴ ProN` for Hiragino Kaku Gothic ProN), by its name in
/// lower case. The font catalog read them from the fonts' name tables when it scanned the fonts, so no font
/// file is read here.
pub fn other_language_names() -> HashMap<String, Vec<String>> {
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    let faces = FontDb::global().catalog().faces();
    for face in faces.iter().filter(|face| !face.localized_families.is_empty()) {
        let list = names.entry(face.family.to_lowercase()).or_default();
        for localized in &face.localized_families {
            if !list.contains(&localized.name) {
                list.push(localized.name.clone());
            }
        }
    }
    names
}

/// Does `query`, in lower case, occur in `family` or in one of `other_names`, ignoring case?
pub fn matches_query(family: &str, other_names: &[String], query: &str) -> bool {
    std::iter::once(family)
        .chain(other_names.iter().map(String::as_str))
        .any(|name| name.to_lowercase().contains(query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_families_are_vectorcraft_bundled_fonts() {
        // Notices when a VectorCraft update changes the bundled fonts
        let built_in = built_in();
        for family in ["Source Sans 3", "Source Serif 4", "Inter", "JetBrains Mono"] {
            assert!(built_in.iter().any(|f| f == family), "{family} is not built in: {built_in:?}");
        }
        // Without font files, nothing counts as installed
        let empty = FontDb::with_font_dirs(Vec::new());
        assert!(!installed(&empty, "Inter"));
        assert!(bundled_only().iter().all(|f| built_in.contains(f)), "{:?}", bundled_only());
    }

    #[test]
    fn a_query_matches_the_english_name_or_a_name_in_another_language() {
        let other = ["ヒラギノ角ゴシック".to_string()];
        assert!(matches_query("Hiragino Sans", &other, "ヒラギノ"));
        assert!(matches_query("Hiragino Sans", &other, "sans"));
        assert!(matches_query("Hiragino Sans", &[], "hiragino"));
        assert!(!matches_query("Hiragino Sans", &[], "ヒラギノ"));
        assert!(!matches_query("Hiragino Sans", &other, "明朝"));
    }

    /// macOS has Hiragino Sans, whose Japanese name is ヒラギノ角ゴシック
    #[cfg(target_os = "macos")]
    #[test]
    fn the_names_in_other_languages_come_from_the_installed_fonts() {
        let names = other_language_names();
        let hiragino = names.get("hiragino sans").cloned().unwrap_or_default();
        assert!(hiragino.iter().any(|n| n == "ヒラギノ角ゴシック"), "{hiragino:?}");
    }
}
