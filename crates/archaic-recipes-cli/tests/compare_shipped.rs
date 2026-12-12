//! Runs the `compare_shipped` example on small ALTO directories.
use std::{fs, path::Path, process::Command};

fn alto(lines: &[(&str, &str)], block: &str) -> String {
    let ls: String = lines
        .iter()
        .map(|(id, t)| format!(r#"<TextLine ID="{id}" HPOS="1" VPOS="2" WIDTH="3" HEIGHT="4"><String CONTENT="{t}"/></TextLine>"#))
        .collect();
    format!(
        r#"<alto><Layout><Page><PrintSpace><TextBlock ID="{block}" HPOS="0" VPOS="0" WIDTH="9" HEIGHT="9">{ls}</TextBlock></PrintSpace></Page></Layout></alto>"#
    )
}

fn dir(root: &Path, name: &str, xml: &str) -> String {
    let d = root.join(name);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("p1.alto.xml"), xml).unwrap();
    d.to_string_lossy().into_owned()
}

/// (exit ok, stdout) of the example for one shipped page against `ours`.
fn run(case: &str, ours: &str, shipped: &str) -> (bool, String) {
    let root = std::env::temp_dir().join(format!("compare_shipped_{}_{case}", std::process::id()));
    let out = Command::new(env!("CARGO"))
        .args([
            "run",
            "-q",
            "-p",
            "archaic-recipes-cli",
            "--example",
            "compare_shipped",
            "--",
            "--ours",
            &dir(&root, "o", ours),
            "--shipped",
            &dir(&root, "s", shipped),
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(&root).ok();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

const L: [(&str, &str); 2] = [("l1", "hola mundo"), ("l2", "adios")];

#[test]
fn identical_pages_pass() {
    let a = alto(&L, "b1");
    let (ok, out) = run("same", &a, &a);
    assert!(ok, "{out}");
    assert!(out.contains("mean line CER 0.0000") && out.contains("RESULT OK"));
}

#[test]
fn one_id_changed_fails() {
    let (ok, out) = run(
        "id",
        &alto(&[("l1", "hola mundo"), ("lX", "adios")], "b1"),
        &alto(&L, "b1"),
    );
    assert!(!ok && out.contains("DIFF"), "{out}");
}

#[test]
fn one_missing_line_fails() {
    let (ok, out) = run("miss", &alto(&L[..1], "b1"), &alto(&L, "b1"));
    assert!(!ok && out.contains("RESULT FAIL"), "{out}");
    assert!(
        out.lines().any(|l| l.starts_with('p')
            && l.contains("DIFF")
            && l.split_whitespace().nth(3) == Some("1")),
        "{out}"
    );
}

#[test]
fn watermark_suffix_is_equal() {
    let (ok, out) = run("wm", &alto(&L, "b_wm0"), &alto(&L, "b_wm435"));
    assert!(ok, "{out}");
}

#[test]
fn text_difference_is_counted() {
    let (ok, out) = run(
        "cer",
        &alto(&[("l1", "hola mundo"), ("l2", "adiox")], "b1"),
        &alto(&L, "b1"),
    );
    assert!(!ok && out.contains("mean line CER 0.1000"), "{out}");
}
