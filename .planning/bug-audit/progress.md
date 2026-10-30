# Progress
2026-10-29：启动 core release 基线测试；读取项目说明和核心处理代码。

核心原有17项+新增5项通过。扩展格式输出、并发写入和超大尺寸测试。
真实窗口尺寸输入失败；同一问题经 GPUI TestWindowExt 点击真实 GhostApp 并输入 320 稳定复现，断言失败。移除根节点无条件 focus 后运行全套。
UI test-support 锁定依赖冲突已通过共同降级 taffy=0.15.0、unicode-properties=0.1.3 解决。

实机复测：异步文件框打开/取消成功，多选 bridge-1.png 与 npc19.png 导入成功；处理期间两个清空按钮禁用；目录框打开/取消成功。完成 2/2，bridge 168KB→154KB，npc19 52KB→42KB，合计节省约23KB（10.6%）。
原生测试：重命名新预设并回车后，内存与JSON均为“回归测试”。
实机测试新增预设与输出目录已通过备份恢复。源素材未用于覆盖测试，UI素材及输出保留在ui-fixtures/ui-output。
已更新并本地签名 target/release/bundle/osx/GhostPNG.app。旧DMG没有重新打包。

最终 cargo test --release --workspace：37 passed，0 failed；cargo clippy --release --workspace --all-targets -- -D warnings 通过；cargo fmt --all -- --check 通过。日志保存在 tests.log 和 clippy.log。恢复后的配置与备份逐字节一致。

追加菜单排查：主题浮层点击穿透到导入区已实机复现；增加 deferred 层级和 occlude。选项菜单保留外部定位容器，线程菜单 bottom(30) 向上展开。实机确认线程选4更新、输出格式完整覆盖卡片、深色切换正常、目录确认写入配置且进程存活。本轮未复现用户报告的闪退，不将菜单修复视为已证明解决所有闪退。38 tests及严格Clippy通过；app已更新，测试配置恢复。
