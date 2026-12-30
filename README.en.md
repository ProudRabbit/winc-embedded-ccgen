# Embedded CCGen

English | [简体中文](README.md)

**Embedded CCGen** is a Winc code plugin that generates `compile_commands.json` and `.clangd` configuration files for Keil MDK and IAR Embedded Workbench projects.

Current version: `0.1.0`

## Documentation

- [Full plugin documentation (English)](plugins/embedded-ccgen/README.en.md)
- [插件完整说明（中文）](plugins/embedded-ccgen/README.md)
- [Changelog](plugins/embedded-ccgen/CHANGELOG.md)
- [License](plugins/embedded-ccgen/LICENSE)

## Installation and Release

- [GitHub Release v0.1.0](https://github.com/ProudRabbit/winc-embedded-ccgen/releases/tag/v0.1.0)
- Development mode: load `plugins/embedded-ccgen` as a Winc development plugin
- The prebuilt Windows program is downloaded from `main.binaries.windows-x64` in `plugin.json`

## Support

- Keil MDK `.uvprojx` / `.uvproj`
- IAR Embedded Workbench `.ewp`
- Local Windows workspaces
- Winc `>=0.4.0` code-plugin environment

## Repository Layout

```text
winc-embedded-ccgen/
├─ README.md
├─ README.en.md
├─ plugins/
│  └─ embedded-ccgen/    # Plugin source and full documentation
└─ tests/
   └─ embedded-ccgen/    # wp test fixtures
```

See the [full plugin documentation](plugins/embedded-ccgen/README.en.md) for features, usage, permissions, generated files and development commands.
