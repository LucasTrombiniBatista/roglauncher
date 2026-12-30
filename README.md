# RogLauncher

Launcher de tela cheia para o ROG Ally no Windows 11, feito em Rust e Slint. Junta jogos da Steam e ROMs do EmuDeck numa estante navegável só pelo controle.

## O que faz

- **Biblioteca** em estante ou fileira, com coleções (Recentes, Favoritos, Steam e um sistema por emulador), capas do SteamGridDB e busca por letra com LB/RB.
- **Jogar**: Steam pelo Big Picture, ROMs pelo emulador configurado, programas e links cadastrados à mão. Ao fechar o jogo, o launcher volta à frente.
- **Atalho durante o jogo**: segurar Select + Start volta ao launcher com o jogo aberto; segurar mais tempo fecha o jogo. Tempos ajustáveis em `ajustes.toml`.
- **Ajustes rápidos** (Start): volume, brilho, Configurações, Armoury Crate, suspender e desligar, com confirmação.
- **Configurações**: cadastro de jogos e emuladores, Personalização com prévia na hora, capas, e a aba Aparelho com bateria, tela, disco e início automático.
- **Hardware** (TDP, ventoinha, RGB, botões) fica com o Armoury Crate, que abre por um botão; quando ele fecha, o launcher volta ao foco.

## Privacidade e segurança

- Roda sem administrador e não executa comandos de shell.
- Sem telemetria. Há duas conexões de rede:
  - o SteamGridDB, só se você cadastrar uma chave; sai apenas o nome do jogo;
  - as releases deste repositório no GitHub, para a atualização automática; não sai nenhum dado seu.
- A atualização só baixa do GitHub, confere o SHA-256 publicado na release e só troca o programa sem jogo aberto. Para desligar: `auto_update = false` em `%APPDATA%\RogLauncher\config\ajustes.toml`.
- A chave do SteamGridDB fica no Gerenciador de Credenciais do Windows.
- ROMs, BIOS e capas nunca entram no repositório.
- O log local troca a pasta do usuário por `%USERPROFILE%` e esconde sequências com cara de chave.

## Instalar

1. Baixe `roglauncher.exe` e abra. Ele pergunta se deve instalar; diga sim.
2. Pronto: o programa vai para `%LOCALAPPDATA%\Programs\RogLauncher`, aparece no menu Iniciar e abre sozinho ao entrar no Windows.
3. A Steam e as pastas do EmuDeck são encontradas sozinhas. Emuladores fora do EmuDeck: Configurações → Emuladores, ou `config/emuladores.exemplo.toml` como modelo.

Atualizar: automático. O launcher procura versão nova ao abrir e em Configurações → Aparelho → Procurar atualização; baixa, confere e reinicia sozinho quando não há jogo aberto.

Desinstalar: Configurações do Windows → Aplicativos → RogLauncher, ou `roglauncher.exe --desinstalar`. Seus jogos, capas e ajustes ficam em `%APPDATA%\RogLauncher`.

## Controles

| Botão | Biblioteca | Em qualquer tela |
|---|---|---|
| ◀ ▶ | escolher jogo | trocar opção |
| ▲ ▼ | trocar coleção | mover o foco |
| LB / RB | pular por letra | trocar aba |
| Ⓐ | detalhes, jogar | confirmar |
| Ⓑ | | voltar |
| Ⓧ | trocar capa (no detalhe) | |
| Ⓨ | favorito | |
| Start | ajustes rápidos | |

No teclado: setas, Enter (Ⓐ), Esc (Ⓑ), Tab (Start), Q/E (LB/RB), X e Y.

## Desenvolvimento

```
cargo run -p roglauncher -- --janela            # em janela, sem oferecer instalação
cargo run -p roglauncher -- --falsos 500 --janela  # 500 jogos de teste
cargo test --workspace
cargo run -p rl-system --example aparelho       # leituras de bateria, tela, volume e brilho
```

| Crate | Papel |
|---|---|
| `crates/core` | Modelo, catálogo SQLite, `emuladores.toml`, ajustes, tema, navegação, log |
| `crates/sources` | Steam (`libraryfolders.vdf`, `appmanifest`), ROMs e EmuDeck |
| `crates/art` | Cache de capas e cliente do SteamGridDB |
| `crates/system` | Abrir jogos, sessões, janelas, aparelho, credenciais e instalação |
| `crates/update` | Atualização automática pelas releases do GitHub |
| `crates/app` | Interface Slint e controle (gilrs) |

A CI roda `cargo fmt --check`, `clippy -D warnings` e os testes no Windows a cada PR. Uma tag `v*` gera o executável e publica a release.

## Documentação

- [Design doc](docs/design-doc.md)
- [Plano de desenvolvimento](docs/plano-de-desenvolvimento.md)

## Licença

[MIT](LICENSE). A interface usa [Slint](https://slint.dev) sob a Slint Royalty-free Desktop License; o crédito aparece em Configurações → Aparelho.
