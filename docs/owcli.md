# OwCLI — terminais, o fork e o gateway

O **OwCLI** tem duas metades. Uma é a tela de terminais do app: sessões de verdade
(pseudoterminal no Rust, xterm.js na webview) lado a lado, com lista, grade e avisos. A
outra é o agente: um fork do [Codex CLI da OpenAI](https://github.com/openai/codex)
(Apache-2.0) que pensa só com os modelos do OpenWeights. Este documento é o lado do app;
o lado do fork (regras, arquivos do upstream editados, o contrato em detalhe, medições)
está no `FORK.md` do próprio fork.

## Por que um fork do Codex

- **É um agente de terminal.** A TUI do Codex roda dentro de um pseudoterminal como
  qualquer programa, então a mesma tela serve para o agente, para shells e para os
  harnesses de fora (Claude Code, Aider, OpenCode).
- **Fala com o llama.cpp sem tradução.** O Codex só fala Responses API, e o
  llama-server pinado já atende `/v1/responses`. O spike rodou o Codex **sem
  modificação** contra ele e fez 4 de 5 tarefas com zero reescrita de requisição (a
  que falhou foi MCP; ver adiante).
- **O resto é configuração.** Provedor, catálogo, token e o que liga ou desliga entram
  como `-c` pela linha de comando, montados por um crate nosso. O que é do upstream
  quase não muda, e a sincronização é por tag estável.

## Licença e marca

O Codex é Apache-2.0. O fork mantém o `NOTICE` do upstream e acrescenta o nosso, e o
`FORK.md` lista cada arquivo do upstream editado (o aviso de modificação que a licença
pede). "Codex" e "OpenAI" são marcas: o produto se chama OwCLI, a relação aparece como
"baseado no Codex CLI da OpenAI (Apache-2.0)", e a marca troca nas telas só quando o
lançador define `OWCLI=1`, então os testes e snapshots do upstream não mudam.

## Onde as coisas moram no app

| O quê | Onde |
|---|---|
| Pseudoterminais | `src-tauri/crates/pty` (`lr_pty`): sessões, anel, OSC, encerramento |
| Comandos dos terminais | `src-tauri/src/commands_terminal.rs` (evento `terminal`) |
| Gateway | `src-tauri/crates/owgw` (`lr_owgw`) |
| Gateway, `openweights.json`, modelos | `src-tauri/src/commands_owcli.rs` |
| Runtime pinado: pins, instalação, poda | `src-tauri/crates/owcli` (`lr_owcli`), sobre `lr_fetch::pins` |
| Estado e instalação do runtime | `owcli_status`, `owcli_instalar` (evento `owcli-runtime`) |
| Pacote do runtime por sistema | `.github/workflows/owcli-runtime.yml`, pré-release `owcli-runtime-<rev8>-v<n>` |
| Histórico | `src-tauri/src/owcli_historico.rs` |
| Arquivar, desarquivar, excluir, resumo da pasta | `src-tauri/src/commands_owcli.rs` |
| Pasta do agente (`~/OwCLI`, avulsa, retomar) | `src-tauri/src/commands_terminal.rs` (`raiz_owcli`, `pasta_do_agente`, `eh_pasta_avulsa`) |
| Projetos | `src-tauri/src/owcli_projetos.rs`, tabela `owcli_projects` (`lr_store`) |
| Agrupamento por projeto, erros `owcli-*` em palavras | `src/lib/owcliConversas.ts` |
| Catálogo compartilhado com o AgenticOw | `src-tauri/src/catalogo.rs` |
| Tela | `src/screens/OwCLI.tsx`, estado em `src/lib/terminals.ts` |
| Cartões "escolha o cérebro" | `src/components/agents/CartoesDasFontes.tsx` |
| Casa do OwCLI (conversas, config) | `OWCLI_HOME`, padrão `~/.owcli` |
| Pastas em que o agente trabalha | `~/OwCLI` (`OW_OWCLI_RAIZ` só em build debug) |
| Settings | `owcli.ativo` (já foi usado), `owcli.token` (token do gateway), `owcli.exclusoesPendentes` |
| Porta do gateway | preferida 11740, caminho `/owcli/v1` |
| Sincronizar com o upstream | skill `.claude/skills/owcli-atualizar-upstream`, `scripts/owcli-upstream.py`, `.github/workflows/owcli-upstream-check.yml` |

## Terminais

Cada sessão é um processo num pseudoterminal (`portable-pty`, ConPTY no Windows):

- **Ambiente do sistema.** O filho parte de `env_clear()` mais
  `lr_proc::host_environment()`, com a pasta de trabalho sempre explícita. No AppImage,
  herdar o ambiente do pacote derruba os programas que o shell chamar. O teste-barreira
  do `lr_proc` procura `CommandBuilder::new(` além de `Command::new(`.
- **Anel e deslocamento.** A saída vai para um anel por sessão, com o deslocamento em
  bytes. Quem se anexa pede "desde o byte N" e recebe o que falta, sem buraco nem
  duplicata, e é assim que a tela volta depois de trocar de aba ou recarregar.
- **Controle de fluxo.** A tela confirma o que desenhou. Acima de 512 KiB sem
  confirmação o leitor para, e o kernel segura o filho: um `cat` de arquivo grande não
  enche a memória do app.
- **Transporte.** Um `Channel` do Tauri com `InvokeResponseBody::Raw`; cada mensagem é
  `[deslocamento u64 LE][truncado u8][dados]`. Nunca `Channel<Vec<u8>>`, que o serde
  transforma num array JSON de números.
- **OSC no Rust.** Título (OSC 0/2), pasta (OSC 7) e "precisa de você" (OSC 9, OSC 777
  e BEL) viram avisos do evento `terminal`, que a lista escuta mesmo com a tela fechada.
  O lançador põe o Codex para notificar por OSC 9 sempre.
- **Encerramento por sessão.** Fechar manda SIGHUP e, passado o prazo, mata tudo o que
  tem o `sid` da sessão (varredura de `/proc` no Linux, `ps` no macOS; Job Object no
  Windows). `kill(-pid)` não pegaria os jobs do shell. Ao sair do app, `shutdown_blocking`
  encerra todas.

Na webview, cada sessão tem uma instância do xterm.js que vive fora do React: o elemento
muda de painel sem recriar o terminal. Três armadilhas custaram caro:

- O Tauri acrescenta hash ao `style-src` e isso desliga o `'unsafe-inline'`: todo
  `<style>` criado em runtime (o xterm cria vários) era bloqueado. A correção é
  `dangerousDisableAssetCspModification: ["style-src"]` no `tauri.conf.json`.
- O fontconfig responde a qualquer família: a fonte monoespaçada é escolhida **medindo**
  no canvas, não confiando no nome.
- A área de transferência usa o `arboard` (só texto). O `tauri-plugin-clipboard-manager`
  exigiria subir o Tauri e o wry.

## O gateway

O OwCLI não conhece chave nem endereço de fonte nenhuma. Ele fala com
`http://127.0.0.1:<porta>/owcli/v1` e prova quem é com um token (comparação em tempo
constante). O gateway lê o prefixo do modelo, o que vem antes do **primeiro** `:`
(`local:`, `openrouter:`, `ninerouter:`), troca pelo id que a fonte conhece, injeta a chave
daquela fonte e repassa a resposta em streaming, byte a byte. `GET /models` lista os ids com
prefixo.

O corpo passa intacto, com uma exceção, só na fonte `local` (`lr_owgw::reescritas`): o Codex
manda as instruções em `instructions` e mensagens `developer` (permissões, ambiente, troca de
modelo) dentro de `input`, o llama.cpp as converte todas em `system`, e o chat template do
Ternary Bonsai 2 e do Qwen3.8 exige uma só, na primeira posição (`raise_exception('System
message must be at the beginning.')`). Isso chega ao Codex como HTTP 500, que ele traduz na
frase "We're currently experiencing high demand" — o spike não pegou porque o Qwen3-Coder e o
Qwen3-8B toleram. O gateway tira as mensagens `developer` e `system` de `input` e põe o texto
delas no fim de `instructions`, na ordem. O OpenRouter e o 9router recebem o pedido como veio.

Uma fonte sem chave não entra no catálogo: o 9router só tem a chave depois do primeiro boot
dele (a chave vem de arquivos que ele escreve), e sem ela todo pedido volta 401 "Missing API
key". Enquanto ela falta, o catálogo é refeito a cada poucos segundos, até oito vezes.

Nada disso nasce para quem nunca usou o OwCLI: o gateway e a casa só aparecem depois da
primeira sessão (setting `owcli.ativo`). Daí em diante o gateway sobe com o app e, a cada
catálogo novo (o mesmo agendamento do AgenticOw), reescreve o `openweights.json` na casa,
de forma atômica e só para o dono.

## O lançador

O `main` do CLI do upstream chama o crate `ow-launch` antes de tudo. O modo vem do nome
do binário: `owcli` é sempre o produto; `codex` (o que o cargo gera) só vira OwCLI com
`OWCLI_HOME` definido, e sem isso se comporta exatamente como o upstream, o que mantém a
suíte do upstream verde. No modo OwCLI o lançador:

- faz da casa do OwCLI o `CODEX_HOME`;
- injeta os `-c` fixos: telemetria, feedback, checagem de versão e dicas desligados,
  notificação por OSC 9, `windows.sandbox=unelevated`;
- desliga os recursos que falam com serviços da OpenAI ou sobem o daemon destacado
  (medido com `strace`: sem isso, o Codex fala com chatgpt.com e com o GitHub);
- registra o provedor `openweights` (Responses) apontando para o gateway, com o token
  pedido ao próprio binário (`auth.command` → `owcli --ow-token`), então o token nunca
  passa por argv nem por variável de ambiente;
- converte os modelos do `openweights.json` para o catálogo do Codex com os tipos Rust
  do upstream: uma mudança de esquema quebra na compilação do merge, não na máquina de
  ninguém.

No modo OwCLI o provedor também declara que não aceita ferramenta em namespace nem as
hospedadas da OpenAI. O Codex manda as ferramentas do MCP como `type: "namespace"`, e o
shim de Responses do llama.cpp só aceita `function` (llama.cpp#24295): descartava as
ferramentas sem erro. O fork as achata em `mcp__servidor__ferramenta` e reconhece esse nome
quando a chamada volta.

Ele se recusa a abrir uma conversa, com código 2 e uma mensagem nos dois idiomas, em três
casos: sem o `openweights.json`, com o gateway sem responder (o app foi fechado) e com o
catálogo vazio. Sem essa última recusa, o Codex cairia no modelo padrão dele, um da OpenAI.

## Abrir uma sessão do agente

`terminal_abrir_owcli` recebe pasta, aprovação, sandbox, modelo e, ao continuar, o id da
conversa. Valores de aprovação e sandbox fora da lista caem no recomendado
(`on-request`, `workspace-write`); id de conversa e modelo são validados antes de ir para a
linha de comando. O PTY leva `OWCLI_HOME`, `TERM_PROGRAM=OpenWeights` e
`CODEX_TUI_DISABLE_KEYBOARD_ENHANCEMENT=1`, porque o xterm.js não responde à sondagem do
protocolo de teclado do kitty.

O diálogo pede os modelos a `owcli_modelos`, que devolve o catálogo e o estado das
fontes. Sem modelo nenhum, mostra os cartões de fonte (os mesmos do AgenticOw).

O "+" da lista, o estado vazio, cada painel vazio da grade e a paleta (Ctrl+K) oferecem
sempre as duas saídas, agente e terminal. O caminho do agente relê `owcli_status` e decide:
instalado, abre o diálogo acima; com pacote para a máquina mas sem instalar, oferece a
instalação com o tamanho (só baixa se a pessoa aceitar); sem pacote, diz que o agente não
está disponível ali. A 0.25.0 saiu sem o agente, porque não havia runtime publicado.

## A pasta de cada conversa

Até a 0.27.2, uma sessão sem pasta escolhida abria o agente na pasta pessoal, e com o
sandbox recomendado (`workspace-write`) o modelo podia escrever em qualquer lugar dela. Ao
retomar uma conversa cuja pasta tinha sumido, o app caía na pasta pessoal também. Agora uma
conversa nova nunca abre na pasta pessoal (os shells continuam abrindo nela):

- **Sem projeto, a conversa é avulsa.** `pasta_do_agente` cria `~/OwCLI/<id>`, com
  `<id>` = `AAAAMMDD-HHMMSS-xxxx` (hora em UTC e 4 hex aleatórios). O nome é legível, ordena
  por data e nunca colide com `projetos/`. A pasta nasce com `create_dir`, que falha se ela
  já existe: duas abas abertas no mesmo segundo nunca dividem a pasta.
- **Com pasta (a de um projeto)**, ela precisa existir, como antes.
- **Retomar com a pasta sumida:** se ela era avulsa, o app a recria (até com a `~/OwCLI`
  inteira apagada). Qualquer outra pasta dá
  `owcli-pasta-sumiu: a pasta X não existe mais; recrie-a ou exclua a conversa.`, que a tela
  mostra como um diálogo com **Tentar de novo** e **Excluir a conversa**.
- **Exceção: as conversas de antes da 0.28.0** gravaram `cwd` = pasta pessoal. Ela existe,
  então continuar uma delas reabre o agente lá, com o sandbox valendo para a pasta pessoal
  inteira — é o lugar em que a conversa rodou. Para sair dela, comece uma conversa nova ou
  num projeto.
- **Só caminho completo:** `pasta_do_agente` recusa o caminho que não é absoluto aqui (o
  `/home/…` de um backup do Linux, no Windows, seria lido a partir do disco atual).
- **A avulsa vazia não fica para trás.** O rollout só nasce na primeira mensagem, então
  uma aba aberta e fechada sem nada escrito deixaria `~/OwCLI/<id>` vazia e sem conversa
  que a explique. `apagar_avulsa_vazia` (avulsa, vazia e sem aba viva nela; o
  `remove_dir` só apaga pasta vazia) roda quando a abertura falha, 3 s depois de fechar
  a aba (o fechar não espera o processo) e, no arranque, numa faxina das avulsas com mais
  de 60 s (`owcli_concluir_exclusoes_pendentes`). Uma conversa que rodou nela sem escrever
  nada também a perde, e tudo bem: ao continuar, a avulsa é recriada.

O que é avulso decide `eh_pasta_avulsa(raiz, caminho)`, uma função pura: filha direta da
raiz, nome no formato do id, sem `..` nem `.` no caminho, a pasta não pode ser link nem
junção, e o pai e a raiz são canonicalizados (o que também resolve a caixa no Windows). Ela
é a **única porta** para o app apagar uma pasta: só a avulsa sai junto com a conversa.

A raiz `~/OwCLI` vem de `app.path().home_dir()`. Num build debug, `OW_OWCLI_RAIZ` a troca
por uma pasta de teste; no app publicado a variável é ignorada.

## Projetos

Um projeto é um nome e uma pasta, guardados na tabela `owcli_projects` do banco do app
(`id`, `name`, `path UNIQUE`, `created_at`). A conversa de um projeto abre com `--cd` na
pasta dele, então o `cwd` gravado pelo OwCLI é exatamente essa pasta, e o agrupamento é
feito na tela (`agruparConversas`, em `owcliConversas.ts`) comparando os caminhos escritos
de um jeito só: barras normais, sem o `\\?\` e, no Windows, sem caixa. Nada é migrado: as
conversas antigas, que rodaram na pasta pessoal, ficam soltas e continuam retomáveis.

- **Pasta nova:** sem pasta, `owcli_projeto_criar` cria `~/OwCLI/projetos/<slug>` (o slug
  é o nome em minúsculas, sem acento, só letras, números e `-`), com `-2`, `-3`… se a pasta
  já existir no disco ou na lista.
- **Pasta existente:** ela precisa existir e não ser de outro projeto (a mesma pasta escrita
  com outra caixa também conta). São recusadas a pasta pessoal e qualquer uma que a
  contenha, a raiz do disco, a `~/OwCLI` e o que mora nela exceto `projetos/<nome>` (as
  outras filhas são as avulsas, que o app apaga com a conversa), caminho relativo ou com
  `..`. O motivo vem no erro `owcli-projeto-pasta/<motivo>: …` (`inexistente`, `caminho`,
  `raiz-do-disco`, `pessoal`, `avulsas`, `contem-owcli`, `de-outro`, `demais`), e a tela
  o mostra traduzido.
- **Remover da lista** (`owcli_projeto_remover`) só tira o projeto do banco. **Nunca apaga
  arquivo**, e as conversas dele passam para a lista solta.
- O backup da configuração leva os projetos (`owcliProjects`: nome e caminho, sem segredo).
  Na importação (`aceita_no_import`), um caminho que não existe nesta máquina entra assim
  mesmo e aparece como pasta ausente; o caminho completo do outro sistema (`/home/…` no
  Windows, `C:\…` no Linux) também, desde que sem `..` — aqui ele não é absoluto, então
  `pastaExiste` é falso e o agente nunca abre nele. O que não passaria como projeto é
  contado em `ignored`.
- O slug sai da mesma tabela de letras sem acento nos dois lados (`owcli_projetos::slug` e
  `slugDoProjeto`, que mostra o caminho antes de criar); acento separado da letra (U+0300 a
  U+036F) some. Mudou uma, muda a outra: os testes dos dois têm os mesmos casos.

Na barra lateral, a tela tem três listas: **Abertas** (as sessões vivas), **Projetos** e
**Conversas** (as avulsas e as antigas). Cada projeto é recolhível (o estado fica no
`localStorage`, em `ow.owcli.projetosAbertos`, como `id → aberto`) e tem um **+** (agente
novo nele) e um **⋯** com Renomear, Abrir a pasta e Remover da lista. Um projeto cuja pasta
sumiu (`pastaExiste: false`) aparece com o nome esmaecido e o aviso, sem como abrir agente
nele; se a pasta some com o diálogo do agente aberto, o diálogo diz isso e não deixa
**Abrir** cair numa conversa avulsa. O diálogo do agente troca "Pasta pessoal / Escolher
pasta" pelo campo **Projeto**:
"Nenhum — conversa avulsa (~/OwCLI/…)" é o padrão, depois os projetos e "+ Novo projeto…".
Cada abertura do diálogo começa do zero; só o modelo é lembrado.

## O runtime e os pins

`binario()` procura, nesta ordem, `OW_OWCLI_BIN` (build de desenvolvimento do fork) e o
runtime pinado instalado em `<data>/runtimes/owcli/<tag>/`, conferido pelo `runtime.json`
(`name`, `format`, `revision`, `target` e `entry` têm de bater com o pin e o alvo). O
executável se chama `bin/owcli` (`bin/owcli.exe` no Windows): com outro nome o lançador do
fork não entra no modo OwCLI.

`owcli_instalar` baixa o pacote do alvo, confere tamanho e sha256 contra o `pins.json`
embutido (o pin herda a assinatura do updater), extrai, confere a identidade e instala de
forma atômica. Depois roda `owcli --version` numa casa descartável dentro da pasta do
runtime (no `/tmp` o Codex não cria os atalhos do arg0); um pacote que não roda na máquina é
removido e a tela oferece tentar de novo. O progresso sai pelo evento `owcli-runtime`
(`phase` = `download`, `verifying`, `extracting`, `checking`, `installed`; `progress`;
`failed`). As versões que não são a pinada saem no boot e depois de instalar: este processo
só abre sessões com o executável do pin atual.

Enquanto o `pins.json` não tem pacote (`assets: {}`), o agente aparece como "não disponível
aqui" em todo lugar, exceto com `OW_OWCLI_BIN`. Para testar a instalação de ponta a ponta
antes de publicar, só em build de desenvolvimento: `OW_OWCLI_PINS=<outro pins.json>` e
`OW_OWCLI_URL_BASE=<http://…>` (um `python3 -m http.server` na pasta do pacote serve).

### Subir um pin novo

1. Trocar `OWCLI_REVISION` e `OWCLI_TAG` no `owcli-runtime.yml` (a tag leva os 8
   primeiros caracteres da revisão).
2. Rodar o workflow com `publish` desligado até os alvos passarem, depois ligado: ele
   publica a pré-release (nunca a latest, que é de onde o updater lê) com o `pins.json`.
3. Copiar esse `pins.json` para `src-tauri/crates/owcli/pins.json`. O teste
   `os_pins_embutidos_sao_validos` confere tag, revisão, nomes, hashes e tamanhos.

Antes do pin vem a sincronização do fork com o upstream, e ela tem roteiro próprio: a skill
`.claude/skills/owcli-atualizar-upstream` (versionada aqui, porque mexe nos dois
repositórios) guia do relatório até o pin novo, parando para pedir o ok antes de cada push,
do merge na main do fork, do `publish=true` e da release. O relatório é do
`scripts/owcli-upstream.py`, só com a stdlib e só leitura (o único efeito no fork é buscar as
tags `rust-v*`):

- `status [--fork …] [--alvo rust-vX.Y.Z]` acha a base do fork (a tag estável mais nova que é
  ancestral de HEAD) e, para a tag alvo, mostra os commits que ela traz, os arquivos da tabela
  "Como reaplicar" do `FORK.md` que mudaram, os conflitos previstos (`git merge-tree`, sem
  tocar no working tree), as features novas cruzadas com a lista de `--disable` do
  `ow-launch`, workflows/`dependabot`/`CODEOWNERS` novos, o `model-provider`, o formato do
  pedido Responses que o `lr_owgw::reescritas` assume e os métodos `thread/*` do app-server
  que o histórico usa. Sai 0 em dia e 10 com atualização.
- `marcadores [--rev …]` conta os comentários `OwCLI (fork)`, para conferir depois do merge
  que nenhum ponto editado se perdeu.

Só tags estáveis `rust-vX.Y.Z` contam, como o `FORK.md` manda. O
`.github/workflows/owcli-upstream-check.yml` roda toda semana, compara a estável mais nova do
`openai/codex` com a "Base atual" do `FORK.md` e abre, atualiza ou fecha uma única issue
"OwCLI: rust-vX.Y.Z disponível". Ele nunca faz merge.

## O comando no terminal do sistema

Opt-in, em Configurações (modo Avançado), pelo módulo `lr_owcli::noterminal`. O app mantém um
ponto estável que aponta para o executável da versão pinada. Como o `codex` e o `git`, o
comando roda na pasta atual do terminal (`cd repo && owcli`): nada de pasta avulsa aqui, e o
"Novo terminal" do app abre na pasta pessoal.

- **Linux e macOS:** `~/.local/bin/owcli`, um link simbólico trocado de uma vez (link
  temporário + `rename`). O link é "nosso" quando o destino está sob `runtimes/owcli/`
  (o ancestral mais fundo que existe é canonicalizado, então `/home` e `/var/home` são o mesmo
  lugar; `..` desqualifica; o nome sozinho nunca basta, porque o link de outro perfil ou de um
  build de desenvolvimento tem o mesmo formato). Um `owcli` que não é nosso é conflito
  (`owcli-path-conflict:<caminho>`) e nunca é tocado, nem ao desativar. Sem nada no lugar, o link
  é criado direto (o `EEXIST` do kernel é a resposta se a pessoa puser um arquivo no meio do
  caminho); só a troca de um link nosso usa link temporário + `rename`.
- **Windows:** a pasta `bin` da versão na entrada `Path` de `HKCU\Environment`, gravada como
  `REG_EXPAND_SZ`, mais o aviso `WM_SETTINGCHANGE`. Só sai a entrada que mora em `runtimes\owcli`
  (`editar_path`, função pura testada: as outras entradas ficam byte a byte, inclusive as com
  `%VARIÁVEL%`), mais as entradas órfãs de outra pasta de dados (o formato
  `…\runtimes\owcli\owcli-runtime-…`). Um `Path` que não é texto, com caractere nulo ou com par
  substituto solto não é regravado (a leitura é estrita: nada de `from_utf16_lossy`), e um que
  passaria de 8000 unidades UTF-16 só é recusado se cresceu — tirar a nossa entrada nunca fica
  preso. Ler, editar e gravar rodam sob uma trava, e o aviso de ambiente sai numa thread à parte.
  Nada de `.cmd` (Ctrl+C perguntaria "Terminate batch job?"). O desinstalador não limpa o
  `Path`: a entrada que sobra é inofensiva, e o cartão mostra "Desativar" também sem o agente
  instalado.

`manter_versoes` roda depois de instalar e no boot: aponta o link para a versão atual **antes** de
podar, e não poda nada se a atual ainda não está instalada (o app atualizou e o agente não foi
reinstalado: a versão antiga continua servindo o terminal) nem se apontar falhou. A poda também
deixa de fora a pasta que ainda tem um processo rodando (`lr_owcli::uso`: `/proc/*/exe` no Linux,
`ps` com o caminho canonicalizado no macOS, o `.exe` não abrir para escrita no Windows) — o
`auth.command` de uma sessão aberta antes da atualização é o caminho dela, chamado a cada minuto.

Ativar o comando também liga o OwCLI (`owcli.ativo`, o gateway e o `openweights.json`): sem isso,
quem ativa antes de abrir o agente no app teria um `owcli` que se recusa a abrir.

Sem o app aberto, o `owcli` do terminal se recusa com a mensagem do lançador (não há gateway).
O que não foi verificado numa máquina de verdade: o `Path` do Windows e o `ps` do macOS (só
compilam, com o clippy cruzado).

## Histórico

Quem lê as conversas gravadas é o próprio OwCLI: `owcli app-server` fala JSON-RPC, uma
mensagem por linha, pelo stdio. Cada consulta sobe o processo, faz `initialize`, o pedido
(`thread/list`, `thread/read`, `thread/name/set`, `thread/archive`, `thread/unarchive`,
`thread/delete`;
um por vez, porque o próximo pode depender da resposta) e fecha o stdin, e o processo sai
sozinho. São 0,1 s, então não há servidor vivo para supervisionar. A lista segue o
`nextCursor` até 200 conversas, a mais recente primeiro (`updated_at`), e cada uma vem com
`arquivada: false`. Ela é relida ao sair de uma sessão do agente e também quando uma sessão
nova começa. Continuar uma conversa é `owcli resume <id>` numa sessão nova, com o modelo dela
se ainda estiver no catálogo.

### Excluir com Desfazer

Excluir tem dois tempos, para o Desfazer não depender de guardar a conversa em outro lugar:

1. **`owcli_arquivar(id)`** chama `thread/archive`, tira a conversa da lista e põe o id no
   setting `owcli.exclusoesPendentes`. A tela mostra o aviso "Conversa … excluída." com
   **Desfazer** por 8 s. `owcli_desarquivar(id)` (o Desfazer) tira o id das pendentes
   **antes** de chamar `thread/unarchive` e devolve a conversa (ou `null`, se não havia
   arquivada). Se a volta falhar, a conversa fica arquivada mas fora das pendentes: escondida,
   nunca apagada sozinha; a tela relê a lista e mostra o erro com **Tentar de novo**.
2. **`owcli_excluir(id, apagarPasta)`**, quando o aviso expira ou é fechado no "x", chama
   `thread/delete`, que vale também para a conversa arquivada. Em seguida, a pasta da
   conversa só vai junto se for avulsa (`eh_pasta_avulsa`) e nenhuma outra conversa a usar,
   arquivadas inclusive; uma varredura que não terminou deixa a pasta. Vazia, vai sempre; com
   arquivos, só com `apagarPasta`. Pasta de projeto nunca vai, nem a avulsa com um ponto de
   montagem dentro (no Linux, o `remove_dir_all` atravessaria um bind, sshfs ou rclone
   montado ali; `tem_montagem` lê o `/proc/self/mountinfo`). O `thread/delete` tem o prazo
   dele, e a varredura vem depois com outro: se ela falhar ou estourar, o delete já feito
   não vira erro — a conversa sai das pendentes e a pasta fica.

Antes do segundo tempo, a tela chama `owcli_pasta_resumo(caminho)` (só para a pasta com
cara de avulsa), que primeiro decide se a pasta é avulsa e só então conta arquivos e bytes,
sem seguir links: a pasta pessoal das conversas antigas ou um repositório com `node_modules`
nunca são percorridos. Se ela é avulsa e tem arquivos, a tela pergunta "Apagar também a
pasta de “…”?" com os números, e o foco começa em **Manter pasta**; fechar a pergunta mantém
a pasta. A exclusão e a pergunta moram fora do componente da tela (a pergunta usa o
`confirmar()` global), porque o Desfazer pode expirar com a tela fechada. As perguntas do
`confirmar()` fazem fila: duas exclusões que expiram juntas perguntam uma de cada vez, e a
pergunta que entra no lugar de outra ignora cliques por 400 ms. Com a fila de avisos cheia,
sai primeiro o aviso sem ação, então um Desfazer não termina antes do prazo por causa de
avisos comuns.

Se o app fechar antes de o aviso expirar, a conversa fica arquivada e pendente. No arranque,
`iniciarTerminais` chama `owcli_concluir_exclusoes_pendentes`, que termina de apagar o que
ficou **e ainda está arquivado** (uma varredura de `thread/list` com `archived: true`): a
pendente que alguém desarquivou — o `owcli` do terminal, ou um Desfazer cuja resposta se
perdeu — só sai das pendentes. Sem a lista inteira das arquivadas, nada se apaga. Pasta com
arquivos não é apagada (ninguém foi perguntado); se alguma ficou, a tela avisa. Assim nunca
sobra conversa arquivada por outro caminho.

Uma conversa que uma aba viva pode estar escrevendo não é arquivada nem excluída: a aba
retomou aquele id, está na mesma pasta avulsa, ou a conversa nasceu na mesma pasta depois
de a aba abrir (o lançamento de cada aba do agente fica guardado para isso). A conversa
mais velha que uma aba passou a escrever pelo `/resume` da TUI o app não vê; quem a protege é
a trava de escrita do OwCLI, que faz o `thread/archive` e o `thread/delete` recusarem a
conversa com escritor vivo ("already has an active writer") antes de mexer em arquivo. Nos
dois casos o erro é `owcli-aba-aberta: …`, e a tela pede para fechar a aba antes. Um segundo
Delete com o primeiro ainda arquivando não repete o pedido, e o foco passa à conversa
vizinha em vez de cair no `body`.

| Comando | O que faz |
|---|---|
| `terminal_abrir_owcli { pedido }` | sem pasta, cria a avulsa; ao retomar, `owcli-pasta-sumiu:` se a pasta (não avulsa) sumiu |
| `owcli_historico` | até 200 conversas, com `arquivada: false` |
| `owcli_projetos` | os projetos por nome (sem caixa), com `pastaExiste` |
| `owcli_projeto_criar { nome, pasta? }` | sem pasta, `~/OwCLI/projetos/<slug>`; erros `owcli-projeto-nome/<motivo>:` e `owcli-projeto-pasta/<motivo>:` |
| `owcli_projeto_renomear { id, nome }` | `owcli-projeto-inexistente:` se ele saiu da lista |
| `owcli_projeto_remover { id }` | tira da lista; nunca apaga arquivo |
| `owcli_arquivar { id }` | primeiro tempo do excluir; `owcli-aba-aberta:`, `owcli-conversa-inexistente:` |
| `owcli_desarquivar { id }` | o Desfazer; sai das pendentes antes; `null` se não havia arquivada |
| `owcli_excluir { id, apagarPasta }` | apaga de vez e, pela regra acima, a pasta avulsa; `owcli-pasta-ficou:` se a pasta não saiu |
| `owcli_pasta_resumo { caminho }` | `{ arquivos, bytes, avulsa }`; só a avulsa é contada, qualquer outra dá zero |
| `owcli_concluir_exclusoes_pendentes` | no arranque; só a que ainda está arquivada; pasta com arquivos fica; faxina das avulsas vazias |

Os erros que a tela reconhece começam por um código (`codigo: texto`), como o
`owcli-not-installed:` de antes, ou `codigo/motivo: texto` quando a família tem casos
(`owcli-projeto-pasta/pessoal: …`). `motivoDoOwcli` os traduz pelo código e pelo motivo; a
frase em português do backend fica para o log e para um motivo que a tela ainda não
conheça. Se o `remove_dir_all` falhar depois de a conversa já ter sido apagada, o erro é
`owcli-pasta-ficou: <erro do sistema>`, que a tela diz como "a conversa foi excluída, mas a
pasta ficou".

## Testes

- `lr_pty`: sessões com `sh -c` reais (OSC, anel sem buraco, ack segurando o produtor,
  encerramento sem órfão conferido em `/proc`, o ambiente do sistema e o do pedido
  chegando ao filho). O teste-barreira do `lr_proc` garante que nenhum PTY nasce com o
  ambiente do AppImage.
- `lr_owgw`: contra uma fonte falsa em hyper (401 sem token, rota e chave por fonte, SSE
  byte a byte e em pedaços, 404 que diz a fonte que falta, troca de token a quente).
- `lr_owcli` e `lr_fetch::pins`: pin embutido válido, identidade do `runtime.json` campo a
  campo (inclusive o nome `owcli` da entrada), instalado só com entrada e identidade, poda
  só do que não é a versão pinada, e instalação sem pacote que diz por quê.
- `commands_owcli` e `owcli_historico`: o arquivo nunca leva chave de fonte, nasce `0600`,
  ids com prefixo, validação do que vai para a linha de comando, a conversa JSON-RPC
  contra um `app-server` de mentira em `sh` (inclusive a paginação pelo `nextCursor`), as
  exclusões pendentes, a regra da pasta (só a avulsa sem uso vai embora; a de projeto fica)
  e o `contar` que não segue link. `historico_de_verdade` (`#[ignore]`) roda listar,
  arquivar, desarquivar e excluir contra o `owcli` real numa casa temporária:
  `OW_TESTE_OWCLI_BIN=…/owcli.exe cargo test -p openweights -- --ignored historico_de_verdade`.
- `commands_terminal`: o id da pasta avulsa (calendário civil em UTC), `eh_pasta_avulsa`
  (caminho de fora, `..`, a pasta `projetos`, link com nome de id, caixa no Windows), a regra
  de retomar (recria a avulsa, até com a raiz inteira sumida; recusa a outra) e a aba viva.
- `owcli_projetos`, `lr_store::owcli_projects` e `config_io`: slug e sufixo, nome conferido,
  as pastas recusadas (também para caminho que não existe), remover sem tocar na pasta, a
  mesma pasta que não entra duas vezes, e os projetos indo e voltando no backup.
- Playwright (`tests/e2e/owcli.spec.ts`), com o backend simulado de `lib/terminals.ts`:
  abrir, digitar, grade, avisos, o diálogo do agente, o histórico e o painel sem modelos,
  a instalação do agente (tamanho antes, progresso, falha com nova tentativa), o aviso sem
  pacote para a máquina, o agente pelo painel vazio e pela paleta, além do portão de
  acessibilidade. E os projetos e o excluir: projeto com pasta nova e existente (com a
  pasta pessoal recusada), a conversa agrupada no projeto, recolher, renomear e remover; a
  pasta avulsa `~/OwCLI/<id>`; excluir, Desfazer, a recusa com a aba aberta e a pergunta da
  pasta com arquivos; o Desfazer que expira (com o relógio do Playwright, `page.clock`), que
  leva a avulsa vazia sem perguntar, guarda a cheia com **Manter pasta** e nunca toca na
  pasta de projeto; projeto e conversa com a pasta sumida. O simulado guarda tudo em memória;
  `__owcliPastasSumidas` finge pastas apagadas, `__pastaEscolhida` é o que o "Escolher…"
  devolve e `__owcliPastas()` lista as pastas que ainda existem.
- App real: `OW_OWCLI_BIN` aponta para um build do fork (sem o runtime pinado, a tela diz
  que o OwCLI não está instalado), `OWCLI_HOME` para uma pasta descartável, para não
  tocar em `~/.owcli`, e `OW_OWCLI_RAIZ` (build debug) para outra, para as pastas avulsas e
  de projeto não nascerem em `~/OwCLI`. No Linux, o Xvfb do box com `XDG_DATA_HOME` isolado.

## O que ficou para depois

- **`owcli` no PATH**, para usar os modelos do app a partir do terminal do sistema.
- TUI em português e visualizador de transcrição.
