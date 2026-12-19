use rust_xlsxwriter::Workbook;
use serde_json::Value;
use std::fs;
use std::process::Command;

fn run(args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_audit-ledger")).args(args).output().expect("run audit-ledger");
    assert!(output.status.success(), "stdout={} stderr={}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("json")
}

fn workbook(path: &std::path::Path) {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("科目余额表").unwrap();
    sheet.write(0, 0, "科目编码").unwrap();
    sheet.write(0, 1, "科目名称").unwrap();
    sheet.write(0, 2, "期末余额").unwrap();
    sheet.write(1, 0, "1122").unwrap();
    sheet.write(1, 1, "应收账款").unwrap();
    sheet.write(1, 2, 1000).unwrap();
    let second = book.add_worksheet();
    second.set_name("序时账").unwrap();
    second.write(0, 0, "日期").unwrap();
    book.save(path).unwrap();
}

#[test]
fn import_state_preview() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("项目");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("project.json"), r#"{"id":"ledger-test"}"#).unwrap();
    let source = dir.path().join("账套模版.xlsx");
    workbook(&source);
    let imported = run(&["import", "--root", root.to_str().unwrap(), "--source", source.to_str().unwrap()]);
    assert_eq!(imported["ok"], true);
    assert_eq!(imported["imported"]["sheets"], serde_json::json!(["科目余额表", "序时账"]));
    assert_eq!(imported["imported"]["id"], "ledger-001");
    let state = run(&["state", "--root", root.to_str().unwrap()]);
    assert_eq!(state["files"][0]["exists"], true);
    let preview = run(&["preview", "--root", root.to_str().unwrap(), "--file", "ledger-001", "--sheet", "科目余额表", "--limit", "20"]);
    assert_eq!(preview["ok"], true);
    assert_eq!(preview["rows"][0][0], "科目编码");
    assert_eq!(preview["rows"][1][0], "1122");
    assert_eq!(preview["total_rows"], 2);
}

#[test]
fn reject_non_excel() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("项目");
    fs::create_dir_all(&root).unwrap();
    let source = dir.path().join("note.txt");
    fs::write(&source, "not excel").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_audit-ledger"))
        .args(["import", "--root", root.to_str().unwrap(), "--source", source.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert!(value["error"]["message"].as_str().unwrap().contains("xlsx"));
}
