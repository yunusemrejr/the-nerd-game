//! Integration checks for content embedded into the gameplay crate.

use nerd_game::content::{Content, CONTENT_FILES};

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
    let mut files = CONTENT_FILES.to_vec();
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
    assert!(!CONTENT_FILES.is_empty(), "content manifest is empty");
    for pair in CONTENT_FILES.windows(2) {
        assert!(
            pair[0].0 < pair[1].0,
            "content paths must be sorted and unique"
        );
    }
    for (path, source) in CONTENT_FILES {
        nerd_json::parse(source).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for field in ["math", "physics", "cs"] {
        for prefix in ["concepts", "eureka"] {
            assert!(
                CONTENT_FILES
                    .iter()
                    .any(|(path, _)| path.starts_with(&format!("{field}/{prefix}"))),
                "missing {field}/{prefix} content"
            );
        }
    }
    assert!(CONTENT_FILES
        .iter()
        .any(|(path, _)| path.starts_with("dialogue/")));
}
