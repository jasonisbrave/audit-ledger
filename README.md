# 看账（audit-ledger）

独立运行的 Rust 看账工具：账套模版导入、状态读取与工作表预览。

- 实现：`rust/`（纯 Rust）
- 命令行：`audit-ledger.exe`
- 输出：单行 JSON，退出码 `0` 成功、`1` 失败

## 功能

- `state`：读取项目内已导入账套及文件存在状态；
- `import`：导入 `.xlsx`/`.xlsm` 账套模版到 `input/ledger/`，记录 SHA-256、大小、工作表名；
- `preview`：按文件记录/工作表预览前 N 行（限制 1–200 行）。

当前是导入 + 预览；模板字段校验、科目映射、余额/序时账解析仍待后续开发。

## 构建

要求 Rust 工具链（cargo/rustc）。

```powershell
cd rust
cargo build --release
```

产物：`rust\target\release\audit-ledger.exe`。

## 运行

```powershell
.\rust\target\release\audit-ledger.exe state   --root <项目目录>
.\rust\target\release\audit-ledger.exe import  --root <项目目录> --source <账套.xlsx>
.\rust\target\release\audit-ledger.exe preview --root <项目目录> --file ledger-001 --sheet 科目余额表 --limit 80
```

## 测试

```powershell
cd rust
cargo test
```

## 限制

- 只接收 `.xlsx`/`.xlsm`，`.xls` 需先另存为 `.xlsx`；
- 预览只读首个工作簿的前 N 行，不计算公式；
- 项目元数据保存在 `<项目目录>/.audit-toolbox/ledger.json`。
