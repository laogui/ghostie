# Ghostie（幽灵压图）

跨平台桌面图片优化工具。窗口用 [gpui-kit](https://github.com/longbridge/gpui-kit)（Zed GPUI 上的组件库）绘制，PNG 的无损优化交给 [oxipng](https://github.com/oxipng/oxipng)。没有 Tauri、Electron 或任何 WebView。

优化管线在独立 crate `ghostie-core` 里，不依赖界面，以后做移动端可以直接复用。界面 crate 是 `ghostie`。安装后的应用名是 Ghostie（中文名「幽灵压图」）。

## 能做什么

- 把图片或文件夹拖进窗口（文件夹会递归扫描），也可以点选文件，或用 ⌘V / Ctrl+V 粘贴剪贴板里的图片和文件路径。拖入后按当前预设自动开始。
- 文件列表显示缩略图、文件名、像素尺寸、原始体积、新体积、节省比例，以及每张图的进度。底部是总进度和总共省下的体积，还有清空、再跑一次、在访达（或资源管理器 / 文件管理器）中显示。
- 预设是一排标签。内置「默认」不能删除、不能改名。另外带了「网页」和「极限压缩」，可以改名、删除。点「+」会复制当前参数成为新预设。
- 当前预设的全部参数一直摊开。切换标签就切换数值。改动会立刻写到系统配置目录里的 JSON。
- 压缩等级 1–6，对应 oxipng 的优化等级。两端标的是「快速」和「最小体积」：oxipng 是无损的，不存在质量高低。
- 保存到原目录（会提示覆盖原图）或自定义目录。可以加子文件夹、加后缀（默认 `-min`，旁边有实时文件名例子）。
- 输出格式：原格式 / PNG / WebP / AVIF / JPEG。缩放用像素，`0` 表示保持；只填一边时保持宽高比，两边都填时用精确尺寸。
- 清除元数据（不清除 / 安全 / 全部）、隔行扫描（关闭 / Adam7）、Zopfli（标了很慢）、优化透明像素、保留文件时间戳、结果更大时保留原图、并行线程（自动或固定数量）。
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

## 打成 macOS .app

[cargo-bundle](https://github.com/burtonageo/cargo-bundle) 可以打一个 `.app`。图标元数据已经写在 `crates/ghostie/Cargo.toml` 里，源文件是仓库根目录的 `assets/icon.png`。

```bash
cargo install cargo-bundle
cargo bundle -p ghostie --release
```

给别人安装的 release 包用本仓库 `.env` 里的 Developer ID 签名。脚本打出 `.app` 后再做 `.dmg`，这样磁盘映像里是签过名的应用。

```bash
./scripts/bundle-macos.sh
```

`.env` 按 `.env.example` 填写：`APPLE_SIGNING_IDENTITY`、`APPLE_TEAM_ID`，以及公证用的 `APPLE_API_ISSUER`、`APPLE_API_KEY`、`APPLE_API_KEY_PATH`。`.p8` 放在 `signing/`，这个目录和 `.env` 都不进 git。产物在 `target/release/bundle/osx/Ghostie.app` 和 `target/release/bundle/dmg/Ghostie.dmg`。这一步做签名，不做公证。

未签名产物一般在 `target/release/bundle/osx/Ghostie.app`。项目使用紫色幽灵怀抱捆绑图片的图标，原图保存在 `assets/icon.png`。打包配置已包含 macOS 的 `assets/icon.icns`、Windows 的 `assets/icon.ico`，以及 `assets/icons/` 下的各尺寸 PNG。ICO 包含 16、24、32、48、64、128、256 像素版本；PNG 另外提供 512 和 1024 像素版本。

Windows 上 `cargo bundle` 打的是安装包所需的目录；Linux 是 `.deb` 一类的包，取决于 cargo-bundle 的版本。三个平台的窗口代码是同一套，GPU 后端分别是 Metal、Vulkan 和 DirectX/Vulkan（由 GPUI 选择）。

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
| 写盘 | 先写同目录临时文件再 `rename`。失败不会把原图截断。勾选「结果更大时保留原图」时，同路径且没有变小就不动原文件；换了目录但格式相同则复制原字节；格式变了且更大则不写出那个更大的新文件。 |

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
