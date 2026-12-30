# RogLauncher

Launcher de tela cheia para o ROG Ally no Windows 11, feito em Rust e Slint. Junta jogos da Steam e ROMs locais numa estante navegável pelo controle.

## Estado

Etapa 0: estrutura do projeto, catálogo SQLite, varredura da Steam e de ROMs, abertura de jogos e primeira tela.

## Estrutura

| Crate | Papel |
|---|---|
| `crates/core` | Modelo, catálogo SQLite, `emuladores.toml` |
| `crates/sources` | Varredura da Steam (`libraryfolders.vdf`, `appmanifest`) e das ROMs |
| `crates/art` | Cache de capas (SteamGridDB na etapa 3) |
| `crates/system` | Abrir jogos e o Armoury Crate, sem shell e sem administrador |
| `crates/app` | Interface Slint e controle (gilrs) |

## Rodar

```
cargo run -p roglauncher
cargo test --workspace
```

Emuladores: copie `config/emuladores.exemplo.toml` para `%APPDATA%\RogLauncher\config\emuladores.toml`.

## Documentação

- [Design doc](docs/design-doc.md)
- [Plano de desenvolvimento](docs/plano-de-desenvolvimento.md)

## Licença

MIT. A interface usa [Slint](https://slint.dev) sob a Slint Royalty-free Desktop License, que pede crédito na tela Sobre.
