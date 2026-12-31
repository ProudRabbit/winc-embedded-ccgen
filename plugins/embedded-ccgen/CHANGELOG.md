# Changelog

## 0.1.2

- Build and publish Windows x64 and Windows ARM64 binaries.
- Remove Chinese navigation links from the English READMEs.

## 0.1.1

- Split CI and release workflows so GitHub Actions builds and publishes releases.
- Let the release workflow update `plugin.json` version and binary metadata from a version input or tag.
- Remove plugin version numbers from the README files.

## 0.1.0

- Add a Winc code-plugin sidebar for Keil MDK and IAR projects.
- Generate `compile_commands.json` and `.clangd`.
- Remember the selected project and Target/configuration per workspace.
- Put the page button and current project summary in the status bar.
- Start automatically when a C or C++ document opens and clarify the status bar button tooltip.
- Unify the plugin, sidebar page, command palette and status bar button display name.
- Add detected Keil and IAR toolchain include directories as system include paths.
- Show a notice after generation with the manual language server restart hint.
- Back up existing or user-modified `compile_commands.json` and `.clangd` files before replacement and keep the original file if an atomic rename fails.
- Restrict Keil toolchain paths to the configured Keil installation and correctly split escaped string defines.
- Require Winc 0.4.0 and build Windows release artifacts in GitHub Actions.
