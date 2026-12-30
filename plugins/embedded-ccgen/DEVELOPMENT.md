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

## Releasing

1. Update the version in `Cargo.toml` and the newest `CHANGELOG.md` heading, then commit and push to `main`.
2. Run the `Release Windows plugin` workflow from `main` with the version, or push a matching `vX.Y.Z` tag.
3. The workflow tests and builds the plugin, writes the version and binary metadata to `plugin.json`, commits that metadata to `main`, aligns the tag with the metadata commit, and creates a GitHub Release without overwriting existing releases.
4. Update the Winc Registry PR to the metadata commit and link the workflow run shown in the release summary.
