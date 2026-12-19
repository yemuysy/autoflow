# AutoFlow · Automation

English · [简体中文](README.zh-CN.md)

Preview a local batch, turn screenshots into notes or copy selected file types.

<!-- gallery -->

[Download](https://github.com/yemuysy/autoflow/releases/latest) · [All releases](https://github.com/yemuysy/autoflow/releases)

[![CI](https://github.com/yemuysy/autoflow/actions/workflows/check.yml/badge.svg)](https://github.com/yemuysy/autoflow/actions) [![Release](https://img.shields.io/github/v/release/yemuysy/autoflow)](https://github.com/yemuysy/autoflow/releases) [![MIT](https://img.shields.io/badge/license-MIT-25805f)](LICENSE)

![Workflow and triggers](docs/screenshots/en/overview.png)

App interface shown with sample data.

## Review files before running

![Review files before running](docs/screenshots/en/detail.png)

<!-- /gallery -->

## Getting started

Create a workflow with a trigger and one action. Pick separate trusted local input and output folders in that order. Preview lists candidates. Execution rescans. Run manually or enable a trigger. Timers scan every five minutes. File arrival checks every 15 seconds and skips files younger than three seconds. Existing files are included. Closing stops automation. Triggers start paused.

Only regular top-level files up to 32 MiB are eligible, with at most 500 candidates per scan. OCR converts PNG and JPEG files to .ocr.txt using Windows OCR or Tesseract with chi_sim and eng. Copy also supports TXT, MD, CSV and PDF.

Output names include a content digest. Existing targets are skipped and originals stay in place. Reads and copies check for cancellation every 128 KiB. OCR may have to finish its current recognition step. Completed outputs remain. A failed trigger pauses independently. Review the last 30 runs and retry after fixing errors. Removing one workflow preserves other enabled triggers. Run one instance at a time.

### Idle behavior and file access

When every workflow is paused, there is no scan timer. Active triggers share one wake-up for the next deadline. Runs wait for workflow confirmations and execute one at a time. Opening Settings leaves active triggers and running jobs alone. The next interval starts at completion. Closing stops the app. It registers no login item.

Automatic scans can reuse up to 2,048 in-memory records of paths, identities, change times and digests. No file contents are cached. Unchanged inputs with existing outputs can skip repeated reads. Each digest expires after 15 minutes and is recomputed on the next scan. File systems with unreliable change metadata may delay detection of same-size edits. Preview or run manually to force a fresh check. Reading and copying share a single 128 KiB buffer within a scan. It is allocated only when needed and released when the scan ends or is cancelled. The full digest is verified on copy. An input that changes mid-copy is skipped until a later scan.

When more than 2,048 files are scanned across rules, AutoFlow keeps the checksums of larger files first. It retains existing records on ties. It still checks file identity before reuse. This change does not start tasks or change your schedules.

## Settings

![Language and updates](docs/screenshots/en/settings.png)

On Windows and Linux, open **Settings…** at the bottom of the sidebar or press **Ctrl+,**. On macOS, choose **AutoFlow → Settings…** or press **⌘,**. Press **Esc** to return to the workflow. Use **Ctrl+F** or **⌘F** to search in the main window.

In **General**, choose **Follow system**, **简体中文** or **English**. Changes apply immediately. AutoFlow remembers your previous choice in local web storage. A new installation follows the system. If saving fails, check local storage access and choose the language again. Changing the language leaves workflows, permissions and trigger choices unchanged.

## Data and build

Workflows and history live in AutoFlow/settings.json under local application data.

Install stable Rust, Tauri 2 platform prerequisites and Node.js. Windows needs WebView2 and Linux needs WebKitGTK 4.1.

    node tests/messages.cjs
    node tests/scheduler.cjs
    node scripts/check.cjs
    cargo test --locked --no-default-features
    cargo build --locked --release

### Maintaining the shared OCR module

DocNest owns `src/ocr.rs`. AutoFlow includes a local copy and builds and runs independently. The normal check verifies its LF-normalized SHA-256 in `docs/ocr.sha256` offline. With both repositories available, run `node scripts/ocr.cjs --compare ../docnest` here. If the copies differ, preserve your edits and reconcile in DocNest. Use the DocNest sync instructions before committing, then review and test both apps. Roll back source and digest together.

[MIT](LICENSE)

## Updates and recovery

In **Settings → Version & updates**, choose **Check for updates** to contact GitHub. You can also copy the release page address to download a full package. The Windows x64 portable updater checks the archive against the SHA-256 digest published by GitHub. The digest is not a code signature. Finish active tasks, close the app, check the destination and type YES to replace the executable. Extract a full release separately when dependencies change.

The previous executable is kept under Versions. Select **Restore previous** in Settings. If startup fails, exit all instances, save the current executable separately and copy the desired version back under its original filename. Rollback covers the main binary only. User files and settings are separate. No rollback exists on a fresh install.

Main branch builds produce test packages. Push a matching vX.Y.Z tag to publish after required checks pass. Windows packages are unsigned. macOS packages use ad hoc signing without notarization.
