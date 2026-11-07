# 参与贡献

感谢你愿意帮助改进 Ghostie。Bug 报告、功能建议、文档修改和代码贡献都欢迎。

## 提交 Issue

- **Bug**：请使用 Bug 报告模板，写清楚系统版本、Ghostie 版本和复现步骤。如果问题和某张图片有关，请尽量附上这张图片（可以先压缩打包）。
- **功能建议**：请先说明想解决的问题，再说想要的做法。
- **安全问题**：请不要公开提交，按 [SECURITY.md](SECURITY.md) 中的方式私下报告。

## 开发环境

需要 Rust 1.92 或更新版本，以及各平台的系统依赖，详见 [README](README.md#从源码构建)。

```bash
cargo run -p ghostie
```

正式应用工作区分为两个 crate：

- `crates/ghostie-core`：图片优化管线，不依赖任何 UI。大多数和格式、压缩相关的修改都在这里，请为它补充单元测试或回归测试（`tests/regressions.rs`）。
- `crates/ghostie`：基于 GPUI / gpui-kit 的桌面界面。界面文案需要同时更新简体中文和英文（`src/i18n.rs`）。

## 提交 Pull Request

1. Fork 仓库，从 `master` 新建分支。
2. 每个 PR 只做一件事。改动较大时，建议先开 Issue 讨论方案。
3. 提交前确认以下命令全部通过（CI 会运行同样的检查）：

   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

4. 提交信息建议遵循 [Conventional Commits](https://www.conventionalcommits.org/zh-hans/)，例如 `fix: ...`、`feat: ...`、`docs: ...`。
5. 如果改动影响用户可见的行为，请同步更新 README 和 `CHANGELOG.md`。

## 原则

- **不能损坏用户的图片**。任何可能覆盖、截断或悄悄降低原图质量的改动，都需要测试覆盖。
- 「无损」只用于满足条件的 PNG 优化，不要把有损处理说成无损。
- 图片只在本机处理，不加入联网上传或数据收集功能。

## 许可证

提交贡献即表示你同意你的代码以 [MIT 许可证](LICENSE) 发布。

## NSH 候选开发

`crates/ghostie-nsh` 是完整 NSH 界面的独立候选 workspace，平台验收完成前不替代正式发布。修改候选时，除上述现有工作区检查外，还须对候选 manifest 分别执行 `cargo fmt --all -- --check`、`cargo clippy --all-targets --locked -- -D warnings` 和 `cargo test --locked`（均加 `--manifest-path crates/ghostie-nsh/Cargo.toml`）。平台验收和当前限制记录在 [NSH_PROGRESS.md](docs/NSH_PROGRESS.md)。
