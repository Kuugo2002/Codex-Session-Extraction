# Codex 会话提取器

使用 Rust、GPUI 和 gpui-kit 构建的原生桌面应用。可在本机浏览 Codex 日志，也可通过 SSH 读取远程会话并批量导出 Markdown。

## 使用

1. 启动应用时自动跟随系统的浅色或深色模式。点击右上角的月亮或太阳可切换模式，手动设置仅在本次运行中有效。默认读取环境变量 `CODEX_HOME` 指定的目录，未设置时使用用户主目录下的 `.codex`。
2. 可以通过「选择目录」读取其他电脑复制来的会话文件。选择 `.codex` 时会扫描 `sessions` 和 `archived_sessions`。单独选择存放日志的目录时会递归扫描该目录。
3. 默认按项目名称分组，优先读取本地 Codex 的 `state_*.sqlite` 中的项目名称，按对话关联或最具体的项目根目录匹配。没有可用项目表时兼容旧版 `.codex-global-state.json`。缺少项目映射时使用文件夹名。支持按显示名称搜索，同名的不同项目按项目 ID 区分。只有一个对话也会显示项目标题。项目内同一对话 ID 只列一次，默认显示修改时间最新的日志，可通过右侧下拉框切换。整组勾选会选中各对话当前显示的版本。要同时导出同一对话的多份日志，可切换到「按会话 ID 分组」或「不分类」。搜索标题、项目路径或会话 ID，点击标题预览对话。日期按日志文件修改时间排序，复制日志后可能与实际对话时间不同。
4. 不勾选时导出当前会话，勾选后批量导出。筛选不会取消已勾选的项目。按需开启时间戳、过程消息、会话 ID 和工作目录。
5. 点击「导出 Markdown」并选择保存文件夹。每条日志记录单独生成一个 UTF-8 的 `.md` 文件，重名时自动添加编号。会话更新后点击右上角刷新。

## 远程 SSH

1. 确认本机能用系统 OpenSSH 免交互登录目标电脑，远端可运行 `python3`（建议 3.8 或更高版本）。首次使用请在终端核对主机指纹并完成登录。程序使用 SSH 密钥或代理，不弹出密码输入框。
2. 点击「远程 SSH」，从本机 `~/.ssh/config` 的 Host 别名中选择，或输入别名或 `user@host`。自定义端口和跳板机可在 SSH 配置中设置。列表不代表在线状态。
3. 默认读取远程非交互 SSH 环境的 `CODEX_HOME` 或 `~/.codex`。可填写包含 `sessions` 或 `archived_sessions` 的远程目录。点击「连接并读取」，按项目筛选、勾选并导出到本机。刷新会重新扫描当前主机，「返回本机」打开默认本机目录。

程序通过 SSH 标准输入运行内置 Python 脚本，读取远程会话摘要、标题索引及 SQLite 项目映射。没有项目映射时按工作目录分组。远程标题优先使用索引和数据库中的有效名称，缺失时提取首条有效用户消息的首行（最多 90 字符）。压缩日志缺少标题时需远端 Python 支持 compression.zstd 或 zstandard 才能从正文取名。无法提取标题时显示「未命名会话」。预览（含自动选中的首条）和导出时分别通过 SSH 读取对应日志，在本机内存中解析，不在远端安装服务或写入会话文件。

## 格式和隐私

- 支持普通 `.jsonl` 和 Zstandard 压缩的 `.jsonl.zst`。优先使用 `session_index.jsonl` 中的会话标题，缺失时使用第一条用户消息首行。
- 按角色优先读取 `response_item.message`，缺失该角色时兼容旧式 `event_msg.user_message` 和 `agent_message`。默认隐藏标为 `commentary` 的过程消息。
- 用户消息、Codex 回复和过程消息均由 gpui-kit 的 `TextView` 在本地渲染 Markdown。原始 HTML 按文本显示，图片用占位符表示，仅允许点击打开 HTTP 和 HTTPS 链接。导出保留 Markdown 源文。预览时间为本地时间，导出保留日志中的原始时间戳。
- 不导出工具调用、工具结果、推理记录和系统角色消息。用已知前缀过滤自动插入的上下文，新的日志格式可能需要调整。混合格式日志可能漏掉仅出现在事件流中的个别轮次。
- 导出文件保存在本机，不修改原始会话。文件名及正文可能包含私人信息，分享前请检查。无法解析的 JSON 行会计数，空会话不生成文件。

## 从源码运行

使用 Rust stable（2024 edition）。项目通过 `gpui-kit` 引入 GPUI、组件库和内置图标，具体版本由 `Cargo.lock` 固定。无需另行克隆框架源码。

- Windows 使用 MSVC 工具链和 Windows SDK。
- macOS 需要 Xcode 命令行工具。
- Linux 支持 X11 和 Wayland。请安装可用的 Vulkan 驱动、中文字体及适配桌面环境的文件选择器门户（如 `xdg-desktop-portal-gtk` 或 `xdg-desktop-portal-kde`）。

例如，在 Ubuntu 24.04 上安装开发依赖和字体：

```sh
sudo apt install build-essential clang cmake pkg-config libfontconfig1-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libx11-xcb-dev libvulkan-dev libssl-dev fonts-noto-cjk
```

在 Arch Linux 上：

```sh
sudo pacman -S --needed base-devel clang cmake fontconfig libxkbcommon-x11 wayland libxcb vulkan-icd-loader noto-fonts-cjk
```

从项目根目录运行：

```sh
cargo run --locked
cargo test --locked
cargo build --release --locked
```

可执行文件位于 `target/release/`。本地功能无需 Python。常规测试使用临时目录和合成日志。可选测试包括：

- `cargo test --locked offline_remote -- --ignored` 使用本机 Python 3 测试远程脚本，不连接 SSH。
- `cargo test --locked local_read_only -- --ignored --nocapture` 只读扫描明确设置的 `CODEX_HOME`，仅输出统计信息。

## 构建 Windows 安装包

安装 NSIS 3 后在 PowerShell 中运行：

```powershell
.\build-windows.ps1
```

在 `target/release/bundle/nsis/` 下找到 `*-setup.exe`。安装向导支持简体中文和英文，仅为当前用户安装。也可在 GitHub Actions 手动运行 **Windows installer** 工作流并下载 `windows-installer`。

## 构建 Linux 安装包

安装 nFPM 2.43.4，或安装 Go 让脚本自动将该版本的 nFPM 编译到 `target/tools/`。首次获取依赖需要联网。

```sh
./build-linux.sh       # 一次构建全部三种安装包
./build-linux.sh deb   # 仅 Debian / Ubuntu
./build-linux.sh rpm   # 仅 Fedora 等 RPM 系发行版
./build-linux.sh arch  # 仅 Arch Linux
```

按目标系统选择安装命令。若目录内有多个版本，请将通配符替换成目标文件名。

```sh
sudo apt install ./target/release/bundle/deb/*.deb
sudo dnf install ./target/release/bundle/rpm/*.rpm
sudo pacman -U ./target/release/bundle/pacman/*.pkg.tar.zst
```

三种安装包共用当前 Linux 主机编译的二进制文件，支持 x86_64 和 aarch64 主机。目标系统需要兼容的 glibc。向较旧系统分发时，建议在对应系统上编译。远程 SSH 功能还需要本机安装 OpenSSH 客户端。

也可在 GitHub Actions 手动运行 **Linux packages** 工作流并下载 `linux-packages`。该工作流使用 Ubuntu 24.04 x86_64。
