# 构建、打包与发布

这份文档写给维护者。普通用户请看 [README](../README.md)。

## CI

[Build desktop apps](../.github/workflows/build.yml) 工作流会在推送任意分支、提交 Pull Request 或手动点击 **Run workflow** 时运行。每个平台依次执行 `cargo fmt` 检查、工作区测试、release 编译和打包。

构建完成后，可以在 Actions 运行页面底部的 **Artifacts** 下载安装包，保留 14 天：

| 平台 | Artifact | 包含的文件 |
| --- | --- | --- |
| Apple 芯片 Mac | `Ghostie-macos-arm64` | `Ghostie-macos-arm64.dmg` |
| Intel Mac | `Ghostie-macos-x64` | `Ghostie-macos-x64.dmg` |
| Windows x64 | `Ghostie-windows-x64` | `Ghostie-windows-x64-setup.exe`、`Ghostie-windows-x64-portable.zip` |

Windows 安装版安装到当前用户目录，不需要管理员权限。release 版不显示控制台窗口，并静态链接 MSVC 运行库。

## 发布新版本

1. 修改根目录 `Cargo.toml` 中的 `[workspace.package].version`，同时修改 `crates/ghostie/Cargo.toml` 中 `[package.metadata.bundle].version`。
2. 提交改动，然后推送同版本号的标签：

   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. 标签必须和 workspace 版本号一致。三个平台都构建成功后，工作流会自动创建 GitHub Release，并上传四个安装包和 `SHA256SUMS.txt`。

`v0.2.0-beta.1` 这类带 `-` 的标签会标记为预发布。重新运行同一个标签的构建会覆盖对应附件。普通推送只生成 Artifacts，不会创建 Release。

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

## 本地打包

CI 用独立脚本打包已经编译好的程序，不依赖 `cargo-bundle`：

```bash
# Apple 芯片；Intel Mac 把 target 换成 x86_64-apple-darwin
cargo build -p ghostie --release --locked --target aarch64-apple-darwin
bash scripts/package-macos.sh aarch64-apple-darwin
```

```powershell
# Windows，需要 MSVC、Windows SDK、CMake 和 Inno Setup 6
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build -p ghostie --release --locked --target x86_64-pc-windows-msvc
./scripts/package-windows.ps1
```

产物输出到 `dist/`。图标源文件是 `assets/icon.png`，macOS 使用 `assets/icon.icns`，Windows 使用 `assets/icon.ico`。

### 使用 Developer ID 签名（macOS，可选）

```bash
cargo install cargo-bundle
cp .env.example .env   # 填入 APPLE_SIGNING_IDENTITY
./scripts/bundle-macos.sh
```

脚本会生成 `.app`，签名后打包成 `.dmg`，但不做公证。产物位于 `target/release/bundle/osx/Ghostie.app` 和 `target/release/bundle/dmg/Ghostie.dmg`。`.env` 和 `signing/` 已加入 `.gitignore`，不会提交到仓库。

## 开发提示

- 开发配置把 GPUI 相关 crate 设为 `opt-level = 3`，否则 debug 版窗口会非常卡。
- Linux 需要真实可用的 Vulkan 设备，只安装 `libvulkan1` 不够。`fonts-noto-cjk` 用于显示中文界面。
- 测试覆盖：预设与配置、输出路径、PNG 无损像素对比、四种输出编码、异常图片、超大尺寸、同名输出冲突、并发原子写入、取消任务，以及 GPUI 界面交互。

## NSH 候选应用

NSH 应用暂为独立 workspace，**不进入正式发布**，macOS 最低 14.0。沿用原 GPUI 样式的界面与功能已接通；实施状态和未验收项目见 [NSH 实施记录](NSH_PROGRESS.md)。

```bash
cargo fmt --manifest-path crates/ghostie-nsh/Cargo.toml --all -- --check
cargo clippy --manifest-path crates/ghostie-nsh/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path crates/ghostie-nsh/Cargo.toml --locked
MACOSX_DEPLOYMENT_TARGET=14.0 cargo run --manifest-path crates/ghostie-nsh/Cargo.toml --locked
```

默认使用系统配置目录下的 `ghostie-nsh-preview/config.json`。需要对照旧设置时先复制配置，再用 `GHOSTIE_NSH_CONFIG=/绝对路径/测试配置.json` 指向副本。候选支持全部参数、预设、外观和语言设置，并自动保存到候选配置文件。

NSH CLI 固定 0.4.0，资源打包命令：

```bash
bash scripts/package-nsh-macos.sh
# 若 nsh 不在 PATH：NSH_BIN=/绝对路径/nsh bash scripts/package-nsh-macos.sh
# 在 Windows 主机执行：
nsh package crates/ghostie-nsh --target windows --out dist/nsh-preview --icon assets/icon.png
```

macOS 包装脚本由 NSH 生成资源包，再用候选自身锁文件构建的 Rust 入口替换默认宿主，确保打包版与源码运行都使用原来的 580×660 窗口。脚本复用仓库的 ICNS，避开本机 NSH 图标转换错误，附带应用和 Lucide 图标许可证，并验证签名和图片资源。CLI 的中间构建仍会生成单独锁文件；以上命令生成独立候选包，正式发布流程仍待平台验收后切换。候选检查工作流为 `Check NSH preview`，支持手动运行；当前不上传安装包、不发布 Release。真实安装包与跨平台交互验收仍需单独完成。
