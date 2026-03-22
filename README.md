# Win Notes (Tauri + Rust)

一个本地备忘录应用（类似 macOS Notes），支持：

- 本地持久化（JSON）
- 笔记 CRUD（新建 / 编辑自动保存 / 删除）
- 全文搜索（标题 + 内容）
- 基础 UI（左侧列表 + 右侧编辑区）

## 运行（开发）

前置：

- Node.js 18+（本项目在 Node 24 测试）
- Rust stable（建议用 rustup 安装）
- Windows：需要 WebView2 Runtime（通常系统自带/已安装）

命令：

```bash
npm install
npm run dev:tauri
```

## 构建（生成安装包）

```bash
npm install
npm run build:tauri
```

产物通常在 `src-tauri/target/release/bundle/`。

## 数据存储位置

应用会把数据写到系统的 AppData 目录下的 `notes.json`（由 Tauri 的 `app_data_dir` 决定）。
