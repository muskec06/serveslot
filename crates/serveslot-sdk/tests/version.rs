//! One version number for everything shipped (docs/VERSIONING.md,
//! faz-4/01): the C and Python SDKs carry the workspace version.

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn quoted_after(text: &str, key: &str) -> String {
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with(key))
        .unwrap_or_else(|| panic!("{key} missing"));
    line.split('"').nth(1).unwrap_or_default().to_string()
}

#[test]
fn sdks_carry_the_workspace_version() {
    let v = serveslot_sdk::version();
    let c = std::fs::read_to_string(format!("{ROOT}/sdk/c/serveslot_plugin.h")).unwrap();
    assert_eq!(quoted_after(&c, "#define SSP_VERSION"), v);
    let py = std::fs::read_to_string(format!("{ROOT}/sdk/python/serveslot_plugin.py")).unwrap();
    assert_eq!(quoted_after(&py, "__version__"), v);
}
