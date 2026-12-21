use super::*;

#[test]
fn skips_folders_no_inclusion_pattern_can_match_below() {
  let export: &[&str] = &["/lib/*/export_jpeg/**"];
  let cases: &[(&[&str], &str, bool)] = &[
    (export, "/", false),
    (export, "/lib/album", false),
    (export, "/lib/album/export_jpeg/web", false),
    (export, "/lib/album/RAW", true),
    (export, "/library", true),
    (&["**/export_jpeg/**"], "/lib/album/RAW", false),
    (&["/lib/*/export_jpeg/**", "/lib/*/edits/**"], "/lib/album/edits", false),
    (&["/LIB/*/Export_JPEG/**"], "/lib/album/export_jpeg", false),
    (&["/lib/*/ΚΎΠΡΟΣ/**"], "/lib/album/Κύπρος", false),
    (&["/lib/*.jpg"], "/lib/sub", true),
  ];

  for &(patterns, folder, skipped) in cases {
    let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
    let filter = EntryFilter::new(&[], &patterns, &[]).unwrap();
    assert_eq!(
      filter.skips_directory(Path::new(folder)),
      skipped,
      "{patterns:?} {folder}"
    );
  }
}
