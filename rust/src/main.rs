use calamine::{open_workbook_auto, Data, Reader};
use chrono::Local;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const LEDGER_DIR: &str = "input/ledger";
const META_REL: &str = ".audit-ledger/ledger.json";
const LEGACY_META_REL: &str = ".audit-toolbox/ledger.json";

#[derive(Debug)]
struct LedgerError {
    code: &'static str,
    message: String,
}

impl LedgerError {
    fn input(message: impl Into<String>) -> Self {
        Self { code: "INVALID_INPUT", message: message.into() }
    }
    fn internal(message: impl Into<String>) -> Self {
        Self { code: "INTERNAL", message: message.into() }
    }
}

fn main() -> ExitCode {
    std::thread::Builder::new()
        .name("audit-ledger-main".into())
        .stack_size(32 * 1024 * 1024)
        .spawn(run_main)
        .expect("spawn main thread")
        .join()
        .unwrap_or(ExitCode::from(1))
}

fn run_main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        println!("audit-ledger: 看账账套导入与预览\n\nCommands:\n  state   --root DIR\n  import  --root DIR --source X.xlsx\n  preview --root DIR [--file ID] [--sheet NAME] [--limit 80]\n\nOutput is one JSON document; exit 0 ok, 1 error.");
        return ExitCode::SUCCESS;
    }
    let result = match args[0].as_str() {
        "state" => command_state(&args[1..]),
        "import" => command_import(&args[1..]),
        "preview" => command_preview(&args[1..]),
        other => Err(LedgerError::input(format!("未知命令：{other}"))),
    };
    match result {
        Ok(value) => {
            println!("{}", serde_json::to_string(&value).unwrap_or_else(|_| "{\"ok\":false}".into()));
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{}", serde_json::to_string(&json!({"ok": false, "error": {"code": error.code, "message": error.message}})).unwrap_or_default());
            ExitCode::from(1)
        }
    }
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(value) = args[index].strip_prefix(&format!("{name}=")) {
            return Some(value.to_string());
        }
        index += 1;
    }
    None
}

fn absolute(path: &str) -> PathBuf {
    let value = PathBuf::from(path);
    if value.is_absolute() {
        value
    } else {
        env::current_dir().map(|current| current.join(&value)).unwrap_or(value)
    }
}

fn project_id(root: &Path) -> String {
    let meta = root.join("project.json");
    if let Ok(text) = fs::read_to_string(meta) {
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(id) = value.get("id").and_then(Value::as_str) {
                if !id.is_empty() {
                    return id.to_string();
                }
            }
        }
    }
    root.file_name().and_then(|name| name.to_str()).unwrap_or("project").to_string()
}

fn meta_path(root: &Path) -> PathBuf {
    root.join(META_REL)
}

fn read_meta(root: &Path) -> Value {
    let path = if meta_path(root).is_file() { meta_path(root) } else { root.join(LEGACY_META_REL) };
    let mut value = match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({"schema_version": 1, "files": []})),
        Err(_) => json!({"schema_version": 1, "files": []}),
    };
    if !value.get("files").map(Value::is_array).unwrap_or(false) {
        value["files"] = Value::Array(Vec::new());
    }
    value
}

fn write_meta(root: &Path, value: &Value) -> Result<(), LedgerError> {
    let path = meta_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| LedgerError::internal(format!("创建记录目录失败：{error}")))?;
    }
    fs::write(path, format!("{}\n", serde_json::to_string_pretty(value).map_err(|error| LedgerError::internal(error.to_string()))?))
        .map_err(|error| LedgerError::internal(format!("写入账套记录失败：{error}")))
}

fn sha256_file(path: &Path) -> Result<String, LedgerError> {
    let mut file = fs::File::open(path).map_err(|error| LedgerError::input(format!("读取文件失败：{error}")))?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| LedgerError::input(format!("读取文件失败：{error}")))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn sheet_names(path: &Path) -> Result<Vec<String>, LedgerError> {
    let workbook = open_workbook_auto(path).map_err(|error| LedgerError::input(format!("无法读取 Excel：{error}")))?;
    Ok(workbook.sheet_names().to_vec())
}

fn state(root: &Path) -> Value {
    let data = read_meta(root);
    let files = data.get("files").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().map(|item| {
        let path = item.get("path").and_then(Value::as_str).unwrap_or("");
        let mut object = item.as_object().cloned().unwrap_or_default();
        object.insert("exists".into(), Value::Bool(!path.is_empty() && root.join(path).is_file()));
        Value::Object(object)
    }).collect::<Vec<_>>();
    json!({"ok": true, "project": project_id(root), "files": files})
}

fn command_state(args: &[String]) -> Result<Value, LedgerError> {
    let root = absolute(&arg_value(args, "--root").ok_or_else(|| LedgerError::input("state 需要 --root"))?);
    Ok(state(&root))
}

fn command_import(args: &[String]) -> Result<Value, LedgerError> {
    let root = absolute(&arg_value(args, "--root").ok_or_else(|| LedgerError::input("import 需要 --root"))?);
    let source = absolute(&arg_value(args, "--source").ok_or_else(|| LedgerError::input("import 需要 --source"))?);
    if !source.is_file() {
        return Err(LedgerError::input(format!("文件不存在：{}", source.display())));
    }
    let suffix = source.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    if suffix != "xlsx" && suffix != "xlsm" {
        return Err(LedgerError::input("当前只接收 .xlsx/.xlsm 账套模版；.xls 请另存为 .xlsx"));
    }
    let target_dir = root.join(LEDGER_DIR);
    fs::create_dir_all(&target_dir).map_err(|error| LedgerError::internal(format!("创建账套目录失败：{error}")))?;
    let stem = source.file_stem().and_then(|value| value.to_str()).unwrap_or("ledger");
    let extension = source.extension().and_then(|value| value.to_str()).unwrap_or("xlsx");
    let mut target = target_dir.join(source.file_name().unwrap_or_default());
    let mut index = 1;
    while target.exists() {
        target = target_dir.join(format!("{stem}-{index}.{extension}"));
        index += 1;
    }
    fs::copy(&source, &target).map_err(|error| LedgerError::internal(format!("复制账套失败：{error}")))?;
    let sheets = match sheet_names(&target) {
        Ok(sheets) => sheets,
        Err(error) => {
            let _ = fs::remove_file(&target);
            return Err(error);
        }
    };
    let mut data = read_meta(&root);
    let files_len = data.get("files").and_then(Value::as_array).map(|items| items.len()).unwrap_or(0);
    let relative = target.strip_prefix(&root).unwrap_or(&target).to_string_lossy().replace('\\', "/");
    let record = json!({
        "id": format!("ledger-{:03}", files_len + 1),
        "name": target.file_name().and_then(|value| value.to_str()).unwrap_or(""),
        "path": relative,
        "sha256": sha256_file(&target)?,
        "size": fs::metadata(&target).map(|value| value.len()).unwrap_or(0),
        "imported_at": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "sheets": sheets,
        "status": "pending",
        "note": "账套模版已导入；解析/科目/序时账视图待开发。"
    });
    data["files"].as_array_mut().expect("files array").push(record.clone());
    write_meta(&root, &data)?;
    Ok(json!({"ok": true, "imported": record, "state": state(&root)}))
}

fn cell_value(value: &Data) -> Value {
    match value {
        Data::Empty => Value::String(String::new()),
        Data::String(text) => Value::String(text.clone()),
        Data::Int(number) => json!(number),
        Data::Float(number) => json!(number),
        Data::Bool(value) => json!(value),
        Data::DateTime(value) => {
            match value.as_datetime() {
                Some(datetime) => Value::String(datetime.format("%Y-%m-%dT%H:%M:%S").to_string()),
                None => Value::String(value.to_string()),
            }
        }
        Data::DateTimeIso(text) | Data::DurationIso(text) => Value::String(text.clone()),
        Data::Error(error) => Value::String(format!("#ERROR({error:?})")),
    }
}

fn command_preview(args: &[String]) -> Result<Value, LedgerError> {
    let root = absolute(&arg_value(args, "--root").ok_or_else(|| LedgerError::input("preview 需要 --root"))?);
    let file_ref = arg_value(args, "--file").unwrap_or_default();
    let sheet_name = arg_value(args, "--sheet").unwrap_or_default();
    let limit = arg_value(args, "--limit").and_then(|value| value.parse::<usize>().ok()).unwrap_or(80).clamp(1, 200);
    let data = read_meta(&root);
    let files = data.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    if files.is_empty() {
        return Err(LedgerError::input("还没有导入账套模版"));
    }
    let record = files.iter().find(|item| {
        item.get("id").and_then(Value::as_str) == Some(file_ref.as_str()) || item.get("name").and_then(Value::as_str) == Some(file_ref.as_str())
    }).cloned().unwrap_or_else(|| files[0].clone());
    let relative = record.get("path").and_then(Value::as_str).unwrap_or("");
    let path = root.join(relative);
    if !path.is_file() {
        return Err(LedgerError::input(format!("账套文件不存在：{}", path.display())));
    }
    let mut workbook = open_workbook_auto(&path).map_err(|error| LedgerError::input(format!("无法读取 Excel：{error}")))?;
    let sheets: Vec<String> = workbook.sheet_names().to_vec();
    let chosen = if sheets.iter().any(|name| name == &sheet_name) { sheet_name.clone() } else { sheets.first().cloned().unwrap_or_default() };
    let worksheet = workbook.worksheet_range(&chosen).map_err(|error| LedgerError::input(format!("读取工作表失败：{error}")))?;
    let mut rows = Vec::new();
    let mut total_rows = 0usize;
    for (index, row) in worksheet.rows().enumerate() {
        total_rows = index + 1;
        if index < limit {
            rows.push(row.iter().map(cell_value).collect::<Vec<_>>());
        }
    }
    Ok(json!({
        "ok": true,
        "file": record,
        "sheet": chosen,
        "sheets": record.get("sheets").and_then(Value::as_array).cloned().unwrap_or_else(|| sheets.iter().map(|name| Value::String(name.clone())).collect()),
        "rows": rows,
        "limit": limit,
        "total_rows": total_rows
    }))
}
