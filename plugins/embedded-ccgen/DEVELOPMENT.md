# Developing Embedded CCGen

Embedded CCGen is a Rust Winc code plugin. Winc starts `winc-embedded-ccgen.exe` on demand and exchanges JSON-RPC messages over standard input and output. The process renders the sidebar page, discovers projects directly in the workspace, and writes generated files directly to the workspace.

## Project layout

- `plugin.json`: code-plugin manifest.
- `src/main.rs`: JSON-RPC loop, page state, and standalone CLI.
- `src/parsers.rs`: Keil `.uvprojx` / IAR `.ewp` XML parsing and workspace discovery.
- `src/generator.rs`: compile-command construction, JSON/.clangd output, and persisted state.
- `src/ui.rs`: Winc page nodes.
- `src/model.rs`: project, configuration, state, and summary types.
- `src/i18n.rs`: process-side localized text loaded from `locales/`.
- `tests/embedded-ccgen/`: `wp test` workspace and scenarios.

## Commands

```powershell
wp check plugins/embedded-ccgen
wp lint plugins/embedded-ccgen
wp test plugins/embedded-ccgen
wp build plugins/embedded-ccgen
```

After building, the development binary is copied to `.winc-bin/winc-embedded-ccgen.exe`. Load the plugin as a development plugin in Winc or run `wp dev plugins/embedded-ccgen`.

## Architecture

Project parsing and generation are independent of the Winc protocol. `--generate <workspace> --project <file>` exercises the same parser and generator from a terminal, which is useful for checking real Keil/IAR projects without writing into their source directories.

The active Target/configuration is stored in `.winc/compiler-command/state.json`. Each generated target also has a copy under `.winc/compiler-command/databases/`; only the selected target is written to the workspace root as `compile_commands.json`.
