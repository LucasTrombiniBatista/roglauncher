# Plano de desenvolvimento


São 14 semanas a cerca de 10 horas cada, de 04/01 a 11/04/2027 (data de início suposta). A etapa 0 passa de 1 para 2 semanas, porque o retorno do jogo é o maior risco.

| Etapa | Período | Entrega |
|---|---|---|
| 0. Protótipo de risco | 04/01 a 17/01 | Boot, controle, abrir e voltar |
| 1. Navegação | 18/01 a 31/01 | Biblioteca com dados falsos |
| 2. Biblioteca | 01/02 a 21/02 | Steam e ROMs reais |
| 3. Capas | 22/02 a 07/03 | Artes com cache |
| 4. Ajustes rápidos | 08/03 a 21/03 | Volume, brilho, bateria, energia |
| 5. Acabamento | 22/03 a 11/04 | Instalador automático, personalização, README, vídeo |

## Etapa 0: protótipo de risco

- [ ] Anotar versão do Windows, se há a opção de tela cheia e onde ficam as pastas do EmuDeck
- [x] Criar o workspace Cargo e o CI (`fmt`, `clippy`, `test`, build Windows)
- [ ] Janela Slint em tela cheia que responde ao controle via gilrs
- [ ] Abrir um jogo de PS2 e detectar o fim do processo
- [ ] Abrir um jogo da Steam por `steam://rungameid` e detectar o fim; testar o valor `RunningAppID` no registro
- [ ] Trazer a janela de volta ao foco depois de cada um
- [ ] Testar o boot pelo AnyFSE e o plano B (iniciar no login)
- [ ] Registrar as decisões em um ADR curto

**Pronto quando:** 10 boots seguidos funcionam e os dois jogos voltam ao launcher. Se o AnyFSE falhar ou atrapalhar os botões ASUS, usar o plano B.

## Etapa 1: navegação

- [x] Tokens visuais: cores, tipografia, espaçamentos
- [ ] Fileira de capas com foco evidente e fundo contextual
- [x] Repetição ao segurar direção; A, B, Y, LB, RB e Start
- [x] Telas de detalhe e de erro
- [x] Testes da lógica de foco
- [ ] Medir fluidez e memória com 500 itens falsos

**Pronto quando:** 60 quadros por segundo e até 150 MB no Ally.

## Etapa 2: biblioteca

- [x] Banco SQLite com migrações e tabelas `game`, `art`, `play`
- [x] Leitura de `libraryfolders.vdf` e `appmanifest`, com arquivos de exemplo nos testes
- [x] Varredura de ROMs configurada por TOML
- [x] Varredura em segundo plano, abrindo pelo catálogo salvo
- [x] Favoritos, recentes e coleções
- [x] Estados de carregamento e falha ao abrir
- [x] Cadastro manual de jogos (executável, ROM, link) com campos `manual` e `oculto`
- [x] Cadastro de emuladores gravando em `emuladores.toml`, com botão de teste

**Pronto quando:** um jogo de cada origem abre e volta, só pelo controle.

## Etapa 3: capas

- [x] Cliente do SteamGridDB com chave no Gerenciador de Credenciais
- [x] Cache local e cartão com título quando faltar imagem
- [x] Escolha manual, nunca sobrescrita
- [x] Carregar só o visível; liberar ao abrir um jogo

**Pronto quando:** funciona sem internet depois da primeira busca.

## Etapa 4: ajustes rápidos

- [x] Volume e brilho
- [x] Indicador de bateria
- [x] Suspender e desligar, com confirmação
- [x] Mensagem clara quando uma operação falhar
- [x] Aba Aparelho: leituras e botão que abre o Armoury Crate e volta ao foco

**Pronto quando:** tudo funciona só pelo controle.

## Etapa 5: acabamento

- [x] Instalador e desinstalação que restaura o app inicial
- [x] Logs sem dados sensíveis
- [ ] README, licença e vídeo curto (README e licença prontos; o vídeo depende do Ally)
- [ ] Usar no dia a dia desde o primeiro dia da etapa
- [x] Personalização: tema, cores, fonte, tamanho do texto, layout da biblioteca, com prévia
- [x] Instalador automático: acha Steam e EmuDeck, cria `emuladores.toml`, configura abrir ao ligar o Ally

**Pronto quando:** duas semanas de uso sem precisar do desktop para jogar.

## Ajustes em relação ao benchmark

| Ponto | Ajuste |
|---|---|
| Abrir a Steam por link não entrega o processo do jogo | Testar outro sinal de término na etapa 0 |
| O Windows pode impedir um app em segundo plano de tomar o foco | Testar na etapa 0 |
| Há "retorno manual", mas o controle não é lido durante o jogo | No MVP, voltar pela troca de apps do Windows; sem captura global |
| Link do ES-DE aponta para o GitHub | Usar o [repositório no GitLab](https://gitlab.com/es-de/emulationstation-de) |

## Benchmarks conferidos em 30/12/2026

Conferência por resultados de busca; licenças ainda não verificadas.

| Projeto | Situação | O que observar |
|---|---|---|
| [Scarlett](https://github.com/Eltarras/scarlett) | Código aberto, em prévia, para Windows | O mais próximo do seu projeto; retomada rápida |
| [Playfront](https://github.com/AdriBuho/playfront) | Fora da sua lista; shell em .NET para o ROG Xbox Ally | Recursos ASUS que se desativam quando ausentes |
| [Cocoon](https://github.com/KansoMirai/CocoonFE) | Frontend Android | Layouts e widgets |
| [Jarngreipr](https://retrogamecorps.com/2025/10/27/dual-screen-android-handheld-guide/) | Launcher Android para o AYN Thor | Modos de tela e widgets |
| [Blip](https://www.androidauthority.com/blip-launcher-for-android-handhelds-3727499/) | Frontend Android | Navegação em uma ou duas telas |
| LiftOff, VisualLeap, Mimir | Não encontrados nas buscas | Deixar de fora até ter um link oficial |

## Rotina semanal

- Uma entrega pequena por semana, testada no Ally.
- Um PR por tarefa, com CI verde.
- Ideia nova vai para uma lista pós-MVP.
