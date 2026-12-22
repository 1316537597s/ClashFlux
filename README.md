# ClashFlux

[![Platform](https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Linux%20x86__64-0078D4?style=flat-square)](https://github.com/1316537597s/ClashFlux/releases)
[![Built with Rust](https://img.shields.io/badge/Rust-egui%20%2B%20SQLite-DEA584?style=flat-square)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-10B981?style=flat-square)](LICENSE)

**ClashFlux 是一款专为 Clash Verge / Mihomo 用户打造的轻量级桌面流量监控工具（支持 Windows 与 Ubuntu / Linux）。**

日常使用代理时，机场面板通常只能看到总流量在减少，却很难知道**究竟是哪个软件、哪个网站、哪条节点消耗了代理流量**。ClashFlux 平时以极低资源占用常驻系统任务栏或桌面磨砂悬浮窗，方便随时查看实时网速与套餐余量；需要排查异常消耗时打开主窗口，即可按**应用、网站、代理节点与历史周期**一站式溯源。单文件便携运行，无需浏览器与 Web 服务，所有数据纯本地存储、零遥测。

![ClashFlux 流量概览实机截图（浅色模式，图中数据为示例）](docs/screenshots/overview-light.png)

<details>
<summary>查看更多实机截图（深色模式 / 磨砂悬浮窗 / 历史统计 / 设置页）</summary>

<br>

**深色主题概览**

![ClashFlux 流量概览实机截图（深色模式）](docs/screenshots/overview-dark.png)

**深色与浅色磨砂玻璃悬浮窗（带 36 秒实时迷你曲线）**

![ClashFlux 深浅色桌面悬浮窗实机渲染](docs/screenshots/floating-widgets.png)

**历史趋势与周期统计**

![ClashFlux 历史统计与堆叠柱状图](docs/screenshots/history-light.png)

**设置页（修改即自动保存，支持组件实时预览）**

![ClashFlux 设置页与悬浮窗实时预览](docs/screenshots/settings-dark.png)

</details>

## 核心特性

- **开箱即用，自动识别 Clash Verge**：Windows 自动探测本地命名管道，Ubuntu / Linux 自动探测活跃的 Unix 套接字（优先服务模式 `/run/clash-verge-service/users/<uid>/verge-mihomo.sock`，兼容侧车模式），只读读取本地订阅缓存，也兼容独立 Mihomo 的本机 HTTP 控制接口。
- **三口径清晰区分**：独立统计**网卡全局**、**Clash 代理**与**Clash 直连**流量，支持今日、本周、本月、历史累计及自定义日期查询。
- **应用 ↔ 网站双向钻取与高效排查**：自动合并应用多进程，网站默认按主域名聚合；点击应用查看其访问的域名，展开域名后点击即可反查访问它的应用，同时支持按代理节点排行、点击列头切换排序及右键/详情快捷复制域名、IP 与应用名。
- **原生桌面常驻体验（Windows）**：支持 Windows 11 逐像素透明任务栏贴靠（自动避让全屏与自动隐藏任务栏、自适应深浅任务栏主题）、磨砂玻璃置顶悬浮窗（内置 36 秒实时曲线、位置记忆、一键锁定防误拖与多屏自动校准）及实时网速托盘提示，所有组件均可独立开关。
- **极低资源占用**：单文件便携运行 + 本地 SQLite（支持一键压缩整理回收空间），后台静默采集私有内存约 `3.7 MiB`、CPU 约 `0.01%`，窗口关闭到后台即释放图形渲染资源，系统字体采用按需零拷贝内存映射（实测数据见 [性能回归报告](docs/PERFORMANCE.md)）。
- **纯本地与零遥测**：只读访问本机接口，不修改代理配置、不主动请求机场地址、不向外部网站拉取图标，无任何数据上传。

## 快速开始

1. 前往 [Releases](https://github.com/1316537597s/ClashFlux/releases) 下载对应平台的最新便携包（Windows 为单个 `ClashFlux.exe`，Ubuntu / Linux 为 `.tar.gz` 压缩包；或按文末步骤从源码构建），放在当前用户可写的目录中，打开 Clash Verge 后直接运行。程序会在同级 `data` 目录创建本地 SQLite 数据库。
2. 查看窗口标题旁的连接状态胶囊。ClashFlux 会自动识别 Clash Verge 的本机命名管道（Windows）或 Unix 套接字（Linux）；若使用独立 Mihomo 或其他兼容内核，可在「设置 → Clash 连接」填写本机回环控制地址（例如 `127.0.0.1:9090`，**回车或移开焦点后自动保存**）。请填写控制端口，勿填写代理端口或订阅链接。
3. 如控制接口启用了认证：Windows 在同一页输入 Secret 即可自动经 DPAPI 加密保存；Linux 请通过环境变量 `CLASHFLUX_SECRET` 传入。更改控制地址后需重新输入。
4. 在「流量概览」右上角切换**网卡 / 代理 / 直连**。点击周期汇总卡片可直达历史统计，点击应用可查看其访问的网站；网站排行默认合并主域名，点击展开子域名后可继续反查对应应用；表格点击列头可切换升降序，右键或展开连接详情可快捷复制目标与 IP。
5. Windows 下关闭主窗口默认最小化到后台继续监测（自动记住窗口大小），单击托盘图标、双击悬浮窗或再次启动同目录 EXE 均可唤回窗口。如需彻底停止采集，右键托盘/悬浮窗选择「退出监测」，或在「设置 → 常规 → 监测控制」中点击「退出监测」。

## 日常使用

- **设置自动保存**：设置页采用即时/失焦自动保存设计，切换主题、开关、配色、字号与显示项目立即生效；涉及缩短历史保留期限或清理数据的操作仍会弹出确认框列出受影响范围，防止误删。
- **极简后台常驻**：Windows 下仅需常驻统计时，可在「设置 → 常规」开启「启动时隐藏主窗口」，启动阶段不初始化图形窗口与字体；关闭主窗口到后台时释放渲染资源，最小化时暂停报表查询。
- **刷新与写入机制**：概览网速每秒更新，排行报表约每 5 秒刷新，隐藏主窗口时不查询排行。后台合并相同项增量，正常情况下最多每 5 次采样落盘一次；重新打开窗口、变更设置、清理和正常退出前会先提交。强行结束进程或突然断电可能丢失最近几秒的增量。数据库暂时不可写时会暂存待写入批次，达到上限后暂停采集并自动重试。
- **任务栏与悬浮窗（Windows）**：任务栏网速、桌面悬浮窗与系统托盘相互独立，托盘悬停显示实时网速，悬浮窗支持锁定位置防误拖、重置位置及多屏分辨率变化自动校准。若任务栏空间不足或非水平布局，可在「设置 → 任务栏」一键切换为桌面悬浮窗。
- **开机自启**：默认关闭。Windows 写入当前用户启动项并在开机时以 `--startup` 静默后台启动（移动程序后再次运行会自动更新路径）；Linux 写入标准 XDG 自启文件 `~/.config/autostart/clashflux.desktop`。
- **流量与到期提醒**：在「设置 → 流量提醒」可单独开启每日代理、每月代理、单应用每日、套餐剩余比例及订阅到期预警。同一周期持续超限不会重复弹窗，通知展示受系统通知设置影响。
- **我的订阅**：只读解析本机 Clash Verge 订阅缓存，按订阅 UID 区分同名项目，展示已用、剩余、总量、到期倒计时与最后更新时间，并支持手动标记每月重置日。

## 如何理解数字

| 统计口径 | 数据来源与说明 |
| --- | --- |
| **网卡** | 选中网卡的收发字节增量（Windows 走 `GetIfTable2` / `GetIfEntry2`，Linux 走 `/proc/net/dev` + `/proc/net/route` + `/sys/class/net`），覆盖流经该网卡的**全部流量**（含绕过 Clash 的下载、游戏与局域网流量）。自动模式优先选择有默认路由的物理网卡（如以太网 / WLAN），也可在设置中手动指定；Clash 未启动时照常统计 |
| **代理** | 约每秒读取一次 `GET /connections`，首次采样建立基线，后续按连接 ID 累加经代理节点转发的字节增量（排除 `DIRECT`、`REJECT`、`PASS`），用于排查实际消耗代理套餐的流量 |
| **直连** | 同控制接口中规则明确命中 `DIRECT` 的连接增量，不含完全绕过 Clash 的流量 |
| **应用 / 网站 / 节点** | 基于 Clash 连接元数据，优先使用内核返回的进程名，Windows 在缺失时结合本机 TCP/UDP 端口表归属进程。受权限、共享端口、短连接或无域名连接影响，归属可能存在少量不完整 |
| **订阅** | 读取客户端本地缓存的服务商统计，可能包含其他设备用量和节点倍率；ClashFlux 不联系订阅地址，也不主动刷新订阅 |

> **口径提示**：网卡流量与 Clash 代理/直连流量存在重叠（代理流量同样经由物理网卡收发），**不可直接相加**，也不能用「网卡 − 代理」直接推算直连流量。短连接可能在两次采样之间结束，断线或系统休眠也可能漏计。切换实际控制接口会重新建立基线；同一接口恢复后的长间隔增量归入恢复日，不会画成 1 秒速度尖峰。所有统计采用系统本地日期，周一为每周首日，容量按 1024 进制换算。应用排行使用圆角方形字母标记，网站使用圆形首字母标记（纯 IP 目标使用地球标记），不向网站请求图标。

## 性能与资源占用

ClashFlux 以轻量常驻为设计原则，采用按需内存映射系统字体、批量合并写入与跨日排行增量复用等优化。在 Windows x64 模拟压测中，纯后台采集私有内存约 **3.7 MiB**、平均 CPU 约 **0.01%~0.02%**，100 万行 SQLite 历史与网站汇总回归查询保持毫秒级响应。详细测试方法与完整指标见 [性能回归报告](docs/PERFORMANCE.md)。

## 隐私与数据保留

统计数据库保存在程序同级 `data` 目录，包含应用名、域名、目标 IP 与代理节点等本地使用记录，请妥善保管。程序无任何遥测与数据上传，DPAPI 仅用于加密保护手动填写的控制接口凭据。退出程序后可直接备份整个 `data` 目录；迁移到新电脑后需重新填写控制接口凭据。

六类数据可在「设置 → 数据管理」独立配置保留期限（默认：**每日流量 / 应用 / 节点永久保留**，**网站 90 天**，**分钟趋势 7 天**，**连接历史不保存**）。应用与网站关联记录按两者较短期限保留；缩短期限、切换为「不保存」或手动清理前均会列出受影响范围并请求确认，手动清理或点击「整理数据库」会自动执行 `VACUUM` 回收磁盘空间。

## 升级到新版本

先在旧版选择「退出监测」，再从同一目录替换并启动新版可执行文件，原有的设置与统计数据会自动沿用。同一目录仅允许运行一个监测实例，旧版仍在后台时启动新版会直接唤回旧版。版本变更记录见 [更新日志](CHANGELOG.md)。

## 平台支持与源码构建

- **Windows 10 / 11 (x64)**：完整支持主窗口、任务栏逐像素透明贴靠、磨砂悬浮窗、系统托盘与通知、端口进程补全、DPAPI 凭据加密与静默开机自启。
- **Ubuntu 22.04 / 24.04 及兼容 Linux 桌面 (x86_64)**：支持 X11 / Wayland 主窗口、自动探测 Clash Verge Unix 套接字与本机 HTTP 控制口、物理网卡默认路由识别、本地订阅读取、完整 SQLite 报表与 XDG 开机自启（任务栏嵌入、悬浮窗与系统托盘为 Windows 专用；若控制接口配置了 Secret，请通过环境变量 `CLASHFLUX_SECRET` 传入）。

构建环境需要 Rust 1.96+（Windows 需 MSVC C++ 构建工具与 Windows SDK；SQLite 随工程静态编译，无需额外系统依赖）。

```powershell
# Windows 本地运行
cargo build --release --locked
.\target\release\ClashFlux.exe
```

```bash
# Ubuntu / Linux 本地运行
cargo build --release --locked
./target/release/ClashFlux
```

构建用于分发的 Windows x64 单文件便携版（静态链接 C 运行库，自动嵌入图标与版本信息，输出位于 `target\x86_64-pc-windows-msvc\release\ClashFlux.exe`，分发时请勿附带旁边的 `data` 目录）：

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --locked --release --target x86_64-pc-windows-msvc
```

本地代码检查与测试命令：

```powershell
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

可选扩展测试（默认忽略，常规开发不需要）：

- 本机运行着 Clash 时，可运行 `cargo test --release --locked live::snapshot -- --ignored --nocapture` 验证真实连接来源与数量。
- 百万行 SQLite 回归基准：`cargo test --release --locked million_rows -- --ignored --nocapture`。

更多产品规划与性能数据见 [产品方案](PLAN.md)、[性能回归报告](docs/PERFORMANCE.md) 与 [更新日志](CHANGELOG.md)。

## 开源协议

本项目基于 [MIT License](LICENSE) 完全开源。
