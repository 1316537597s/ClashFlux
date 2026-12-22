# 更新日志

## v1.0.0 (2026-12-22)

首个正式开源版本（MIT License），全面打磨 Windows 桌面体验并补齐 Ubuntu / Linux 主窗口实机支持。

### 新增与增强
- **Windows 可执行文件专业化打包**：通过 `build.rs` 自动生成并嵌入同源蓝绿折带多尺寸图标（16–256px）及完整 PE 版本元数据（产品名、版本号、描述与 MIT 版权），开启 Release LTO 与单单元编译优化体积。
- **Ubuntu / Linux 实机支持**：
  - 自动探测 Clash Verge Linux Unix Domain Socket（优先活跃的服务模式 `/run/clash-verge-service/users/<uid>/verge-mihomo.sock`，跳过过期侧车套接字，兼容侧车路径与本机 HTTP）。
  - 基于 `/proc/net/route` 与 `/sys/class/net/*/device` 精准识别默认路由物理网卡，自动过滤 `down` 网卡与虚拟接口（`Meta` / `docker0` / `br-*` / `veth*`）。
  - 适配 Ubuntu 多字重字体栈（`Ubuntu` 可变字体 + `NotoSansCJK` 简体中文多字重 + `DejaVuSansMono`），支持按需零拷贝内存映射系统字体。
  - 支持 XDG 开机自启（`~/.config/autostart/clashflux.desktop`）及通过 `xdg-open` 一键打开数据目录。
- **桌面组件与交互体验升级**：
  - 系统托盘悬停提示实时显示当前代理/网卡上下行网速。
  - 桌面悬浮窗支持右键及设置页一键「锁定位置」（防误拖）与「重置位置」。
  - 实时连接与各类排行表格支持点击列头按下载、上传、合计或时间升降序排列。
  - 实时连接详情卡与表格行右键支持一键复制目标域名、IP:端口、应用名与代理节点。
  - 主窗口自动记忆用户调整后的尺寸，隐藏唤回或重启后保持一致。
  - 「设置 → 数据管理」新增「整理数据库」按钮（执行 `wal_checkpoint(TRUNCATE)` + `VACUUM`），手动清理记录后自动回收磁盘空间。
  - 「设置 → 关于」补充 MIT License 标识与 GitHub Releases 入口链接。
- **GitHub Releases 自动构建发布**：新增标签触发的 `.github/workflows/release.yml`，同步产出 Windows x64 单文件便携 EXE、Linux x86_64 压缩包与 `SHA256SUMS.txt`。

### 修复
- 修复开启「开机自动启动」时传入的 `--startup` 参数未生效导致开机弹出主窗口的问题，并在启动时自动校验同步便携 EXE 移动后的自启路径。
- 修复多屏热插拔或分辨率变化时悬浮窗可能停留在屏外的问题（新增 `WM_DISPLAYCHANGE` 监听与边界重校准）。
- 修复关闭系统托盘图标但触发流量提醒时，临时托盘图标在 1 秒后被立即移除导致系统通知闪退的问题（保留约 12 秒后再移除）。

## v0.2.1 (2026-12-21)

- 全面重构 Fluent 2 界面与多字重排版，设置页改为即时/失焦自动保存并重设计各子页。
- 修复 Windows 11 任务栏嵌入遮挡问题，改用逐像素透明贴靠浮层（自动避让全屏与自动隐藏任务栏）。
- 重绘磨砂玻璃桌面悬浮窗，内置 36 秒实时曲线与拖拽位置持久化。
- 优化按需系统字体内存映射、跨日排行增量复用与百万行查询性能。
