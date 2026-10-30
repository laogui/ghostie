# Progress
2026-10-29：启动 core release 基线测试；读取项目说明和核心处理代码。

核心原有17项+新增5项通过。扩展格式输出、并发写入和超大尺寸测试。
真实窗口尺寸输入失败；同一问题经 GPUI TestWindowExt 点击真实 GhostApp 并输入 320 稳定复现，断言失败。移除根节点无条件 focus 后运行全套。
UI test-support 锁定依赖冲突已通过共同降级 taffy=0.15.0、unicode-properties=0.1.3 解决。
