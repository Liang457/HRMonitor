# AGENTS.md

BLE 心率广播设备（服务 `0x180D`，手表、手环等）→ Windows：`hr-daemon.exe`（C++）采集后写入中立共享内存
`Local\BleHR_SM`（64 字节），三个互不依赖的读端各自去读——Afterburner 监控数据源插件
（游戏内 OSD，由 RTSS 渲染）、TrafficMonitor 任务栏插件，以及 `hr-manager.exe`（Rust）的
实时状态面板。仅 Windows。仓库文档与注释全为中文，新代码的注释/日志/UI 字符串请保持中文。

## 构建与验证

无测试套件，验证 = 构建 + demo 模拟源 + 探针：

```cmd
cmd /c daemon\build.cmd           :: build\hr-daemon.exe             (C++, x64)
cmd /c ab-plugin\build.cmd        :: build\plugins\afterburner_hr_plugin.dll     (C++, x86，必须 x86)
cmd /c tm-plugin\build.cmd        :: build\plugins\trafficmonitor_hr_plugin.dll (C++, x64)
cmd /c tools\osd_test\build.cmd   :: build\osd_test.exe              (C++, x64)
cmd /c tools\hr-manager\build.cmd :: build\hr-manager.exe            (Rust + gpui 原生面板)
```

- C++ 的 build.cmd 用 vswhere 自动定位 MSVC（不绑死 VS 版本）；exe/PDB 落 `build\` 根、
  两个 DLL 落 `build\plugins\`（已 gitignore，布局与发行目录一致）。
  编译统一带 `/W4 /sdl /guard:cf /Zi`（PDB 落 `build\`，崩溃转储要靠它符号化），保持零警告；
  两个插件的 build.cmd 末尾有 dumpbin 自查（机器码架构 + 未修饰导出名），改了导出签名先想过这关。
  每个组件还链一份版本资源：各自的 version.rc 壳 → `common\version.rc.in`，rc.exe 编译。
  壳里可用 `#define HR_LICENSE "…"` 覆盖 LegalCopyright（默认 AGPL-3.0-or-later；`tm-plugin`
  单独按 MIT 发布，在 `tm-plugin\version.rc` 里覆盖为 MIT，原因见 `THIRD_PARTY_NOTICES.md`）。
- C++ 全部 `/MT` 静态 CRT，目标机器不装 VC++ 运行库。
- 不用手表即可验证整条链路：`build\hr-manager.exe set demo 1 && build\hr-manager.exe restart`，
  然后 `pwsh -File tools\mahm-probe\mahm-probe.ps1 -Filter Heart` 看 Afterburner 共享内存里的值；
  hr-manager 面板的状态卡也应显示模拟心率。
- **发行版由 GitHub Actions 编译，不在本地出包**：`.github/workflows/release.yml`
  （push main / 打 v* 标签 / 手动触发）在 windows-latest 上复用仓库的 build.cmd 构建
  四个发行组件（osd_test 不进发行；dumpbin 自检在 CI 同样生效）；面板直接编译进
  hr-manager，没有单独的构建步骤。再调 `scripts\pack.ps1` 组装压 zip。push main 只产
  dev artifact（`HRMonitor-dev-<短SHA>-win64.zip`）供下载，打 v* 标签才创建 GitHub
  Release。本地构建只做开发验证；本地跑 `powershell -ExecutionPolicy Bypass -File
  scripts\pack.ps1` 走的是同一条打包路（校验版本双副本一致 + 发行布局 + zip 到
  dist\），但那只是拿包，不算发行。
- **release 必须在 Windows 宿主上构建**：gpui 的 Windows 后端要用 Windows SDK 的
  `fxc.exe` 生成着色器；Linux 上只能 `cargo check --target x86_64-pc-windows-gnu`，
  `cargo build --release` 会卡在着色器生成（`shaders_bytes.rs`）。

## 架构边界（改代码前必读）

- **`common/hr_shared.h` 是共享内存协议的唯一权威定义**：64 字节 `HrSharedData`、
  `#pragma pack(4)`、magic/version。daemon 写，两个插件和 hr-manager 读。改布局必须升
  `HRSM_VERSION` 并**所有读端一起重建**——读端校验 version，不匹配就直接读不到数据。
  写端无锁 memcpy 是已接受的取舍（每 refresh_ms 整条重写自愈），动一致性前先读该文件内注释。
- daemon 只采集、只写共享内存，不碰 RTSS/Afterburner/TrafficMonitor；本项目与 RTSS 零耦合
  （不写它的共享内存、不引用它的头文件）。
- 三个读端互不依赖，只通过共享内存解耦；插件只依赖 kernel32。
- `common/hr_config.{h,cpp}`：INI 读写 + 配置结构，daemon 和 tm-plugin 共用（C++ 读端）。
  `tools/hr-manager/src/config.rs` 是 Rust 写端副本：键名/注释/钳位必须与 C++ 读端保持一致。
- `common/hr_names.h` 与 `tools/hr-manager/src/names.rs` 是一对跨语言常量副本
  （daemon 互斥体名、窗口类名、manager 互斥体名）——改任何一个必须两边同步。
- `common/version.h` 与 `tools/hr-manager/Cargo.toml` 的 `[package] version` 是产品版本号的
  跨语言双副本——改版本必须两边同步；`scripts\pack.ps1` 打包时强制校验一致（HEAD 带 v* 标签
  时连标签一起校验）。各 exe/DLL 的 PE 版本资源、daemon `--version`、hr-manager
  `version` 子命令、面板底部与托盘提示都从这里取。它与 `hr_shared.h` 的 `HRSM_VERSION`
  （共享内存协议版本）是两回事，别混着改。
- **运行期文件布局**（发行目录的根只放 exe 和 README.md，全部相对 exe 所在目录）：配置
  `config\hr-daemon.ini`、日志 `log\hr-daemon.log(.1/.2)`、扫描恢复标记
  `config\scan-pending`。程序只认新路径、**不做旧位置回退**（C++ 侧
  `HrDaemonIniPath()`、Rust 侧 `config::ini_path()`）；老部署的根目录 hr-daemon.ini 由
  `scripts\migrate-1.1.3.ps1` 一次性搬进 config\（留 .bak），别在程序里加"搬家"逻辑。
- **daemon 是唯一的蓝牙入口**：连接/重连/扫描全在 `daemon/ble.cpp`（C++/WinRT，链接
  windowsapp.lib）。`--scan` 按行往 stdout 吐 JSON（`{"type":"device",...}`/`{"type":"done",...}`），
  `--probe-address <MAC>` 复用 ConnectAndStream 做单台一次性探测（取真名和第一拍心率，输出
  `{"type":"probe",...,"bpm":-1}` / `{"type":"probe",...,"bpm":126}` / `{"type":"done","mac":...}`，
  `--probe-sec` 默认 6 秒钳 2..15），hr-manager 起子进程读流，自己不碰蓝牙。
- hr-manager（Rust）= 托盘常驻 + 按需弹出的原生配置面板 + CLI 子命令：管理 daemon
  生命周期（FindWindowW+WM_CLOSE 优雅停 / OpenMutexW 探活）、读写 ini、读共享内存显示实时
  状态、调度扫描、管理开机自启（注册表 Run 键）。**两进程互相监测**（2026-11-15 起）：
  daemon 默认监视 manager（OpenMutexW 探 `Local\BleHR_manager`，宽限 5 秒，`--watch-manager=N`
  调宽限、`=0` 关闭——CLI 的 start/restart/scan 拉起 daemon 一律带 =0，因为 CLI 进程马上
  退出）；manager 启动时兜底确保 daemon 在跑（开机自启只拉起 manager，采集由这一下带起
  来），但 daemon 运行中被异常关闭只 toast 提示、**不再自动重启**（非扫描/非主动操作，
  `Core::daemon_stop_expected` 豁免过渡期）；面板右上角开关手动启停。
  `gpui_kit::open_window` 自 gpui-kit 0.13 起返回 Task（本仓库从 0.12.0 升到 1.1.0），
  由外层 spawn 任务持有并 await 它，外层 detach；窗口建成前 `PanelSlot` 为空，靠
  `Core::panel_opening` 防重入。
  面板关闭即整体销毁窗口，托盘进程本身保留；但销毁窗口**不等于**进程内存回落，
  gpui 运行时初始化过的页会一直驻留（实测面板关着仍 66 MB），要靠 `win::trim_process_memory`
  主动归还。面板连续不可见满 5 分钟也按关闭处理：不可见 = 没有面板窗口，或 gpui 的
  `is_visible()` 为假（最小化、被隐藏、切到别的虚拟桌面；被挡住仍算可见）。计时在
  `hidden_release.rs`（平台无关、零依赖，单文件可测），gui.rs 每秒一拍：允许销毁时
  `remove_window` 走与用户关闭同一条路（on_window_closed 清 PanelSlot、跑关闭善后），
  **下一拍**再归还内存（窗口的堆对象到 update 结束才释放，顺序不能反）；面板重新可见
  即复位。两条守卫下只归还内存、不销毁窗口：没有托盘；`scan_running` 或
  `scan_needs_restore` 为真（自动关面板等于替用户放弃扫描）。时限可用测试用环境变量
  `HR_MANAGER_HIDDEN_RELEASE_SECS` 缩短，不进设置、不写配置。
- **依赖策略：业务代码不引第三方**。C++ 只用 Windows SDK（BLE 用自带 C++/WinRT）。Rust 端
  仅有的例外是 hr-manager 的 GUI 栈（gpui-kit + tray-icon + serde/serde_json）和构建期
  专用的 winresource（build.rs 嵌 PE 版本信息，不进运行时），Cargo.lock 锁
  版本，首次构建需联网；其余（配置/进程/注册表/共享内存/管道）全部是 `src/win.rs` 手写
  `extern "system"` 声明。**不要再扩大 Rust/C++ 的依赖面**。

## 硬性约束 / 已知坑

- **ab-plugin 必须 x86**：`MSIAfterburner.exe` 是 32 位进程，加载不了 x64 DLL。
  build.cmd 末尾用 dumpbin 自查 x86 + 三个导出名（`GetSourcesNum`/`GetSourceDesc`/
  `GetSourceData`）未修饰。该插件保持 MBCS（故意不定义 UNICODE），因为
  `MONITORING_SOURCE_DESC` 用 `char[]`。
- **所有 C++ 编译必须带 `/utf-8`**：源码是无 BOM UTF-8 且含中文字符串，缺了会按系统
  代码页误读成乱码。
- **`.cmd` 批处理保持 CRLF、注释尽量 ASCII-only**（`.gitattributes` 已强制 eol=crlf）；
  `(...)` 块内 echo 的文本里不能出现裸 `)`，会提前闭合代码块。
- 换行符约定：.cmd/.bat/.ps1 = CRLF；.cpp/.h/.rs/.md/.toml/.ini/.lock = LF。
- **自启用注册表 Run 键**（`HKCU\...\CurrentVersion\Run`，值名 `BleHRManager`，指向
  `hr-manager.exe --minimized`）：无管理员、天然在当前登录会话，共享内存 `Local\` 命名空间
  因此一定对。Run 键只拉起 manager，daemon 由 manager 的启动兜底带起来；daemon 运行中
  被异常关闭不自动重启，面板开关手动启停（见架构边界的互相监测）。老版本的计划任务方案已废弃（会话 0 命名空间的坑随之消失），残留清理用
  `scripts\uninstall-task.ps1`，面板会检测残留并提示。
- daemon 命令行参数（`--demo`/`--address`）优先于 hr-daemon.ini；一次性模式另有
  `--scan [秒]` 与 `--probe-address <MAC> [--probe-sec N]`（输出契约见 `hr_source.h`）。
  daemon 单实例互斥体
  `Local\BleHR_daemon`，manager 单实例互斥体 `Local\BleHR_manager`。第二个 manager
  实例 SetEvent `Local\BleHR_manager_open` 通知第一个实例打开面板后退出——打开事件要带
  `EVENT_MODIFY_STATE` 权限位，只给 SYNCHRONIZE 的话 SetEvent 会静默失败（踩过）。
- **hr-manager 是 GUI 子系统，CLI 子命令必须先 `cli::attach_console()` 再打印**：附加父
  控制台 + SetStdHandle 要赶在任何打印/读输入之前（Rust std 句柄惰性初始化）；`reset` 的
  确认提示读到 EOF 一律当"不做"。脚本里也别假设 `& hr-manager.exe <子命令>` 会等它退出——
  CI 的 pwsh 对 GUI 进程不等就往下跑，`$LASTEXITCODE` 还是上一条命令的残留值；要拿真实
  退出码用 `Start-Process -Wait -PassThru`（pack.ps1 生成示例 ini 时踩过：Test-Path 和
  写文件赛跑，CI 必挂）。
- **扫描前必须停 daemon**（手表被连着时不广播），停启编排在 `tools/hr-manager/src/scan_job.rs`：
  取消/失败路径要把 daemon 拉回来；正常扫完保持停止等选表，用户放弃时（面板关闭/点放弃）
  再拉回——`Core::scan_needs_restore` 是**粘滞标志**（只在实际恢复成功处清零，扫描线程开头
  不许清），配合 `config\scan-pending` 标记文件（停 daemon 前写、确认回来后删，manager 启动时看到
  就自动恢复）兜住"扫描中途 manager 被杀"。扫描线程阻塞在读管道上，取消必须
  置位 + kill 子进程双管齐下；`--scan` 子进程被 Job Object（KILL_ON_JOB_CLOSE）拴着，
  manager 死则子进程必死。
- **扫描期逐台识别**（2026-11-15 起）：广播里常不带设备名，扫描读流线程发现新 mac 即入队
  （mpsc，已知 mac 的名字补全不重复入队），探测线程串行跑 `--probe-address` 一次性子进程补
  真名和实时心率，事件经 `UserEvent::Scan` 回填面板。扫描读流完**不立刻发 Done**，
  等识别队列排空才发（识别中面板保持扫描进行态）。选表/取消/关面板统一走
  `scan_job::cancel_scan`，它同时强杀扫描与探测两个坑位（`Core::scan_probe_cancel`）。
- TrafficMonitor V1.86 只扫 `plugins\*.dll`，插件必须是 `.dll` 不是 `.tmd`；
  `config.ini` 的 `plugin_disabled` 是黑名单，插件默认即启用。
- **tm-plugin 有两个宿主窗口线程**（主窗口/任务栏各自 timer）并发调 `DataRequired()`：
  `Refresh()` 全程独占 SRWLOCK；返回给宿主的字符串走 `TextCell` 三缓冲原子发布；
  **读失败绝不 Close 共享内存映射**（unmap 掉别的线程正在读的视图会崩宿主，踩过）。
- 真机长测尚未完成（开发期实测设备为华为手表）：扫描→连接→订阅→设备名已验收；心率进共享内存、息屏/
  超时断开后的长时间重连还在测。协议按标准 BLE HR Profile 实现，链路用 demo 源验收过。

## 第三方插件部署（手动引导，json 驱动）

- 没有自动部署脚本：面板"第三方程序接入"是独立卡片，整块由 `exe_dir\plugins\*.json`
  渲染（`src/integrations.rs` 读取：宿主名、DLL 名、插件子目录、安装步骤、宿主目录），
  每个插件一块：步骤列表 + 目录输入 + 打开目录按钮。用户自己复制 DLL。以前的 powershell
  方案死在 `CreateProcessW` 拿裸名 `powershell.exe` 当 lpApplicationName（不走 PATH
  搜索，报错误码 2），别再走外部脚本的老路。
- json 随仓库走：源文件在 `ab-plugin\afterburner_hr_plugin.json` /
  `tm-plugin\trafficmonitor_hr_plugin.json`（与 DLL 同名）；插件 build.cmd 复制进
  `build\plugins\`（dev 布局面板才读得到）；**pack.ps1 从源目录取**，不经 build\——
  那边的 `dir` 字段可能被面板写进本机目录值，混进发行包。json 手改坏了不崩面板，
  对应卡片显示解析失败（`integrations::tests::repo_plugin_jsons_parse` 也在 cargo test
  里兜一道）。
- 宿主目录设置存在 json 的 `dir` 字段（面板写回，唯一可写键，serde Value 读改写保留
  未知字段）；留空则探测 `%ProgramFiles%` / `%ProgramFiles(x86)%` 下认宿主 exe 的目录
  （`host_exe` 字段），**故意不硬编码 D:\ 这类机器布局**，探测不到就报错让用户填目录。
  打开的是 json `plugin_subdir` 指的子目录（`<TM>\plugins` / `<AB>\Plugins\Monitoring`），
  子目录不存在就退回安装根目录。**ini 的 `[integration]` 段已删除**（C++/Rust 双副本
  同步删），老配置里的残留段被宽容解析忽略。
- 两个 DLL 名字：`afterburner_hr_plugin.dll` / `trafficmonitor_hr_plugin.dll`。改名时
  build.cmd（/Fe:、del 副产品、dumpbin 自查、copy）、pack.ps1、version.rc 的
  HR_BIN_DESC、json 文件名与其 `dll` 字段、各处注释要一起动；旧名 DLL 留在宿主目录
  会出现重复"心率"项。
- `run-daemon.cmd`：前台调试跑 daemon（日志直出当前控制台，Ctrl+C 停）。脚本自动补
  `--watch-manager=0`——它是无 manager 的调试跑法，不带这个参数 daemon 会在宽限后自己退出。

## 文档

- `README.md`：用法、配置、排查（hr-daemon/hr-manager 命令行、ini 键表、插件手动部署）。
- `THIRD_PARTY_NOTICES.md`：第三方组件授权说明——`tm-plugin/PluginInterface.h` 取自
  TrafficMonitor（Anti-996 许可，分发约束见此）；面板 GUI 栈 gpui-kit 与 GPUI
  （Apache-2.0）也在列。

## 风格

- C++20；成员变量 `m_` 前缀；中文注释（与现有代码一致）。
- Rust：错误一律 `Result<_, String>`（给人看的中文消息）；不做呈现的库模块（daemon_ctl/
  scan_job/autostart/config/integrations）与做呈现的 cli/gui 分层，打印/弹提示只在后者；
  共享状态集中在 `state.rs::Core`，窗口与控件只在主线程碰，后台线程与托盘回推一律走
  `UserEvent` 通道。
- 面板由 `src/ui/` 直接编译进 exe：`mod.rs` 是实体与布局、`actions.rs` 是慢动作线程、
  `tokens.rs` 是 WinUI（Fluent 2）浅/深两套产品令牌、`theme.rs` 把令牌灌进 gpui-kit
  语义 token 并接管窗口根背景（Mica）、`title_row.rs` 是自绘标题行、
  `toggle.rs` 是自绘 WinUI ToggleSwitch，改界面只改那里。深浅色跟随系统
  `AppsUseLightTheme`，Mica 只在 Windows 11 22H2 起且系统开着透明效果时启用
  （`HR_MANAGER_OPAQUE_WINDOW=1` 可强制退回不透明）。UI 文案一律朴实短句，
  **不用括号夹注**——要补充说明就另起短句或放副文本。
