# 更新日志

本项目所有值得关注的变更都记录在这里。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### 开发预览

- 新增独立 NSH 0.4.0 候选应用：沿用原 GPUI 的 580×660 窗口、布局、配色、图标和中英文文案，接通缩略图文件列表、完整压缩/输出/高级参数、预设管理、主题语言和配置自动保存。
- 接入文件、文件夹、剪贴板路径与位图导入，保留停止、重试、每批覆盖确认及原子写入保护，并加入界面和现有核心安全回归。
- 候选 macOS 要求 14+；真实窗口和跨平台发布验收尚未完成，正式发布继续使用 GPUI。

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
