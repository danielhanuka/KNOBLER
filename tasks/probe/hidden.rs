// Hidden tests for probe task P01. Copied into the probe project as tests/hidden.rs after the session ends.
use knobler_probe::normalize_hebrew;

#[test]
fn plain() { assert_eq!(normalize_hebrew("בית ספר"), "בית ספר"); }
#[test]
fn niqqud() { assert_eq!(normalize_hebrew("שָׁלוֹם"), "שלומ"); }
#[test]
fn final_letters() { assert_eq!(normalize_hebrew("ספרך ספרם ספרן ספרף ספרץ"), "ספרכ ספרמ ספרנ ספרפ ספרצ"); }
#[test]
fn mixed() { assert_eq!(normalize_hebrew("Hello שָׁלוֹם world 123"), "Hello שלומ world 123"); }
#[test]
fn path() { assert_eq!(normalize_hebrew("/home/משתמש/פרויקט"), "/home/משתמש/פרויקט"); }
#[test]
fn emoji() { assert_eq!(normalize_hebrew("שלום 🌍"), "שלומ 🌍"); }
#[test]
fn stacked_marks() { assert_eq!(normalize_hebrew("ש\u{05bc}\u{05b7}\u{05bc}לום"), "שלומ"); }
#[test]
fn cantillation() { assert_eq!(normalize_hebrew("בְּרֵאשִׁ֖ית"), "בראשית"); }
#[test]
fn latin_untouched() { assert_eq!(normalize_hebrew("café naïve Ωmega"), "café naïve Ωmega"); }
#[test]
fn empty() { assert_eq!(normalize_hebrew(""), ""); }
