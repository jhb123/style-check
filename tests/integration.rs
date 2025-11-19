use assert_cmd::{cargo::cargo_bin_cmd, pkg_name};

#[test]
fn test_help() {
    cargo_bin_cmd!(pkg_name!())
        .arg("--help")
        .assert()
        .success()
        .stderr("");
}

#[test]
#[ignore = "known failing test; enable once fixed"]
fn test_one_file() {
    let resources = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resources");

    cargo_bin_cmd!(pkg_name!())
        .arg("-c")
        .arg(format!("{}/.style-guide1", resources))
        .arg(format!("{}/test1.txt", resources))
        .assert()
        .success()
        .stdout(include_str!("resources/test1_expected.txt"));
}