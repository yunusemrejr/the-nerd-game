//! Integration checks for content embedded into the gameplay crate.

use nerd_game::content::{embedded_files, embedded_text, Content};

#[test]
fn real_curriculum_links_are_valid() {
    let data = Content::load().unwrap_or_else(|e| panic!("content: {e}"));
    assert!(data.graph.len() >= 190);
    assert!(data.eureka.len() >= 190);
    assert!(data.grammar.template_count() > 0);
    let _encounter_count = data.encounters.len();
}

#[test]
fn invalid_content_names_its_source() {
    let text = embedded_text().unwrap();
    let mut files = embedded_files(&text).unwrap();
    let index = files
        .iter()
        .position(|(path, _)| path.starts_with("math/eureka"))
        .unwrap();
    let path = files[index].0;
    files[index].1 = "[{\"id\":\"duplicate\"},{\"id\":\"duplicate\"}]";
    let error = Content::from_files(&files)
        .err()
        .expect("duplicate must fail")
        .to_string();
    assert!(error.contains(path));
    assert!(error.contains("duplicate"));
}

#[test]
fn embedded_content_manifest_is_sorted_and_json_parses() {
    let text = embedded_text().unwrap();
    let files = embedded_files(&text).unwrap();
    assert!(!files.is_empty(), "content manifest is empty");
    for pair in files.windows(2) {
        assert!(
            pair[0].0 < pair[1].0,
            "content paths must be sorted and unique"
        );
    }
    for (path, source) in &files {
        nerd_json::parse(source).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for field in ["math", "physics", "cs"] {
        for prefix in ["concepts", "eureka"] {
            assert!(
                files
                    .iter()
                    .any(|(path, _)| path.starts_with(&format!("{field}/{prefix}"))),
                "missing {field}/{prefix} content"
            );
        }
    }
    assert!(files.iter().any(|(path, _)| path.starts_with("dialogue/")));
}
