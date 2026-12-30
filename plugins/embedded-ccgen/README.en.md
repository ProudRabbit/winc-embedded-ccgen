# Embedded CCGen

English | [简体中文](README.md)

**Embedded CCGen** is a Winc code plugin that generates a clangd compile database and `.clangd` configuration for Keil MDK and IAR Embedded Workbench projects that do not directly export `compile_commands.json`.

Current version: `0.1.0`

## Features

- Discovers Keil `.uvprojx` / `.uvproj` and IAR `.ewp` projects in the current workspace.
- Lists every Target / configuration and remembers the selected pair per project.
- Supports manual generation and automatic regeneration after switching projects or targets.
- Adds Keil / IAR toolchain include directories automatically, so standard headers such as `<stdio.h>` resolve correctly.
- Generates the standard `compile_commands.json` and `.clangd` files.
- Caches databases per target so earlier results are not lost when switching targets.
- Shows the active IDE, project and Target summary in the status bar.
- Shows a notice after generation reminding the user to run **Restart Language Server** from the command palette if clangd does not refresh automatically.

## Supported Projects

- **Keil MDK**
  - `.uvprojx` / `.uvproj`
  - ARMCC / ARMCLANG targets
  - Target, group and file-level defines, include paths, preincludes and exclusions
- **IAR Embedded Workbench**
  - `.ewp` ARM configurations
  - Configuration-level defines, include paths, preincludes, extra options and exclusions
- **Platform**
  - Windows
  - Local folders only; SSH remote workspaces are not supported
- **Winc**
  - `>=0.4.0`

The plugin parses project XML directly and does not need to build the project. When an installed toolchain is detected, its system include paths are added automatically:

- IAR: `arm\inc`, `arm\inc\c`, `arm\inc\cpp`, `arm\inc\libcpp`, `arm\CMSIS\Core\Include`
- Keil ARMCLANG: `include`, `include\libcxx`, `lib\clang\<version>\include`

The toolchain location can also be specified with `IAR_ROOT`, `EWARM_ROOT`, `KEIL_ROOT` or `MDK_ROOT`.

## Installation

- **Winc Registry**: search for `Embedded CCGen` under **Settings → Plugins** in Winc (available after the registry PR is merged).
- **Development plugin**: load this folder as a development plugin:
  ```text
  plugins/embedded-ccgen
  ```
- **Prebuilt program**: `main.binaries.windows-x64` points to the GitHub Release asset:
  https://github.com/ProudRabbit/winc-embedded-ccgen/releases/tag/v0.1.0

The first activation asks for approval to:

- Start the bundled `winc-embedded-ccgen.exe`
- Read and write files in the workspace folder
- Start the main process automatically when matching documents open

## Usage

1. Open a workspace containing Keil or IAR projects in Winc.
2. Open a C or C++ document. The plugin starts automatically, scans the workspace and updates the status bar summary.
3. Click the **Compile Database** status bar button, or open the same page from the command palette.
4. Select a project and Target / configuration in the sidebar.
5. Click **Generate** / **Regenerate**. With automatic regeneration enabled, changing the project or target regenerates immediately.
6. If clangd does not refresh automatically, run **Restart Language Server** from the command palette.

## Generated Files

Files are written to the workspace root:

- `compile_commands.json`: standard compile database consumed by clangd and Winc; an existing file not owned by the plugin is backed up before replacement
- `.clangd`: clangd configuration; an existing file not owned by the plugin is backed up under a unique `.bak` name
- `.winc/compiler-command/state.json`: selected project and target state
- `.winc/compiler-command/databases/*.json`: cached databases for each project and target

Only the selected target is active in the root `compile_commands.json`, avoiding conflicting entries for the same source file.

Winc's clangd client watches `compile_commands.json` and `.clangd` and reloads them automatically. Winc currently does not expose a language-server restart API to plugins, so the plugin displays the manual restart reminder after generation.

## Repository Layout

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

## Development

```powershell
wp check plugins/embedded-ccgen --winc D:\01_Software\Winc-portable\winc.exe
wp build plugins/embedded-ccgen
wp lint plugins/embedded-ccgen
wp test plugins/embedded-ccgen
winc plugin check plugins/embedded-ccgen
cargo test --manifest-path plugins/embedded-ccgen/Cargo.toml
```

Standalone command-line mode:

```powershell
plugins\embedded-ccgen\.winc-bin\winc-embedded-ccgen.exe --generate <workspace> --project <project-file> [--config <name>]
```

## License

MIT License. See [LICENSE](LICENSE).
