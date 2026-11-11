# 更新日志

本项目所有值得关注的变更都记录在这里。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### 修复

- 显式选择 JPEG 或 WebP 输出时，即使源文件已是该格式，也会按对应画质重新编码。「保持原格式」仍走原来的无损清理或原样复制。同格式重编码属于可选优化，结果不比原图小时会按「结果变大时保留原图」回退。AVIF 原图暂不能解码，显式选择 AVIF 且不缩放时仍原样复制。
- 「清除全部元数据」不再删除色彩信息：PNG 保留 iCCP、sRGB、cICP、gAMA、cHRM，JPEG 保留 ICC，重新编码为 PNG、JPEG 或 WebP 时也保留 ICC。导出为 AVIF 时暂不保留 ICC（当前编码器不能写入色彩配置）。iPhone 和 Mac 的 Display P3 图片不会因为清除元数据而发灰。
### 变更

- 桌面界面改为 Native Shell，不再使用 GPUI。macOS 最低版本为 14.0，Windows 最低版本为 10 1809。配置文件路径不变。

### 改进

- 统一批处理、队列阶段、弹层与提示横幅的状态机，切换界面语言时实时刷新提示文案，任务停止完成后自动清除停止提示。
- 按 `Escape` 依次关闭当前顶层弹层（覆盖确认弹窗 → 下拉菜单 → 预设重命名并保存 → 设置面板）；因取消后缀触发的覆盖确认在按 `Escape` 时自动恢复 `-min` 后缀。
- 当批次全部处理失败时保留主窗口的预设与输出位置控制栏，主按钮保持为「开始压缩」以支持直接重试。
- 启动批处理时按每个输入文件的实际输出路径检测原地覆盖（包含显式选择同名输出格式或自定义目录与源目录相同的情况），未确认前不覆盖原图。

## [0.1.0] - 2026-10-31

首个公开版本。

### 新增

- 拖拽、选择或粘贴导入图片和文件夹（递归扫描）。
- 基于 oxipng 的 PNG 无损优化（等级 1–6，可选 Zopfli）。
- 支持输出原格式、PNG、WebP、AVIF、JPEG，JPEG / WebP / AVIF 画质分别设置。
- 缩放、清除元数据、隔行扫描、透明像素优化、保留时间戳、结果变大时保留原图。
- 内置「默认」「网页」「极限压缩」预设，可以自定义预设。
- 原子写入、同名冲突检测、覆盖原图前确认。
- 简体中文 / English 界面，浅色 / 深色主题。
- 提供 macOS（Apple 芯片、Intel）和 Windows x64 安装包。

[Unreleased]: https://github.com/laogui/ghostie/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/laogui/ghostie/releases/tag/v0.1.0
