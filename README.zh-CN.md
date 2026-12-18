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

目标名含内容摘要。相同输出名跳过，不覆盖、不删除原件。取消会在文件之间生效，已完成项保留。失败时检查记录，修复后重试。记录保留最近 30 次。移除流程会暂停所有触发器。请避免同时打开多个实例。

## 数据和构建

配置保存在系统本地应用数据目录的 AutoFlow/settings.json。侧栏可切换并记住语言。Ctrl 或 Command + F 搜索。

开发需要 Rust stable、Tauri 2 系统依赖和 Node.js。Windows 需要 WebView2，Linux 需要 WebKitGTK 4.1。

    node tests/messages.cjs
    node scripts/check.cjs
    cargo test --locked --no-default-features
    cargo build --locked --release

[MIT](LICENSE)

## 版本、下载与恢复

点击侧栏的“版本与更新”，按需访问 GitHub 稳定版。Windows x64 便携版可以启动版本管理窗口。确认路径，完成任务并退出应用，输入 YES 后才更换主程序。下载包使用 GitHub 发布附件提供的 SHA-256 核验。摘要检查不等于代码签名。若第三方依赖变化，请单独解压完整包。

上次的可执行文件会保留在 Versions 目录。可在版本窗口选择回退。如果程序无法启动，先退出所有实例，把当前主程序另存，再将 Versions 下所需的文件复制回应用目录并恢复原文件名。此回退仅覆盖主程序，不迁移或恢复用户数据。首次安装没有旧版本。

主分支运行打包检查。推送与源码版本匹配的 vX.Y.Z 标签，所有必需平台测试、构建成功后自动发布正式附件。Windows 程序未签名，macOS 使用临时签名且未经公证。
