<div align="center">

<img src="assets/icons/icon-128.png" width="96" height="96" alt="Ghostie">

# Ghostie · 幽灵压图

**拖进来，就变小。** 一款本地运行、开源免费的桌面图片压缩工具。

[![CI](https://github.com/laogui/ghostie/actions/workflows/ci.yml/badge.svg)](https://github.com/laogui/ghostie/actions/workflows/ci.yml)
[![Build](https://github.com/laogui/ghostie/actions/workflows/build.yml/badge.svg)](https://github.com/laogui/ghostie/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/laogui/ghostie?include_prereleases)](https://github.com/laogui/ghostie/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)

[下载](#下载) · [功能](#功能) · [从源码构建](#从源码构建) · [参与贡献](#参与贡献)

</div>

<!-- TODO: 在这里放一张应用截图或 GIF，例如 docs/screenshot.png -->

## 为什么是 Ghostie

- **完全本地**：图片不上传，不需要账号，离线可用。
- **PNG 真无损**：基于 [oxipng](https://github.com/oxipng/oxipng)，像素级不变，只去掉多余字节。
- **原生且轻量**：用 Rust + [Native Shell](https://nsh.dev) 绘制界面，没有 Electron、Tauri 或 WebView。
- **不会弄坏原图**：默认另存为新文件；只要实际输出路径与源文件相同（包含同格式输出或自定义目录指向原目录），覆盖原图前都会要求确认；先写临时文件再原子替换，失败也不会截断原文件。

## 下载

前往 [Releases](https://github.com/laogui/ghostie/releases/latest) 下载最新版本：

| 平台 | 文件 |
| --- | --- |
| macOS 14+（Apple 芯片） | `Ghostie-macos-arm64.dmg` |
| macOS 14+（Intel） | `Ghostie-macos-x64.dmg` |
| Windows 10 1809+ / 11 x64 | `Ghostie-windows-x64-setup.exe`（安装版）或 `Ghostie-windows-x64-portable.zip`（便携版） |
| Linux | 暂无预编译包，请[从源码构建](#从源码构建) |

> [!NOTE]
> 安装包目前**没有**做 Apple 公证和 Windows 代码签名，首次打开时可能看到安全提示：
> - **macOS**：如果提示「无法验证开发者」，在访达中右键点击 Ghostie →「打开」；如果提示「已损坏」，运行 `xattr -cr /Applications/Ghostie.app`。
> - **Windows**：在 SmartScreen 弹窗中点击「更多信息」→「仍要运行」。

## 功能

- **批量导入**：拖入图片或文件夹（递归扫描）、点击选择文件，或用 ⌘V / Ctrl+V 粘贴剪贴板里的图片。
- **多种格式**：读取 PNG、JPEG、WebP、GIF、BMP、TIFF；输出原格式、PNG、WebP、AVIF 或 JPEG。
- **预设**：内置「默认」「网页」「极限压缩」三个预设，也可以新建、重命名或删除自己的预设，改动自动保存。
- **精细控制**：PNG 优化等级（1–6，无损）、JPEG / WebP / AVIF 画质分别设置、缩放（保持宽高比或指定精确尺寸，开启「仅缩小」后需要放大的精确尺寸任务将报错）、清除元数据、隔行扫描、Zopfli、优化透明像素、并行线程数等。
- **安全输出**：保存到原目录或自定义目录，可以加子文件夹和文件名后缀（默认 `-min`）；同名文件默认跳过；结果变大时可以保留原图（移除元数据优先）；可以保留文件时间戳。
- **结果清楚**：每张图都显示缩略图、尺寸、压缩前后体积和节省比例，底部汇总总共节省的体积。
- **细节处理**：缩放或转换时应用 EXIF 方向、保留 ICC 色彩配置（转为 AVIF 除外）与 PNG 色彩块，严格无损优化保留解码后的高位深像素样本（像素可精确等价表示时，可能采用更紧凑的位深或调色板）；「保持原格式」且不缩放时，JPEG 和 WebP 清除元数据都不重新编码，不损失画质。
- **界面**：支持简体中文和 English，外观支持浅色、深色或跟随系统。

### 格式说明

| 场景 | 行为 |
| --- | --- |
| PNG → PNG | oxipng 无损优化，不缩放时直接优化字节，不重新解码 |
| 保持原格式的 JPEG | 只在开启清除元数据时无损清理附加信息，不重新编码，不损失画质；关闭时原样复制 |
| 保持原格式的 WebP | 开启清除元数据时无损移除 EXIF / XMP 元数据，不重新编码；关闭时原样复制 |
| 显式选择 JPEG / WebP，源文件已是该格式 | 按对应画质重新编码；结果不比原图小时，可按「结果变大时保留原图」回退 |
| 缩放或转换格式（重新编码） | 应用 EXIF 方向并保留 ICC 色彩配置（转为 AVIF 除外）；重新编码后不保留非色彩类的 EXIF / XMP 元数据 |
| JPEG / WebP / AVIF 输出 | **有损**编码，画质可以分别调节（默认 92 / 82 / 68）。转为 AVIF 时暂不保留 ICC |
| 清除元数据（安全 / 全部） | 在无损直通优化（PNG / JPEG / WebP）时去掉不影响显示的附加信息，保留 ICC 等色彩配置，广色域图片不会因此变色 |
| 多页 TIFF | 「保持原格式」且不缩放时完整原样复制；需要缩放或转换格式时会拒绝处理并报错，不会静默丢页 |
| AVIF 输入 | 暂不支持解码。不缩放时原样复制（包括显式选择 AVIF）；需要缩放或转为其他格式时会报错 |
| 动图（GIF / WebP / APNG） | 只在不缩放、不转换时保留动画；需要缩放或转换时会拒绝处理并提示 |

更多细节见[已知限制](#已知限制)。

## 从源码构建

需要 **Rust 1.92 或更新版本**。macOS 需要 14 或更新版本：

```bash
git clone https://github.com/laogui/ghostie.git
cd ghostie
cargo run -p ghostie            # 开发运行
cargo build -p ghostie --release
```

各平台还需要以下依赖：

<details>
<summary><b>macOS</b></summary>

```bash
xcode-select --install
brew install cmake
```

</details>

<details>
<summary><b>Windows</b></summary>

需要 MSVC 工具链、Windows SDK，并确保 `cmake` 在 `PATH` 中。

</details>

<details>
<summary><b>Linux（以 Ubuntu 24.04 为例）</b></summary>

需要 GTK 4.14 或更新版本、fontconfig 和中文字体：

```bash
sudo apt install -y gcc g++ pkg-config libgtk-4-dev libfontconfig1-dev \
  clang cmake nasm fonts-noto-cjk
```

</details>

首次编译需要编译 Native Shell、rav1e（AVIF）和 libwebp，耗时会比较长。打包和发布流程见 [docs/BUILDING.md](docs/BUILDING.md)。

### 配置文件

| 系统 | 路径 |
| --- | --- |
| macOS | `~/Library/Application Support/ghostie/config.json` |
| Linux | `~/.config/ghostie/config.json` |
| Windows | `%APPDATA%\ghostie\config.json` |

删除这个文件即可恢复默认预设。

## 项目结构

```
crates/
├── ghostie-core/   # 图片优化管线，不依赖界面，可以单独复用
└── ghostie/        # Native Shell 桌面应用
scripts/            # macOS / Windows 打包脚本
website/            # 项目主页（静态页面）
docs/               # 产品文档与构建说明
```

## 已知限制

- AVIF 输入暂不能解码（需要 libdav1d），需要重新编码时会报错。
- GIF 只在原样复制时保留动画，不支持输出 GIF。
- 多页 TIFF 只在「保持原格式」且不缩放时完整复制，不支持缩放或转换格式。
- JPEG 编码使用纯 Rust 的 `jpeg-encoder`，没有使用 mozjpeg，所以同等画质下的体积不是最优。
- AVIF 编码（rav1e）比较慢。
- 单边尺寸最大 32768 像素，单张输出最多 1 亿像素。

## 参与贡献

欢迎提交 Issue 和 Pull Request，详见 [CONTRIBUTING.md](CONTRIBUTING.md)。提交 PR 前请确认以下命令都能通过：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

报告 Bug 时请附上系统版本、Ghostie 版本，最好再提供一张能复现问题的图片。

## 致谢

- [oxipng](https://github.com/oxipng/oxipng)：PNG 无损优化
- [Native Shell](https://nsh.dev)：原生 UI 框架
- [image](https://github.com/image-rs/image)、[fast_image_resize](https://github.com/Cykooz/fast_image_resize)、[libwebp](https://chromium.googlesource.com/webm/libwebp)、[ravif](https://github.com/kornelski/cavif-rs)：解码、缩放和编码

## 许可证

[MIT](LICENSE) © Ghostie contributors

第三方依赖各自保留自己的许可证（oxipng 使用 MIT，Native Shell 使用 Apache-2.0）。分发二进制前，建议用 `cargo deny check licenses` 检查整棵依赖树。
