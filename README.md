# Ghostie（幽灵压图）

跨平台桌面图片优化工具。窗口用 [gpui-kit](https://github.com/longbridge/gpui-kit)（Zed GPUI 上的组件库）绘制，PNG 的无损优化交给 [oxipng](https://github.com/oxipng/oxipng)。没有 Tauri、Electron 或任何 WebView。

优化管线在独立 crate `ghostie-core` 里，不依赖界面，以后做移动端可以直接复用。界面 crate 是 `ghostie`。安装后的应用名是 Ghostie（中文名「幽灵压图」）。

## 能做什么

- 把图片或文件夹拖进窗口（文件夹会递归扫描），也可以点选文件，或用 ⌘V / Ctrl+V 粘贴剪贴板里的图片和文件路径。导入后点「开始压缩」（或 ⌘Enter / Ctrl+Enter）才会处理。文件夹在后台扫描，会跳过隐藏文件夹和 Ghostie 自己的输出（带当前后缀的文件、输出子文件夹、自定义保存目录）。粘贴的像素图片保存到自定义保存目录或「图片/Compressed」，不会留在系统临时目录。
- 文件列表显示缩略图、文件名、像素尺寸、原始体积、新体积、节省比例，以及每张图的进度。底部是总进度和总共省下的体积，还有清空、再跑一次、在访达（或资源管理器 / 文件管理器）中显示。
- 预设是一排标签。内置「默认」不能删除、不能改名。另外带了「网页」和「极限压缩」，可以改名、删除。点「+」会复制当前参数成为新预设。
- 当前预设的全部参数一直摊开。切换标签就切换数值。改动会立刻写到系统配置目录里的 JSON。
- PNG 优化力度 1–6，对应 oxipng 的优化等级，无损。JPEG / WebP / AVIF 的画质（1–100）单独设置，各格式分别保存，默认 92 / 82 / 68；旧配置按原来的等级映射迁移，升级后输出不变。
- 保存到原目录或自定义目录。会覆盖原图时，每一批开始前都要确认。保存位置已有同名文件时默认跳过并提示，可在高级设置里开启「替换已存在的文件」。可以加子文件夹、加后缀（默认 `-min`，旁边有实时文件名例子）。
- 输出格式：原格式 / PNG / WebP / AVIF / JPEG。缩放用像素，`0` 表示保持；只填一边时保持宽高比，两边都填时用精确尺寸。
- 清除元数据（不清除 / 安全 / 全部）、隔行扫描（关闭 / Adam7）、Zopfli（标了很慢）、优化透明像素、保留文件时间戳、结果更大时保留原图、只缩小不放大、替换已存在的文件、并行线程（自动或固定数量）。
- JPEG 清除元数据是无损的：只删 EXIF / XMP / 注释等数据段，不重新编码；照片方向会以最小 EXIF 保留。其他格式在不缩放、不转换时原样复制，不会被悄悄有损重压。
- 缩放和转换会应用 EXIF 方向，保留 ICC 色彩配置（PNG / JPEG / WebP），16 位 PNG 输出保持 16 位。动图（GIF / WebP / APNG）缩放或转换会丢帧，因此直接拒绝并提示。
- 界面是简体中文。外观默认跟随系统，也可以在右上角固定浅色或深色。浅色布局以附件里的空状态和进行中稿为准。

## 环境

需要 **Rust 1.92 或更新**（gpui-kit 0.8 的依赖要求）。用 rustup 的话：

```bash
rustup update stable
```

macOS 还需要 Xcode Command Line Tools（`xcode-select --install`）。文字渲染走 gpui-kit 已经打开的 `font-kit`。

Linux 上至少要有 fontconfig、X11 或 Wayland，以及一块能用的 Vulkan 设备（只装 `libvulkan1` 不够）。Ubuntu 24.04 上可以：

```bash
sudo apt install -y gcc g++ pkg-config libfontconfig1-dev libwayland-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev libxcb1-dev \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libssl-dev \
  libzstd-dev libvulkan1 mesa-vulkan-drivers vulkan-tools \
  clang cmake libgtk-3-dev fonts-noto-cjk
```

文件选择框使用 GPUI 的异步原生接口，`cmake` 用来编 libwebp，`fonts-noto-cjk` 让界面能画出中文。Windows 用 MSVC 工具链和 Windows SDK，并保证 `cmake` 在 `PATH` 里。

## 运行

在仓库根目录：

```bash
cargo run -p ghostie
```

开发配置里已经把 GPUI 相关 crate 调到 `opt-level = 3`，不然 debug 窗口会非常卡。第一次编译要编 rav1e（AVIF）和 libwebp，会久一些。

配置文件：

| 系统 | 路径 |
| --- | --- |
| macOS | `~/Library/Application Support/ghostie/config.json` |
| Linux | `~/.config/ghostie/config.json` |
| Windows | `%APPDATA%\ghostie\config.json` |

删掉这个文件会恢复出厂的三个预设。

## GitHub 自动构建与下载

仓库的 [Build desktop apps](https://github.com/laogui/ghostie/actions/workflows/build.yml) 工作流会在推送任意分支、提交 Pull Request 或手动点击 **Run workflow** 时运行。每个平台先执行 Rust 格式检查和工作区测试，再编译、打包。首次编译 GPUI、AVIF 和 libwebp 较慢，后续构建会复用 Rust 缓存。

构建完成后，在对应 Actions 运行页面底部的 **Artifacts** 下载，保留 14 天：

| 平台 | Artifact | 内含文件 |
| --- | --- | --- |
| Apple 芯片 Mac | `Ghostie-macos-arm64` | `Ghostie-macos-arm64.dmg` |
| Intel Mac | `Ghostie-macos-x64` | `Ghostie-macos-x64.dmg` |
| Windows x64 | `Ghostie-windows-x64` | `Ghostie-windows-x64-setup.exe`、`Ghostie-windows-x64-portable.zip` |

macOS 打开 DMG 后，将 Ghostie 拖到 Applications。Windows 安装版安装到当前用户目录，无需管理员权限；便携版解压后运行 `Ghostie.exe`。Windows release 版隐藏控制台窗口，并静态链接 MSVC 运行库。

### 发布正式版本

先更新根目录 `Cargo.toml` 的 `[workspace.package].version`（以及本地 cargo-bundle 使用的 `crates/ghostie/Cargo.toml` 中 bundle 版本），提交代码，再推送同版本的 `v` 标签，例如：

```bash
git tag v0.1.0
git push origin v0.1.0
```

标签必须与 workspace 版本一致。三个构建都成功后，工作流自动创建 [GitHub Release](https://github.com/laogui/ghostie/releases)，附上全部四个下载包和 `SHA256SUMS.txt`。形如 `v0.2.0-beta.1` 的标签会标记为预发布。重跑同一标签会更新对应附件。普通代码推送只生成 Actions 下载包，不创建 Release。

**当前 CI 无需配置 Secrets。** macOS 包使用 ad-hoc 临时签名，未做 Apple 公证；Windows 包未做代码签名。下载后系统可能提示未知开发者或 SmartScreen 警告。面向公众无提示分发前，需要另行接入 Developer ID 签名、公证以及 Windows 代码签名。当前 GitHub 仓库为私有仓库，Actions 和 Release 下载也需要仓库访问权限。

### 本地打包

CI 使用独立脚本打包已经编译好的程序，不依赖 `cargo-bundle`：

```bash
# Apple Silicon；Intel Mac 将 target 换为 x86_64-apple-darwin
cargo build -p ghostie --release --locked --target aarch64-apple-darwin
bash scripts/package-macos.sh aarch64-apple-darwin
```

```powershell
# Windows，需要 MSVC、Windows SDK、CMake 和 Inno Setup 6
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build -p ghostie --release --locked --target x86_64-pc-windows-msvc
./scripts/package-windows.ps1
```

产物写入 `dist/`。图标源文件是 `assets/icon.png`；macOS 使用 `assets/icon.icns`，Windows 使用 `assets/icon.ico`。

已有的本地 Developer ID 签名流程仍可用：

```bash
cargo install cargo-bundle
./scripts/bundle-macos.sh
```

该脚本从本地 `.env` 读取 `APPLE_SIGNING_IDENTITY`，先生成 `.app`，再签名并打成 `.dmg`；不做公证。配置模板见 `.env.example`。`.env` 和 `signing/` 不进入 git。产物位于 `target/release/bundle/osx/Ghostie.app` 和 `target/release/bundle/dmg/Ghostie.dmg`。

## 测试

```bash
cargo test --workspace
cargo clippy -p ghostie-core -p ghostie --all-targets -- -D warnings
cargo build -p ghostie
```

测试覆盖：预设与配置、输出路径、保留原图、PNG 无损像素对比、四种输出编码、异常图片、超大尺寸、同名输出冲突、并发原子写入和取消任务；原生 GPUI 测试覆盖输入焦点、连续导入、完成结果与缩略图竞态、运行时清空保护、统计和剪贴板路径。

运行时禁止清空列表；点击停止后，正在处理的图片会完成，尚未开始的图片会取消。批量导出遇到相同输出路径时，冲突项会报错并跳过，避免图片互相覆盖。尺寸输入单边最大 32768 像素，编码/缩放输出总计最多 1 亿像素。

## 格式和已知缺口

| 方向 | 行为 |
| --- | --- |
| PNG → PNG | oxipng 无损。不缩放时直接优化字节，不重新解码。 |
| 缩放 | `fast_image_resize`，然后按目标格式编码。PNG 还会再跑一遍 oxipng。 |
| JPEG | `image` 自带的纯 Rust `jpeg-encoder`，质量随压缩等级从 95 降到 72。没有用 mozjpeg（要 nasm/cmake，和「无损 PNG」这条主路径无关）。 |
| WebP | `webp` crate 链接 libwebp，**有损**。等级 1≈质量 92，等级 6≈质量 62。`image` 自己的 WebP 编码器只有无损，体积通常不够看，所以网页预设走 libwebp。 |
| AVIF 输出 | `ravif` / rav1e，**有损**。编码可用，速度偏慢。 |
| AVIF 输入 | **不能解码**。解码要 libdav1d（`image` 的 `avif-native`）。选「原格式」且不缩放、不剥元数据时会原样复制；一旦需要重编码会报错说明。 |
| GIF | 不缩放、不转换、不剥元数据时整文件复制，动画还在。除此之外只用第一帧。没有 GIF 输出选项。 |
| BMP / TIFF | 可以读。输出请选 PNG / WebP / AVIF / JPEG，或保持原格式。 |
| 写盘 | 先写同目录临时文件再 `rename`。失败不会把原图截断。勾选「结果更大时保留原图」时，只对纯优化生效：同路径且没有变小就不动原文件，换了目录则复制原字节。用户明确要求的缩放或格式转换总会写出结果，即使变大。不替换时用不覆盖的原子重命名，开始后才出现的同名文件也不会被覆盖。 |

Zopfli、隔行扫描、透明像素优化只作用于 PNG 输出。线程数是这一批任务使用的 rayon 池大小，oxipng 在同一池里并行试滤波器。

## 和设计稿的差别

浅色空状态、进行中列表是主设计。深色用同一套布局，只换颜色，没有做成深色稿那种更紧凑的双列。

「极限压缩」预设是等级 6、Zopfli、去掉全部元数据、输出 PNG、子文件夹 `optimized`。深色稿里滑块停在 1，和这个名字以及打开的 Zopfli 对不上，所以按名字取了最高等级。

滑块、开关、输入框是 gpui-kit 控件，轨道和主按钮的绿色不会和稿子像素级一致。分段按钮（保存位置、元数据、隔行扫描）按稿子做成了绿色胶囊。右上角齿轮在内容区里，不是 macOS 标题栏按钮。

## 许可证

本仓库自己的代码是 **MIT**，见 `LICENSE`。

| 依赖 | 声明的许可证 |
| --- | --- |
| oxipng 10 | MIT |
| gpui-kit 0.8、gpui-component、gpui-base | Apache-2.0 |
| gpui-pre 0.3.10（gpui-kit 锁定的 Zed GPUI 快照） | Apache-2.0 |

当前 lockfile 里没有 Zed 仓库里讨论过的 `ztracing` / `zlog`（GPL-3.0-or-later）那条依赖链。那是 Zed 源码树里的问题，不是这次 crates.io 上的 `gpui-pre 0.3.10` 快照。以后如果自己把 GPUI 指到 Zed 的 git 版本，请再跑一次依赖检查。分发二进制前也可以用 `cargo deny` 或 `cargo license` 看一眼整棵树。

oxipng、gpui-kit 和它们的传递依赖各自保留自己的版权声明。本项目的 MIT 只覆盖 `crates/` 里我们写的代码。
