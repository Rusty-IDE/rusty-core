//! The rules inside the shared data.

use crate::protocol::WorkspacePath;

#[test]
fn a_workspace_path_is_tidied() {
    let table = [
        ("", "."),
        (".", "."),
        ("./src//lib.rs", "src/lib.rs"),
        ("src/", "src"),
    ];
    for (given, expected) in table {
        let path = WorkspacePath::new(given).expect("it is inside");
        assert_eq!(path.as_str(), expected, "{given:?}");
    }
}

#[test]
fn a_path_that_leaves_the_workspace_is_refused_even_from_saved_data() {
    for path in ["/etc/passwd", "..", "src/../../other"] {
        assert!(WorkspacePath::new(path).is_err(), "{path}");
        let saved = serde_json::json!(path);
        assert!(
            serde_json::from_value::<WorkspacePath>(saved).is_err(),
            "{path}"
        );
    }
}
