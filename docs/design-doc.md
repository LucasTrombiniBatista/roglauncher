# Launcher para ROG Ally: design doc

2026-12-30

Um launcher em Rust que roda sobre o Windows 11, junta Steam e emuladores numa tela navegada pelo controle e abre no boot do ROG Ally. Status: planejamento, sem código.

| Assunto | Decisão |
|---|---|
| Objetivo | Uso pessoal e portfólio |
| Sistema | Windows 11 mantido; o app é uma camada por cima |
| Linguagem e interface | Rust com Slint |
| Abrir no boot | Configurado sozinho pelo instalador: início no login, sem administrador |
| Dedicação | Mais de 10 h por semana |

## Problema e sucesso

Hoje é preciso entrar na Steam ou em cada emulador para achar um jogo, muitas vezes passando pelo desktop. O launcher vira o único ponto de entrada.

O projeto deu certo se, por duas semanas de uso (meta):

- ligar o Ally e abrir um jogo não exigir toque na tela, mouse ou teclado;
- jogos da Steam e emulados aparecerem na mesma biblioteca;
- sair de um jogo sempre voltar ao launcher;
- o repositório tiver README, vídeo curto e instalador.

Playnite e ES-DE já resolvem boa parte disso. O motivo para construir é ter um visual próprio e aprender Rust num projeto que você usa.

## Escopo

| No MVP | Fora do MVP |
|---|---|
| Biblioteca única: Steam instalada e ROMs locais | Epic, GOG e Game Pass automáticos (entram à mão pelo cadastro) |
| Cadastro manual de jogos e de emuladores | Loja, conquistas, amigos |
| Capas e metadados com cache local | Editor visual de temas livre |
| Navegação completa pelo controle | Controle de TDP, ventoinha, RGB e botões ASUS: ficam no Armoury Crate |
| Personalização: tema, cor principal, cor de fundo, fonte, tamanho do texto e layout da biblioteca | Sincronização de saves |
| Abrir no boot, configurado pelo instalador | Instalar emuladores |
| Ajustes rápidos: volume, brilho, bateria, suspender, desligar | |
| Atalho para abrir o Armoury Crate | |
| Recentes e favoritos | |

Metas de desempenho, a confirmar no protótipo:

| Medida | Meta |
|---|---|
| Launcher aberto até aceitar o controle | até 2 s |
| Memória com a biblioteca aberta | até 150 MB |
| Uso de CPU com um jogo rodando | menos de 1% |
| Navegação | 60 quadros por segundo com 500 jogos |

## Experiência de uso

A tela inicial é uma fileira de capas grandes, no estilo dos portáteis Anbernic, com o jogo em foco ao fundo.

| Botão | Ação |
|---|---|
| Direcional ou analógico | Mover o foco |
| A | Abrir o jogo |
| B | Voltar |
| Y | Favoritar |
| LB e RB | Trocar coleção: Recentes, Favoritos, Steam, cada console |
| Start | Ajustes rápidos |

A tela também aceita toque. Alternativa descartada: grade densa de ícones, pior de ler numa tela de 7 polegadas.

Princípios: tudo o que é essencial funciona pelo controle, o foco é sempre evidente, a interface nunca trava durante varreduras e todo erro tem caminho de volta.

Telas do MVP:

1. Iniciando
2. Biblioteca, com coleções e sistemas
3. Detalhe do jogo e troca de capa
4. Abrindo o jogo e retorno com a sessão salva
5. Ajustes rápidos e confirmação de desligar
6. Erro e coleção vazia
7. Configurações: Jogos, Emuladores, Personalização, Capas, Aparelho (Armoury Crate), Controles e sobre

Referências de produto: [Scarlett](https://github.com/Eltarras/scarlett) (o projeto mais próximo), Playnite (catálogo), ES-DE (coleções por sistema), Steam Big Picture (navegação por controle) e Cocoon (layouts). Servem de inspiração; nenhum código ou arte é copiado.

## Cadastro de jogos e emuladores

A varredura acha a maior parte dos jogos; o resto entra à mão, pelo controle, em Configurações.

| Cadastro | Campos | Regras |
|---|---|---|
| Jogo | título, tipo (executável, ROM com emulador, link), arquivo ou link, coleção, argumentos, capa | Jogo manual nunca é apagado pela varredura; qualquer jogo pode ser ocultado sem ser apagado |
| Emulador | sistema, executável, argumentos com `{rom}`, pasta de ROMs, extensões | Gravado em `emuladores.toml`; botão para testar com um jogo; aviso quando o executável some |

Campos de texto abrem o teclado virtual do Windows. A tabela `game` ganha os campos `manual` e `oculto`; os emuladores continuam no TOML.

## Personalização

O usuário escolhe tema pronto (Carmim, Estante, Neon, Oceano, Menta), cor principal (12 opções), cor de fundo (8 opções escuras), fonte, tamanho do texto, layout da biblioteca (estante ou fileira) e animações completas ou reduzidas. A tela muda na hora e uma prévia mostra a estante; Ⓑ sai sem salvar e desfaz a prévia.

- As fontes são as que já vêm no Windows 11 (Segoe UI, Bahnschrift, Consolas), para não incluir arquivos de fonte no programa. Inter, Space Grotesk e pixel ficam para depois do MVP.
- O contraste é corrigido sozinho: fundo claro demais escurece, o texto sobre a cor principal vira escuro quando ela é clara, e o texto apagado clareia até 4,5:1. Um teste confere todas as 96 combinações.
- A aparência fica em `ajustes.toml`, seção `[theme]`; o padrão é Carmim (`#D11536` sobre `#2A0710`).
- Os layouts usam a mesma lógica de foco; só a tela muda. A grade fica para depois do MVP.

## Aparelho e Armoury Crate

O launcher não altera o hardware. TDP, ventoinha, perfis de desempenho, RGB e botões traseiros ficam com o Armoury Crate, o app da ASUS. Mexer nisso por fora exigiria privilégio de administrador e poderia brigar com o Armoury Crate.

A aba Aparelho mostra só leituras (bateria, tela, espaço livre) e um botão que abre o Armoury Crate. Quando ele fecha, o launcher volta ao foco. Volume, brilho e energia continuam nos Ajustes rápidos, pelas APIs normais do Windows.

## Instalação automática

O próprio `roglauncher.exe` é o instalador, por usuário e sem administrador. Ao abrir o programa baixado pela primeira vez, ele pergunta uma vez se deve instalar; `roglauncher.exe --instalar` instala sem perguntar.

1. Copia o programa para `%LOCALAPPDATA%\Programs\RogLauncher`, cria o atalho no menu Iniciar e a entrada em Configurações → Aplicativos, com desinstalar.
2. Acha a Steam e as pastas do EmuDeck e cria `emuladores.toml` com os emuladores encontrados.
3. Configura o launcher para abrir ao entrar no Windows (chave Run do usuário). Dá para desligar em Configurações → Aparelho.
4. Mostra o que encontrou e oferece abrir o launcher.

Decisão da etapa 5: o boot usa o plano B, início no login. O AnyFSE pede administrador, o que fere a regra de rodar sem privilégio, então fica fora do instalador; quem quiser o modo tela cheia do Xbox pode configurá-lo à parte.

Desinstalar tira o atalho, o início automático, a entrada em Aplicativos e a pasta do programa; como o instalador não troca o app inicial, o Windows volta a abrir como antes. Jogos, capas e ajustes ficam em `%APPDATA%\RogLauncher`, caso o usuário reinstale.

O log fica em `%APPDATA%\RogLauncher\data\logs`, com no máximo 512 KB mais uma cópia anterior. A pasta do usuário vira `%USERPROFILE%` e sequências com cara de chave viram `[oculto]`.

## Atalho durante o jogo

Uma combinação segurada no controle tira o usuário do jogo sem fechá-lo. Padrão: Select + Start, ajustável em `ajustes.toml` e depois na tela de Controles.

| Tempo segurando | Ação |
|---|---|
| 0,8 s | Volta ao launcher; o jogo continua aberto |
| 3 s | Fecha o jogo em primeiro plano (pede para fechar; encerra após 5 s) |

O botão Xbox fica de fora: o XInput não o informa e ele já é usado pela Steam e pelo Armoury Crate. Steam, Explorer e Armoury Crate nunca são fechados pelo atalho. Com o jogo na frente, os outros botões não mexem no launcher.

## Steam e EmuDeck

Jogos da Steam abrem dentro do Big Picture: o launcher abre o Big Picture e pede o jogo em seguida. O modo normal fica como opção em `ajustes.toml`.

Na primeira abertura, o launcher procura `Emulation\roms` nas unidades e os emuladores em `%APPDATA%\emudeck\Emulators`, e gera `emuladores.toml` só com os sistemas que têm ROMs e emulador instalado.

## Tecnologia

Slint é a recomendação: a interface é descrita numa linguagem própria, separada da lógica em Rust, o que ajuda num visual animado.

| Opção | A favor | Contra | Veredito |
|---|---|---|---|
| Slint | Layout declarativo e prévia ao vivo no VS Code | Linguagem extra; licença a escolher | Escolhida |
| egui | Rust puro, começo rápido, licença MIT ou Apache 2.0 | Redesenha a cada quadro; visual de console dá mais trabalho | Plano B |
| Tauri | Visual em HTML e CSS | Usa o WebView2, um motor de navegador | Descartada |

**Licença do Slint.** Há [GPLv3 para código aberto e uma licença gratuita para apps de desktop](https://github.com/GoldStrikeArch/rust-gui-desktop-ecosystem-state/blob/main/report/06-slint.md), que exige dar crédito. Para um portfólio público, as duas servem.

**Sobre memória.** Rust não tem coletor de lixo, o que dá uso previsível. Isso não garante um app leve: capas em alta resolução carregadas todas de uma vez pesam em qualquer linguagem. O launcher deve carregar só as capas visíveis e liberá-las ao abrir um jogo.

## Desenho do sistema

_(O doc original tem um diagrama de arquitetura e fluxo principal; veja no link.)_

A tela nunca espera a varredura: abre com o catálogo salvo e atualiza depois.

| Estado | O que acontece | Sai quando |
|---|---|---|
| Iniciando | Lê o catálogo salvo | A tela aparece |
| Navegando | Responde ao controle; varre e baixa capas em outra tarefa | Um jogo é aberto |
| Abrindo | Dispara o processo e mostra carregamento | A janela do jogo surge ou dá erro |
| Jogando | Janela oculta, capas liberadas, sem animação | O fim do jogo é detectado |
| Erro | Mostra o motivo e o caminho configurado | O usuário aperta B |

## Integrações, regras e dados

Os caminhos e comandos abaixo são suposições a confirmar no seu Ally.

| Integração | Como |
|---|---|
| Jogos da Steam | Ler `libraryfolders.vdf` e os arquivos `appmanifest`; abrir com `steam://rungameid/<id>` |
| Emuladores | Um comando por sistema num arquivo TOML, apontando para as pastas do EmuDeck |
| Capas | [API do SteamGridDB](https://www.steamgriddb.com/profile/preferences/api), com chave pessoal gratuita |
| Controle | [gilrs](https://docs.rs/crate/gilrs/latest) |
| Volume, brilho, bateria | APIs do Windows pelo crate `windows` |
| Boot | [AnyFSE](https://github.com/ashpynov/AnyFSE) como app inicial do modo tela cheia |

Por padrão, o gilrs no Windows só recebe o controle com a janela em foco. Isso serve ao launcher: ele não reage enquanto você joga.

Abrir a Steam por link não entrega ao launcher o processo do jogo. A etapa 0 testa como detectar o fim; a primeira hipótese é o valor `RunningAppID` no registro do Windows.

Regras:

- Um jogo é identificado pela origem mais o AppID ou o caminho da ROM.
- Jogo removido do disco some da tela, mas mantém favorito e histórico.
- Capa escolhida à mão nunca é sobrescrita.

| Tabela | Campos principais |
|---|---|
| game | id, origem, sistema, título, caminho ou AppID, favorito, disponível, manual, oculto |
| art | game_id, tipo, arquivo local, escolhida à mão |
| play | game_id, início, fim |

## Segurança e privacidade

- A chave do SteamGridDB fica no Gerenciador de Credenciais do Windows, nunca no repositório.
- O launcher roda sem privilégio de administrador.
- Comandos de emulador são executados com argumentos separados, sem passar por um shell.
- Sem telemetria; só os nomes dos jogos saem da máquina, para buscar capas.
- O repositório não inclui ROMs, BIOS nem capas de jogos.

## Organização do código

Um workspace Cargo separa a lógica da tela, para testar sem abrir janela.

| Pasta | Responsabilidade | Bibliotecas |
|---|---|---|
| `crates/core` | Modelo, catálogo, banco | `rusqlite`, `serde`, `toml` |
| `crates/sources` | Leitura da Steam e das ROMs | `walkdir` |
| `crates/art` | Download e cache de capas | `ureq`, `image` |
| `crates/system` | Processos, volume, brilho, energia | `windows` |
| `crates/app` | Interface e controle | `slint`, `gilrs` |

## Testes

| Item do MVP | Teste |
|---|---|
| Biblioteca | Unitários com arquivos de exemplo da Steam e pastas de ROM falsas |
| Recentes e favoritos | Unitários do banco, incluindo jogo removido do disco |
| Capas | Unitários do cache; sem rede, mostra um cartão com o título |
| Controle | Unitários da lógica de foco; roteiro manual no Ally |
| Abrir e voltar | Manual: Steam, PS2, jogo com launcher intermediário e emulador que falha ao abrir |
| Boot | Manual: reiniciar 10 vezes seguidas |
| Ajustes rápidos | Manual no Ally, comparando com o Windows |

O GitHub Actions roda `cargo test` e `cargo clippy` num runner Windows a cada push.

## Etapas

São 14 semanas, numa estimativa para 10 h semanais que inclui aprender Rust e Slint. As tarefas e datas estão em [plano-de-desenvolvimento.md](plano-de-desenvolvimento.md).

| Etapa | Semanas | Entrega | Pronto quando |
|---|---|---|---|
| 0. Protótipo de risco | 2 | Janela Slint com controle, boot, abrir e voltar da Steam e de um emulador | 10 boots seguidos e retorno ao foco nos dois casos |
| 1. Navegação | 2 | Fileira de capas com dados falsos | Metas de fluidez e memória batidas no Ally |
| 2. Biblioteca | 3 | Steam e ROMs, abrir e voltar | Um jogo de cada origem abre pelo controle |
| 3. Capas e metadados | 2 | Busca, cache, troca manual | Funciona sem internet depois da primeira busca |
| 4. Ajustes rápidos | 2 | Volume, brilho, bateria, energia | Tudo operável só pelo controle |
| 5. Acabamento | 3 | Instalador automático, personalização, README, vídeo | Duas semanas de uso sem precisar do desktop |

O cadastro manual de jogos e emuladores entra na etapa 2. O atalho para o Armoury Crate entra na etapa 4. Personalização e instalação automática entram na etapa 5, que passa a 3 semanas; o total vai a 14 semanas.

Decisão da etapa 0, definida antes do teste: se o AnyFSE falhar em algum boot ou atrapalhar os botões ASUS, o MVP usa o plano B, iniciar no login do Windows.

## Riscos

| Risco | Como reduzir |
|---|---|
| AnyFSE é de terceiros, instala como administrador e [pode ser marcado pelo Defender](https://github.com/ashpynov/AnyFSE) | Revisar o projeto antes de instalar; não desligar o antivírus; usar o plano B se houver dúvida |
| Atualização do Windows muda o modo tela cheia | O launcher também funciona como app comum |
| Jogo com launcher intermediário faz o processo terminar cedo | Acompanhar a árvore de processos; voltar à mão pela troca de apps do Windows |
| Curva de Rust e Slint atrasa | Etapas pequenas; trocar para egui só se a etapa 1 falhar |
| Escopo cresce para controle de hardware e lojas | Hardware fica no Armoury Crate; o resto só entra depois das duas semanas de uso |

O Windows também pode impedir um app em segundo plano de retomar o foco. Se isso acontecer na etapa 0, o launcher passa a ser minimizado e restaurado, ou fechado e reaberto, conforme o que funcionar no teste.

## Decisões e questões em aberto

| Decisão | Motivo |
|---|---|
| Não trocar o sistema | Manter compatibilidade com jogos e drivers atuais |
| Camada por cima, sem substituir o shell do Windows | Reversível e com menos risco de travar o aparelho |
| SQLite local | Um arquivo, sem servidor |
| Não emular dentro do app | Os emuladores já instalados fazem isso |

Em aberto:

- [ ] Nome do projeto
- [ ] Licença: GPLv3 ou a gratuita do Slint com código sob MIT
- [ ] Quais consoles entram primeiro além do PS2
- [ ] Seu Ally já mostra a opção de tela cheia em Configurações > Jogos?
- [ ] Onde estão as pastas do EmuDeck no seu Ally

## Referências

Consultadas em 30/12/2026.

- [AnyFSE](https://github.com/ashpynov/AnyFSE): launcher próprio no modo tela cheia; licença MIT
- [Slint: análise de licenças](https://github.com/GoldStrikeArch/rust-gui-desktop-ecosystem-state/blob/main/report/06-slint.md)
- [gilrs](https://docs.rs/crate/gilrs/latest): leitura de controle em Rust
- [SteamGridDB](https://www.steamgriddb.com/profile/preferences/api): chave da API de capas

Outras: [Scarlett](https://github.com/Eltarras/scarlett), [guia da Microsoft para launchers em portáteis](https://devdocs.xbox.com/build/gdk-and-engines/handheld/handheld-launchers) e [ES-DE no GitLab](https://gitlab.com/es-de/emulationstation-de).
