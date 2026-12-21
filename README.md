# ClashFlux

Windows 桌面流量监控工具，用 Rust 和 egui 实现。连接 Clash Verge 或 Mihomo 后，可以查看哪些应用、网站和节点用掉了代理流量。无需 Web 服务。

![ClashFlux 流量概览设计参考，图中数据为示例](docs/design/overview-light.png)

## 快速开始

1. 把 `ClashFlux.exe` 放在当前用户可写的目录，打开 Clash Verge，再双击启动。程序在同级 `data` 目录创建本地 SQLite 数据库。
2. 查看标题旁的连接状态。Windows 版优先识别 Clash Verge 的本地命名管道。使用独立 Mihomo 或其他兼容客户端时，在「设置 → Clash 连接」填写本机控制接口，例如 `127.0.0.1:9090`。请使用控制端口，勿填写代理端口或订阅地址。
3. 如控制接口要求认证，在同一页输入 Secret 并保存。手动输入的凭据由 Windows 当前用户的 DPAPI 保护。改变地址后需重新填写。自动识别无需复制订阅链接。
4. 在「流量概览」切换网卡、代理和直连。点击用量查看对应周期的历史，点击应用查看它访问的网站。网站排行默认合并主域名，展开后点击具体域名即可反查应用。
5. 关闭主窗口默认继续后台监测。单击托盘图标或再次打开同一目录的 EXE 可以唤回窗口。要停止采集，右键托盘选择「退出监测」，也可使用设置页的退出按钮。

## 日常使用

- 任务栏、置顶悬浮窗和托盘图标可独立开关。任务栏需有足够空间，具体效果取决于 Windows 任务栏版本与屏幕缩放。可在设置中改用悬浮窗。
- 开机自启默认关闭。启用后只写入当前用户的启动项。移动或移除 EXE 前请取消勾选并保存。
- 在「设置 → 流量提醒」可开启日、月、单应用、套餐余量和到期提醒。用量提醒依赖对应汇总数据，通知显示受 Windows 通知设置影响。
- 「我的订阅」读取本机 Clash Verge 缓存，按订阅标识区分同名项目。以最后更新时间判断数据新旧。服务商未提供额度或到期时间时，相应字段会缺失。可手动标记每月重置日。

## 如何理解数字

| 数据 | 统计方式 |
| --- | --- |
| 网卡 | 选中网卡的收发字节增量，包含绕过 Clash 的流量。自动模式优先有默认路由的网卡，多网卡时可手动指定 |
| 代理、直连 | 约每秒读取一次 `GET /connections`。首次采样建立基线，后续按连接 ID 计算增量。排除拒绝和无法判定的连接 |
| 应用、网站 | 优先使用内核返回的进程名，Windows 在缺失时结合本机 TCP、UDP 端口表匹配。权限、共享端口、短连接或缺少域名可能导致归属不完整 |
| 订阅 | 以客户端缓存的服务商数据为准，可能包含其他设备和计费倍率。ClashFlux 不联系订阅地址或主动刷新订阅 |

网卡与 Clash 数据有重叠，不能相加。短连接可能在两次采样之间结束，断线和休眠也可能漏记。统计使用系统本地日期，周一为每周首日，流量单位按 1024 换算。主界面排行使用本地生成的首字母图标，不向网站请求图标。

## 隐私与保留

统计库包含应用名、域名、目标 IP 和节点等使用信息，请妥善保管 `data` 目录。应用无遥测和统计上传功能。数据库中的历史记录按本地文件权限保护，DPAPI 仅保护控制接口凭据。退出程序后可复制整个 `data` 目录备份，换电脑后需重新配置凭据。

每日流量、应用、节点汇总默认永久保留，网站默认 90 天，分钟趋势默认 7 天，连接历史默认不保存。所有期限均可在「设置 → 数据管理」调整。应用和网站的关联记录按较短期限保留。清理或缩短期限可能影响历史累计，删除前会显示确认。

## 从源码构建

Windows 需要 Rust 1.96 或更新版本、MSVC C++ 构建工具和 Windows SDK。SQLite 随程序编译。

```powershell
cargo build --release --locked
.\target\release\ClashFlux.exe
```

分发单文件 Windows x64 便携版时，建议在单独的 PowerShell 会话中静态链接 C 运行库。可执行文件生成在 `target\x86_64-pc-windows-msvc\release\ClashFlux.exe`，分发时不要复制旁边的本地数据目录。

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --locked --release --target x86_64-pc-windows-msvc
```

本地检查命令如下。

```powershell
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

有正在运行的本机 Clash 时，可额外运行 `cargo test --release --locked live::snapshot -- --ignored --nocapture`，只输出来源类型和数量。常规测试不需要 Clash。

当前以 Windows 版为交付目标。Linux 路径保留基础采集与界面代码，尚未实机验证。Windows 任务栏、托盘、进程匹配和自启是平台专用功能。

更多界面设计与统计约定见 [产品方案](PLAN.md)。
