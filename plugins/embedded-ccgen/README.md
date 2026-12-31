# 生成Embed编译数据库

简体中文 | [English](README.en.md)

**生成Embed编译数据库**是一个面向 Winc 的代码插件，用于为无法直接导出 `compile_commands.json` 的 Keil MDK 和 IAR Embedded Workbench 工程生成 clangd 编译数据库与 `.clangd` 配置。

## 功能

- 自动扫描当前工作区中的 Keil `.uvprojx` / `.uvproj` 和 IAR `.ewp` 工程。
- 列出每个工程的多个 Target / configuration，并按工程记住当前选择。
- 支持手动生成，也支持切换工程或 Target 后自动重新生成。
- 自动加入 Keil / IAR 工具链内置头文件目录，解决 `<stdio.h>` 等标准头找不到的问题。
- 生成标准 `compile_commands.json` 和 `.clangd`。
- 按目标缓存数据库，切换 Target 不会丢失之前的结果。
- 在状态栏显示当前 IDE、工程和 Target 摘要。
- 生成完成后提示用户：如果 clangd 未自动刷新，可从命令面板手动执行 **Restart Language Server**。

## 支持范围

- **Keil MDK**
  - `.uvprojx` / `.uvproj`
  - ARMCC / ARMCLANG Target
  - Target、Group、File 级宏、包含目录、preinclude 和排除项
- **IAR Embedded Workbench**
  - `.ewp` ARM configuration
  - configuration 级宏、包含目录、preinclude、额外选项和排除项
- **平台**
  - Windows
  - 仅本地文件夹；不支持 SSH 远程工作区
- **Winc**
  - `>=0.4.0`

插件直接解析工程 XML，不需要启动 Keil 或 IAR 编译工程。若检测到已安装的工具链，会自动加入内置系统头路径：

- IAR：`arm\inc`、`arm\inc\c`、`arm\inc\cpp`、`arm\inc\libcpp`、`arm\CMSIS\Core\Include`
- Keil ARMCLANG：`include`、`include\libcxx`、`lib\clang\<version>\include`

也可通过环境变量 `IAR_ROOT`、`EWARM_ROOT`、`KEIL_ROOT`、`MDK_ROOT` 指定工具链安装位置。

## 安装

- **Winc Registry**：在 Winc 的 **设置 → 插件** 中搜索 `生成Embed编译数据库`（Registry PR 合并后可用）。
- **开发模式**：在 Winc 中加载开发插件目录：
  ```text
  plugins/embedded-ccgen
  ```
- **预编译程序**：`plugin.json` 的 `main.binaries.windows-x64` 和 `main.binaries.windows-arm64` 指向 GitHub Release 资产：
  https://github.com/ProudRabbit/winc-embedded-ccgen/releases

首次启用需要批准：

- 启动插件自带的 `winc-embedded-ccgen.exe`
- 读写工作区目录内的文件
- 文档打开时自动启动插件主进程

## 使用

1. 在 Winc 中打开包含 Keil 或 IAR 工程的工作区。
2. 打开 C 或 C++ 文档，插件会自动启动并扫描工程；状态栏会显示当前工程摘要。
3. 点击状态栏中的 **生成Embed编译数据库** 按钮，或从命令面板打开同名页面。
4. 在侧边栏选择工程和 Target / configuration。
5. 点击 **生成** / **重新生成**。启用“切换目标后自动重新生成”时，切换工程或 Target 会立即重新生成。
6. 若 clangd 没有自动刷新，从命令面板手动执行 **重启语言服务器（Restart Language Server）**。

## 生成文件

生成结果写入当前工作区根目录：

- `compile_commands.json`：供 clangd / Winc 读取的标准编译数据库；若原文件不是本插件生成，会先备份再替换
- `.clangd`：clangd 配置；若原文件不是本插件生成，会先以唯一 `.bak` 文件名备份
- `.winc/compiler-command/state.json`：当前工程与 Target 选择
- `.winc/compiler-command/databases/*.json`：按工程和 Target 缓存的数据库

工作区根目录的 `compile_commands.json` 始终只对应当前选中的一个 Target，避免同一源文件出现多套冲突参数。

Winc 的 clangd 客户端会监听 `compile_commands.json` 和 `.clangd` 的文件变化并自动重载。Winc 当前不向插件开放重启语言服务器的协议接口，因此生成后插件会显示手动重启提示。

## 仓库结构

```text
winc-embedded-ccgen/
├─ README.md
├─ README.en.md
├─ plugins/
│  └─ embedded-ccgen/
│     ├─ plugin.json
│     ├─ Cargo.toml
│     ├─ Cargo.lock
│     ├─ src/
│     ├─ locales/
│     ├─ README.md
│     ├─ CHANGELOG.md
│     └─ LICENSE
└─ tests/
   └─ embedded-ccgen/
```

## 开发

```powershell
wp check plugins/embedded-ccgen --winc D:\01_Software\Winc-portable\winc.exe
wp build plugins/embedded-ccgen
wp lint plugins/embedded-ccgen
wp test plugins/embedded-ccgen
winc plugin check plugins/embedded-ccgen
cargo test --manifest-path plugins/embedded-ccgen/Cargo.toml
```

独立命令行模式：

```powershell
plugins\embedded-ccgen\.winc-bin\winc-embedded-ccgen.exe --generate <workspace> --project <project-file> [--config <name>]
```

## 许可证

MIT License。详见 [LICENSE](LICENSE)。
