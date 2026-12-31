# 生成Embed编译数据库

简体中文 | [English](README.en.md)

**生成Embed编译数据库**是一个 Winc 代码插件，用于为 Keil MDK 和 IAR Embedded Workbench 工程生成 clangd 使用的 `compile_commands.json` 和 `.clangd` 配置。

## 文档

- [插件完整说明](plugins/embedded-ccgen/README.md)
- [更新日志](plugins/embedded-ccgen/CHANGELOG.md)
- [许可证](plugins/embedded-ccgen/LICENSE)

## 安装与发布

- [GitHub Releases](https://github.com/ProudRabbit/winc-embedded-ccgen/releases)
- 开发模式：在 Winc 中加载 `plugins/embedded-ccgen` 目录
- 预编译程序由 `plugin.json` 的 `main.binaries.windows-x64` 和 `main.binaries.windows-arm64` 自动下载

## 支持范围

- Keil MDK `.uvprojx` / `.uvproj`
- IAR Embedded Workbench `.ewp`
- Windows 本地工作区
- Winc `>=0.4.0` 代码插件环境

## 仓库结构

```text
winc-embedded-ccgen/
├─ README.md
├─ README.en.md
├─ plugins/
│  └─ embedded-ccgen/    # 插件源码与完整文档
└─ tests/
   └─ embedded-ccgen/    # wp test 测试夹具
```

完整功能、使用流程、权限、生成文件和开发命令请查看 [插件中文说明](plugins/embedded-ccgen/README.md)。
