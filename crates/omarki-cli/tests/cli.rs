use std::io::Write;
use std::process::{Command, Stdio};

fn omarki(dir: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_omarki"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

#[test]
fn workspace_lint_mcp_and_export_end_to_end() {
    let dir = std::env::temp_dir().join(format!("omarki-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    assert!(omarki(&dir, &["init"]).0);
    assert!(dir.join("OMARKI.md").exists());
    assert!(omarki(&dir, &["new", "site.omarki", "--page", "Home"]).0);

    std::fs::write(
        dir.join("card.html"),
        r#"<div class="card" style="padding: 16px; background: #ff3300"><h2>Hi</h2></div>"#,
    )
    .unwrap();
    let (ok, out, _) = omarki(
        &dir,
        &["import", "site.omarki", "card.html", "--parent", "Home"],
    );
    assert!(ok, "{out}");

    let (ok, out, _) = omarki(&dir, &["lint", "site.omarki"]);
    assert!(!ok, "a raw hex must fail CI");
    assert!(out.contains("[no-raw-hex]"), "{out}");

    let mut child = Command::new(env!("CARGO_BIN_EXE_omarki"))
        .current_dir(&dir)
        .args([
            "mcp",
            "site.omarki",
            "--agent",
            "claude",
            "--grant",
            "export",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        let msgs = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r##"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"set_tokens","arguments":{"tokens":[{"path":"color.accent","value":"#ff3300","type":"color"}]}}}"##,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"fix_all","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"find","arguments":{"query":"card"}}}"#,
        ];
        for m in msgs {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 4, "notification gets no reply");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "omarki");
    assert_eq!(lines[2]["result"]["isError"], false, "{}", lines[2]);
    let found: serde_json::Value =
        serde_json::from_str(lines[3]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(found["rows"][0][1], "card");

    let (ok, out, _) = omarki(&dir, &["lint", "site.omarki"]);
    assert!(ok, "the agent's fix persisted to the file: {out}");
    let (_, hist, _) = omarki(&dir, &["history", "site.omarki"]);
    assert!(hist.contains("agent:claude"), "{hist}");

    let (ok, _, _) = omarki(
        &dir,
        &["export", "site.omarki", "--format", "html", "-o", "dist"],
    );
    assert!(ok);
    let html = std::fs::read_to_string(dir.join("dist/index.html")).unwrap();
    assert!(
        html.contains("--color-accent: #ff3300;")
            && html.contains("background: var(--color-accent);"),
        "{html}"
    );

    let (ok, out, _) = omarki(
        &dir,
        &["revert-agent", "site.omarki", "claude", "--minutes", "10"],
    );
    assert!(ok, "{out}");
    let (ok, _, _) = omarki(&dir, &["lint", "site.omarki"]);
    assert!(!ok, "reverting the agent brings the raw hex back");
}
