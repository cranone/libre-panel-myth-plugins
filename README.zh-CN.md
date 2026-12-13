# Libre Panel 的 Myth 显示与触摸插件

[English](README.md) · 简体中文

在 Windows x64 上用 Libre Panel 驱动 Myth USB 屏。插件复用设备已有的 libusb0 驱动，可独立构建和安装，无需重新编译 Libre Panel。已在 Libre Panel 0.9.9 便携版上验证插件 API 1。

| 设备型号 | Libre Panel 驱动名 | 主题画布 | 面板型号设置 | 默认发送上限 |
| --- | --- | --- | --- | --- |
| MCVKA08 小屏 | `myth.a08` | 320 × 240 | `auto` | 15 FPS |
| MCVKC03 长屏 | `myth.c03` | 960 × 360 | `valkyrie-vk03-6.2` | 30 FPS |

每种型号支持一台，可单独使用或同时连接。插件负责显示和软件亮度调节。长屏支持四种触摸按钮。硬件传感器采集和 Myth.Cool 皮肤导入不在插件范围内。

## 运行条件

- USB 设备的硬件 ID 为 `VID_345F&PID_9132`，视频接口 `MI_03` 使用 libusb0。保留其他接口的原驱动，包括 HID。
- 系统需要可从 `System32` 加载的 64 位 `libusb0.dll`。本仓库不分发系统驱动。新电脑请先安装设备厂商提供的匹配驱动。
- 从托盘退出 Myth.Cool 并确认其启动器也已退出。用普通用户身份运行 Libre Panel，避免两个程序同时控制设备。

## GitHub Releases

- `myth-libusb0.zip` 提供两个显示驱动，可独立使用。
- `myth-touch.zip` 提供四个设计器控件。实际触摸需要同一宿主中的显示插件和已连接的 C03。
- `myth-bundle.zip` 包含以上两项。升级合并版时先把旧插件整个移出 plugins，避免重复注册。将帧率配置保留在显示插件中，将 `["myth.c03"]` 的 `touch` 开关移至 [触摸配置](plugins/myth-touch/settings.toml)，默认为 true。控件 ID 不变，无需重新导入主题。

触摸插件通过 [bridge.py](plugins/myth-touch/myth_touch/bridge.py) 延迟查询宿主内部 Registry，连接后读取显示插件的 v1 上下文。加载顺序不限，设备未就绪时仅绘制，最多每秒重试一次。

从 [Releases](https://github.com/cranone/libre-panel-myth-plugins/releases) 下载 `myth-bundle.zip`，同名的 `.sha256` 文件提供校验值。GitHub 自动生成的源码压缩包不含 DLL。

维护者可进入 **Actions → Package and release → Run workflow** 手动试打包。下载工作流产物并解压一层，即可取得插件 ZIP 和校验文件。手动运行不会发布 Release。

正式发布前，先提交 [native/Cargo.toml](native/Cargo.toml) 中的版本号和对应的锁文件，再推送提交及匹配的正式版本标签。以 0.4.0 为例，在 `main` 分支执行以下命令。

```powershell
git push origin main
git tag v0.4.0
git push origin v0.4.0
```

[工作流](.github/workflows/release.yml) 在 Windows 上运行 Rust 和模拟屏幕测试，验证正式版 DLL 后使用 GitHub 内置令牌发布 ZIP 和校验文件。后续每次发布使用新的版本号和标签。

## 从源码构建

安装 Rust 稳定版（支持 Edition 2024，使用 x64 MSVC 工具链）、Visual Studio C++ 生成工具和 Windows SDK。在仓库根目录运行 PowerShell 命令。

```powershell
rustup target add x86_64-pc-windows-msvc
.\package.ps1
```

打包脚本使用独立的 Cargo 配置目录和锁定的离线构建，输出 `dist/myth-bundle.zip` 等三个压缩包及各自的 SHA-256 文件。压缩包包含 Python 入口、配置及正式版 Rust DLL。源码目录缺少编译后的 DLL，请使用打包结果安装。

## 安装与双屏配置

1. 在 Libre Panel 安装目录运行 `.\libre-panel.exe config path`，找到 `config.toml` 所在目录。退出 Libre Panel，备份配置及已有的同名插件。
2. 将 ZIP 解压到配置目录下的 `plugins`。确认存在 `plugins/myth-libusb0/plugin.toml` 和 `plugins/myth-libusb0/myth_libusb0/myth_usb.dll`。
3. 如需示例，把 [examples/themes](examples/themes) 中的两个主题文件夹复制到配置目录下的 `themes`，保留已有的自定义主题。
4. 运行 `.\libre-panel.exe plugins`，确认 `myth.a08` 和 `myth.c03` 均为 `ok`。在面板设置中按上表选择驱动，横屏旋转设为 0°。插件会处理长屏的传输方向。
5. 若当前 UI 缺少副屏驱动选项，退出程序后参照 [双屏配置示例](examples/panels.toml) 合并配置。示例以小屏为主屏，长屏为副屏。主屏驱动写入已有的 `[device]`，副屏驱动写入对应的 `[[panels]]`，全局 `fps` 放在第一个表之前。

卸载时先切回可用的显示驱动，再退出程序并移走插件目录。也可以还原安装前的配置和插件备份。

## 长屏触摸控件

在 **设计 → 积木** 搜索 `myth.` 或「触摸」，将单个控件拖到长屏画布。保存并发送到面板。初次使用可直接采用内置图标。图片字段支持选择主题中的图片，也可以使用旁边的上传按钮。

| 控件 | 设计器选项 | 触摸动作 |
| --- | --- | --- |
| 触摸 · 麦克风 | Enabled image、Muted image | 切换默认录音端点静音 |
| 触摸 · 扬声器 | Enabled image、Muted image | 切换默认播放端点静音 |
| 触摸 · 关机 | Image、Hold ms | 长按松开后在 Windows 桌面确认关机 |
| 触摸 · 重启 | Image、Hold ms | 长按松开后在 Windows 桌面确认重启 |

**电源操作会影响整台电脑。** 默认长按 1500 毫秒，可设 1000–5000 毫秒。请先保存工作。对话框默认选否，超过 30 秒再确认无效。短按、滑出或多指触摸取消操作。音频状态由 Windows 默认设备决定，橙点表示端点暂不可用。未指定静音图片时使用带斜线的启用图。

仅支持横向 960 × 360、旋转 0° 的 `myth.c03` 和单个 `374A:A401` 触摸控制器。保留 Windows HidUsb。模拟设备和编辑器预览不处理触摸。控件会跟随画布上的位置和大小，重叠、被遮挡、带透明特效或过小的控件可能无法命中。建议使用 40 × 40 或更大的不透明图片，间距至少 12 像素。若触摸影响主显示器，停止操作并在 `plugins/myth-touch/settings.toml` 的 `["myth.c03"]` 下设 `touch = false` 后重启，另行检查系统触摸映射。

**动态主题的 CPU 占用**　插件清单在 `[render]` 下用 `independent-widgets` 标记了四个按钮。支持该选项的 Libre Panel 主程序会跳过这些控件不需要的传感器历史数据。未修改的 0.9.9 仍可使用按钮，但随着历史记录增长，CPU 占用可能明显上升。仅更新插件无法改变旧版主程序准备数据的方式。

## 帧率与启动

编辑已安装插件根目录的 [settings.toml](plugins/myth-libusb0/settings.toml)，重启 Libre Panel 生效。两个型号分别配置。

| 参数 | 含义 | 允许值 |
| --- | --- | --- |
| `fps` | 每屏目标发送帧率 | 1–60 的整数 |
| `warm_fps` | 预热期间帧率 | 1 至该屏的 `fps` |
| `warm_seconds` | 预热时长，单位为秒 | 0–30 的整数 |

建议将 Libre Panel 全局 `fps` 设为 30。启动前两帧各自发送后会留出至少 200 ms。正常工作时，每屏只保留最新待发送帧，USB 写入由同一线程串行完成。实际更新率还受主题内容、宿主供帧和设备速度影响。

**已知问题**　部分设备启动时偶发首分块超时 `-116`。已观察到宿主后台重连成功，根因尚未确认。若持续无画面，先检查设备占用、视频接口驱动和型号。同型号多台会被拒绝。断线重扫时另一屏可能短暂停顿。

## 开发与测试

[myth-libusb0](plugins/myth-libusb0) 提供插件入口和 Python ctypes 绑定，[native](native) 负责设备识别、像素转换、调度及 USB 通信。[tests](tests) 包含编码、生命周期和宿主集成测试。

以下命令使用 64 位 Python 3.11+ 和便携版内置宿主。先完成打包，再将 `$app` 改为实际安装目录。默认使用模拟设备，宿主测试使用临时配置。

```powershell
$app = 'C:\Apps\LibrePanel'
$env:CARGO_HOME = Join-Path $PWD 'native/target/cargo-home'
cargo test --manifest-path native/Cargo.toml --offline --locked
cargo build --manifest-path native/Cargo.toml --offline --locked --features simulate
python -m unittest discover -s tests -v
python tests/host.py "$app"
python tests/host.py "$app" --cli
python tests/parts.py "$app"
```

**实机测试会改写两块屏的画面。** 连接两种型号，退出所有占用设备的程序后，按需运行以下命令。不要将模拟 DLL 复制到正式安装目录。

```powershell
python tests/host.py "$app" --hardware
cargo build --manifest-path native/Cargo.toml --offline --locked --release
python tests/startup.py --hardware --runs 2
python tests/cadence.py --hardware --seconds 45
```

第一项通过发行版宿主显示彩条和箭头。后两项直接调用本地 release DLL，分别检查双屏重开和持续供帧。吞吐量按 USB 写入完成次数统计，无法直接测量面板实际刷新率。

## 许可与来源

本仓库采用 [GNU GPL v3](LICENSE)。

来源：ChatGPT
