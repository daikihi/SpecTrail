use serde_json::Value;
use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn run_cli_json(binary: &str, config: &str, args: &[&str]) -> Value {
    let output = Command::new(binary)
        .args(["--format", "json", "--config", config])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn unique_temp_root(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("spectrail_{label}_{nanos}"))
}

#[test]
fn python_project_uses_builtin_hash_prefix_without_affecting_markdown_headings() {
    let root = unique_temp_root("py_builtin_prefixes");
    let src_dir = root.join("src");
    let doc_dir = root.join("docs");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&doc_dir).unwrap();

    fs::write(
        doc_dir.join("spec.md"),
        concat!(
            "# [@py-heading-ignored] layer: abstract, type: Structure, name: Heading\n",
            "/// [@py-spec-auth] layer: spec-detail, type: Func, name: AuthSpec\n"
        ),
    )
    .unwrap();
    fs::write(
        src_dir.join("auth.py"),
        "# [@py-impl-auth] layer: implementation, type: DomainEntity, name: AuthImpl, links: [@py-spec-auth]\n",
    )
    .unwrap();

    let config_path = root.join("config.toml");
    fs::write(
        &config_path,
        format!(
            "[source]\nhead = \"{}\"\nextension = \".py\"\n[document]\nhead = \"{}\"\nextension = \".md\"\n[annotation]\nprefix = \"@py-\"\n",
            src_dir.display(),
            doc_dir.display()
        ),
    )
    .unwrap();

    let config_str = config_path.to_str().unwrap();
    let show = run_cli_json(
        env!("CARGO_BIN_EXE_show"),
        config_str,
        &["--target", "all", "--view", "detail"],
    );
    let traces = show["traces"].as_array().unwrap();
    assert_eq!(traces.len(), 1);
    assert_eq!(traces[0]["src_id"], "py-impl-auth");
    assert_eq!(traces[0]["dst_id"], "py-spec-auth");

    let check = run_cli_json(
        env!("CARGO_BIN_EXE_check"),
        config_str,
        &["--strict", "--warn-unimplemented"],
    );
    assert_eq!(check["summary"]["errors"], 0);
    assert_eq!(check["summary"]["warnings"], 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn config_overrides_follow_space_then_extension_priority_end_to_end() {
    let root = unique_temp_root("prefix_overrides");
    let src_dir = root.join("src");
    let doc_dir = root.join("docs");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&doc_dir).unwrap();

    fs::write(
        doc_dir.join("spec.md"),
        concat!(
            "%% [@ov-spec-main] layer: spec-detail, type: Func, name: MainSpec\n",
            "/// [@ov-spec-ignored] layer: spec-detail, type: Func, name: IgnoredTripleSlash\n"
        ),
    )
    .unwrap();
    fs::write(
        src_dir.join("main.rs"),
        concat!(
            "// [@ov-impl-main] layer: implementation, type: DomainEntity, name: MainImpl, links: [@ov-spec-main]\n",
            "/// [@ov-impl-triple] layer: implementation, type: DomainEntity, name: TripleImpl, links: [@ov-spec-main]\n"
        ),
    )
    .unwrap();

    // [source].comment_prefixes overrides [scanner.comment_prefixes].rs (allowing both "//" and "///")
    // [document] omits comment_prefixes, so [scanner.comment_prefixes].md = ["%%"] takes effect
    let config_path = root.join("config.toml");
    fs::write(
        &config_path,
        format!(
            "[source]\nhead = \"{}\"\nextension = \".rs\"\ncomment_prefixes = [\"//\", \"///\"]\n[document]\nhead = \"{}\"\nextension = \".md\"\n[annotation]\nprefix = \"@ov-\"\n[scanner.comment_prefixes]\nrs = [\"//!\"]\nmd = [\"%%\"]\n",
            src_dir.display(),
            doc_dir.display()
        ),
    )
    .unwrap();

    let config_str = config_path.to_str().unwrap();
    let show = run_cli_json(
        env!("CARGO_BIN_EXE_show"),
        config_str,
        &["--target", "all", "--view", "detail"],
    );
    let traces = show["traces"].as_array().unwrap();
    assert_eq!(traces.len(), 2);

    let check = run_cli_json(
        env!("CARGO_BIN_EXE_check"),
        config_str,
        &["--strict", "--warn-unimplemented"],
    );
    assert_eq!(check["summary"]["errors"], 0);
    assert_eq!(check["summary"]["warnings"], 0);

    let _ = fs::remove_dir_all(&root);
}
