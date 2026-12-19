# AutoFlow · 自动化中心

简体中文 · [English](README.md)

先预演，再将截图转成笔记或复制指定类型的文件。

<!-- gallery -->

[下载成品](https://github.com/yemuysy/autoflow/releases/latest) · [全部版本](https://github.com/yemuysy/autoflow/releases)

[![CI](https://github.com/yemuysy/autoflow/actions/workflows/check.yml/badge.svg)](https://github.com/yemuysy/autoflow/actions) [![Release](https://img.shields.io/github/v/release/yemuysy/autoflow)](https://github.com/yemuysy/autoflow/releases) [![MIT](https://img.shields.io/badge/license-MIT-25805f)](LICENSE)

![工作流和触发条件](docs/screenshots/zh-CN/overview.png)

桌面界面使用示例数据。

## 执行前核对文件

![执行前核对文件](docs/screenshots/zh-CN/detail.png)

<!-- /gallery -->

## 开始使用

新建流程时选择触发条件和一个动作。依次选择两个独立可信的本地目录。预演只列出候选项，运行前会重新扫描。手动运行或显式启用触发器。每 5 分钟定时扫描或每 15 秒检查文件到达，后者略过最近 3 秒的文件。首次也处理已有文件。关掉程序即停止，重启默认暂停。

只处理顶层普通文件，每个最多 32 MiB，每次最多扫描 500 个候选文件。OCR 读取 PNG、JPG、JPEG 并写入 .ocr.txt。复制还支持 TXT、MD、CSV 和 PDF。Windows 使用系统 OCR，其他系统需要 Tesseract 和 chi_sim、eng 语言包。

目标名含内容摘要。相同输出名跳过，不覆盖、不删除原件。读取和复制每 128 KiB 检查取消，OCR 可能要等当前识别返回。已完成项保留。失败时仅暂停出错的触发器，修复后可重试。每个流程保留最近 30 次记录。移除流程不影响其他已启用的流程。请避免同时打开多个实例。

### 空闲与文件读取

所有流程暂停时不设检查定时器。启用多个流程也只等待最近一次到期，流程确认框打开期间不自动执行。打开设置不影响已启用的触发器和正在运行的任务。任务串行运行，下一轮从上一次完成后计时。程序退出后不常驻，也不会注册登录启动。

自动检查会在内存中暂存最多 2,048 条路径、文件标识、变更时间和摘要，不缓存文件内容。输出仍存在且元数据匹配时可跳过重复读取。每条摘要最多复用 15 分钟，此后在下次检查时重新计算。若文件系统无法可靠报告变更，个别同大小修改可能延迟发现。手动预演或运行可立即复查。每轮扫描按需申请一个 128 KiB 缓冲区，读取和复制共用，结束或取消后释放。复制时复核完整摘要，文件中途变化会跳过，下一轮再检查。

多条规则合计扫描超过 2,048 个文件时，AutoFlow 优先保留大文件的摘要。文件大小相同时保留已有记录，复用前仍会检查文件身份。更新不会启动任务或改变你的计划。

## 设置

![语言、版本与更新](docs/screenshots/zh-CN/settings.png)

Windows 和 Linux 从侧栏底部打开「设置…」，也可按 **Ctrl+,**。macOS 从应用菜单选择「AutoFlow → 设置…」，也可按 **⌘,**。按 **Esc** 返回流程。主窗口按 **Ctrl+F** 或 **⌘F** 搜索。

在「通用」里选择「跟随系统」「简体中文」或「English」。切换后立即生效，界面在本地存储中记住选择。升级保留原有语言，首次使用默认跟随系统。如果保存失败，请检查本地存储权限，重新选择语言。语言偏好不改变已有流程、授权或触发器状态。

## 数据和构建

流程与执行记录保存在系统本地应用数据目录的 AutoFlow/settings.json。

开发需要 Rust stable、Tauri 2 系统依赖和 Node.js。Windows 需要 WebView2，Linux 需要 WebKitGTK 4.1。

    node tests/messages.cjs
    node tests/scheduler.cjs
    node scripts/check.cjs
    cargo test --locked --no-default-features
    cargo build --locked --release

### 维护共用 OCR 模块

在 DocNest 的 `src/ocr.rs` 维护原稿。AutoFlow 随源码保留副本，独立构建和运行。常规检查统一换行为 LF，离线核对 `docs/ocr.sha256` 中的 SHA-256。两仓都在时，可在此执行 `node scripts/ocr.cjs --compare ../docnest`。如有差异，先保留本地工作，再到 DocNest 核对并合并。提交前按 DocNest 说明同步，复核并分别测试。回退时同时恢复源码与摘要。

[MIT](LICENSE)

## 版本、下载与恢复

在「设置 → 版本与更新」中点击「检查更新」访问 GitHub，也可复制发布页地址下载完整包。Windows x64 便携版可以启动版本管理窗口。确认路径，完成任务并退出应用，输入 YES 后才更换主程序。下载包使用 GitHub 发布附件提供的 SHA-256 核验。摘要检查不等于代码签名。若第三方依赖变化，请单独解压完整包。

上次的可执行文件会保留在 Versions 目录。可在设置中选择「回退上版」。如果程序无法启动，先退出所有实例，把当前主程序另存，再将 Versions 下所需的文件复制回应用目录并恢复原文件名。此回退仅覆盖主程序，不迁移或恢复用户数据。首次安装没有旧版本。

主分支运行打包检查。推送与源码版本匹配的 vX.Y.Z 标签，所有必需平台测试、构建成功后自动发布正式附件。Windows 程序未签名，macOS 使用临时签名且未经公证。
