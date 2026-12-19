# 构建、打包与发布

这份文档写给维护者。普通用户请看 [README](../README.md)。

## CI

- [CI](../.github/workflows/ci.yml) 工作流会在推送到 `master` 分支或提交 Pull Request 时运行（同一 PR 的新提交会自动取消旧任务），在 Ubuntu 24.04 上依次执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 和 `cargo test --workspace --locked`。
- [Build desktop apps](../.github/workflows/build.yml) 工作流会在推送 `v*` 标签或手动点击 **Run workflow** 时运行。macOS 与 Windows 依次执行 `cargo fmt` 检查、Clippy 检查、工作区测试、release 编译和打包（NSH CLI 0.4.0 通过固定版本的发布归档包与 SHA-256 校验和安装）。Linux 只做检查、测试和编译，不上传安装包。另有一个 Rust 1.92 的 macOS 编译检查。

构建完成后，可以在 Actions 运行页面底部的 **Artifacts** 下载安装包，保留 14 天：

| 平台 | Artifact | 包含的文件 |
| --- | --- | --- |
| Apple 芯片 Mac | `Ghostie-macos-arm64` | `Ghostie-macos-arm64.dmg` |
| Intel Mac | `Ghostie-macos-x64` | `Ghostie-macos-x64.dmg` |
| Windows x64 | `Ghostie-windows-x64` | `Ghostie-windows-x64-setup.exe`、`Ghostie-windows-x64-portable.zip` |

macOS 安装包要求 **macOS 14** 或更新版本。Windows 安装版要求 Windows 10 1809 或更新版本，安装到当前用户目录，不需要管理员权限。release 版不显示控制台窗口，并静态链接 MSVC 运行库。界面运行时是 [Native Shell](https://nsh.dev) 0.4.0，打包机需要同版本的 `nsh` 命令。

## 发布新版本

1. 修改根目录 `Cargo.toml` 中的 `[workspace.package].version`，同时修改 `crates/ghostie/nsh.json` 里的 `version`。
2. 同步更新 `Cargo.lock` 中的工作区版本号，并检查锁定构建不会因锁文件过期失败：

   ```bash
   cargo update --workspace --offline
   git diff Cargo.lock
   cargo tree --offline --locked >/dev/null
   ```

   确认 `Cargo.lock` 仅变更了 `ghostie` 与 `ghostie-core` 两个工作区包的版本号。
3. 将 `Cargo.toml`、`crates/ghostie/nsh.json` 和 `Cargo.lock` 一并提交，然后推送同版本号的标签：

   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

4. 标签必须和 workspace 版本号一致。三个桌面发行目标（Apple 芯片 Mac、Intel Mac、Windows x64）都构建成功后，工作流会自动创建 GitHub Release，并上传四个安装包和 `SHA256SUMS.txt`（Linux 与 Rust 1.92 MSRV 为独立检查任务，不阻塞桌面发行）。

`v0.2.0-beta.1` 这类带 `-` 的标签会标记为预发布。重新运行同一个标签的构建会覆盖对应附件。手动运行（`workflow_dispatch`，即便选择了版本标签）只生成 Artifacts，不会创建 Release 或触发官网部署。

> [!NOTE]
> 桌面端 CI 不需要配置任何 Secrets。macOS 包只做 ad-hoc 签名，没有经过 Apple 公证；Windows 包没有代码签名。官网自动部署需要的 Cloudflare 凭据见下文。

## 官网自动部署

正式官网是 <https://ghostie.21blog.com>，由 [Deploy website](../.github/workflows/website.yml) 工作流部署到现有 Cloudflare Pages 项目 `ghostie`：

- `website/` 或部署脚本有改动并推送到 `master` 时，自动发布网页内容。
- 新的**正式版** GitHub Release 发布成功后，桌面端工作流会直接调用官网部署工作流，把网页版本号更新为该 Release 的标签。这样不依赖会被 `GITHUB_TOKEN` 抑制的二次 `release` 事件。
- 预发布版本不会覆盖官网的正式版信息。下载按钮始终使用 GitHub 的 `releases/latest/download/` 链接，因此无需为新版修改下载地址。
- 尚无正式 Release 时，网页显示 workspace 中的下一版本号和「首个版本即将发布」。
- 也可以在 Actions 中手动运行 **Deploy website**。

首次启用前，在仓库 **Settings → Secrets and variables → Actions** 中添加两个 Repository secrets：

| Secret | 内容 |
| --- | --- |
| `CLOUDFLARE_ACCOUNT_ID` | Cloudflare 账户 ID |
| `CLOUDFLARE_API_TOKEN` | 仅授予该账户 **Cloudflare Pages 编辑**权限的 API Token |

建议使用最小权限的专用 Token，不要使用 Global API Key。部署工作流不需要额外修改 DNS 或 Cloudflare Pages 项目设置。

## 本地打包与一键发布

先安装 NSH CLI 0.4.0（`NSH_VERSION=v0.4.0`，安装脚本见 <https://nsh.dev/docs/installation>）。脚本用它生成资源包，再换上已经编译好的 `ghostie` 可执行文件，窗口尺寸保持 580×660。macOS 包只做 ad-hoc 签名，没有公证。

### 一键发布 macOS 并更新官网

当 GitHub Actions 额度不可用时，可以在本地使用 `scripts/release-local.sh` 一次完成检查、macOS 双架构打包、GitHub Release 上传和 Cloudflare Pages 官网部署（需提前登录 `gh` 和 `wrangler`，或在 `.env` 中配置 `CLOUDFLARE_ACCOUNT_ID` 与 `CLOUDFLARE_API_TOKEN`）：

```bash
# 仅首次需要：添加 Intel Mac 编译目标并登录 Cloudflare
rustup target add x86_64-apple-darwin
npx wrangler login

# 本地试跑（只打包和生成 dist/website，不推送 Tag / Release / Cloudflare）
bash scripts/release-local.sh --dry-run

# 正式发布当前版本到 GitHub Release 并更新 Cloudflare Pages（仅包含实际生成的安装包按钮）
bash scripts/release-local.sh
# 若已在 Windows 上生成安装包并放入 dist/，可附带上传并同步展示 Windows 下载按钮：
# bash scripts/release-local.sh --with-windows
```

### 分平台手动打包

```bash
# Apple 芯片；Intel Mac 把 target 换成 x86_64-apple-darwin
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build -p ghostie --release --locked --target aarch64-apple-darwin
bash scripts/package-macos.sh aarch64-apple-darwin
# 若 nsh 不在 PATH：NSH_BIN=/绝对路径/nsh bash scripts/package-macos.sh aarch64-apple-darwin
```

```powershell
# Windows，需要 MSVC、Windows SDK、CMake、Inno Setup 6，以及 nsh 0.4.0
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build -p ghostie --release --locked --target x86_64-pc-windows-msvc
./scripts/package-windows.ps1
```

产物输出到 `dist/`。图标源文件是 `assets/icon.png`，macOS 使用 `assets/icon.icns`，Windows 使用 `assets/icon.ico`。配置仍写在系统配置目录的 `ghostie/config.json`。要用另一份配置启动时设置 `GHOSTIE_CONFIG`。

## 开发提示

- Linux 需要 GTK 4.14 或更新版本，以及 fontconfig。`fonts-noto-cjk` 用于显示中文界面。
- 测试覆盖：预设与配置、输出路径、PNG 无损像素对比、四种输出编码、异常图片、超大尺寸、同名输出冲突、并发原子写入、取消任务，以及桌面界面交互。
- 迁移过程记录在 [NSH 实施记录](NSH_PROGRESS.md)。真实窗口、输入法和读屏仍待各平台手工验收。
