# 生成Embed编译数据库

生成Embed编译数据库 is a compiler command generator for Winc. It scans the open workspace for Keil MDK and IAR Embedded Workbench projects, lets you switch between their targets or configurations, and writes a clangd-ready compile database.

Supported project files:

- Keil MDK `.uvprojx` / `.uvproj`, including ARMCC and ARMCLANG targets.
- IAR Embedded Workbench `.ewp` ARM configurations.

Toolchain include directories are detected automatically and emitted as `-isystem`, so standard headers such as `<stdio.h>` resolve without adding them to each project.

Generated files:

- `compile_commands.json`: the standard file read by clangd and Winc.
- `.clangd`: compiler-independent clangd settings. A custom existing `.clangd` is backed up once as `.clangd.bak`.
- `.winc/compiler-command/state.json` and per-target caches under `.winc/compiler-command/databases/`.

The plugin parses project XML directly, so Keil and IAR do not need to be installed on the machine. It works only with local folders on Windows. It does not run a build or send project data anywhere.

## Use

1. Open the project workspace in Winc.
2. Click the **生成Embed编译数据库** button in the status bar, or open **生成Embed编译数据库: 打开“生成Embed编译数据库”** from the command palette.
3. Select a project and a Target/configuration in the sidebar.
4. Click **Generate** or **Regenerate**. With **Regenerate after switching target** enabled, changing either selection regenerates immediately.

Only one target is active in the root `compile_commands.json` at a time. Previous target databases remain cached under `.winc/compiler-command/databases/`.
The plugin starts automatically when a text document opens, scans the workspace, and shows the selected IDE, project and Target/configuration in the status bar. The status bar button opens the Compile Database sidebar.
Winc's clangd client watches `compile_commands.json` and `.clangd`, so clangd reloads them automatically after generation.
After each successful generation, a notice reminds you to run **Restart Language Server** from the command palette if clangd does not refresh automatically.

## Requirements

- Windows
- Winc with code-plugin support (`>=0.3.602`)

The plugin starts only its own bundled `winc-embedded-ccgen.exe`. It declares workspace file access so it can read project files and write the generated compile database and clangd configuration.

## Development

```powershell
wp build plugins/embedded-ccgen
wp lint plugins/embedded-ccgen
wp test plugins/embedded-ccgen
```

The binary also has a standalone smoke mode:

```powershell
.\.winc-bin\winc-embedded-ccgen.exe --generate <output-folder> --project <project-file> [--config <name>]
```
