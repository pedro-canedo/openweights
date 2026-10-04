---
name: owcli-atualizar-upstream
description: >-
  Sincroniza o OwCLI (fork pedro-canedo/owcli do OpenAI Codex CLI) com uma tag estável
  rust-vX.Y.Z do upstream openai/codex e republica o runtime pinado no OpenWeights: relatório
  do que a tag traz, merge no fork seguindo o FORK.md, revisão do que trava o desenho
  (features que falam com a internet, formato do pedido Responses, app-server thread/*),
  validação local, fechamento no fork e pin novo no app. Use quando o Pedro pedir para
  "atualizar o OwCLI", "sincronizar com o Codex", "trazer correções do upstream", subir o
  Codex do fork para uma versão nova, ou quando a issue "OwCLI: rust-vX.Y.Z disponível"
  aparecer.
---

# Atualizar o OwCLI com o upstream (openai/codex)

Dois repositórios, sempre pelo caminho absoluto (no Git Bash do Windows):

- **App:** `C:/Users/Pedro/projetos-pessoais/ai/LammaRunner` (remoto `origin` =
  pedro-canedo/openweights). Abaixo, `$APP`.
- **Fork:** `C:/Users/Pedro/projetos-pessoais/ai/owcli` (remotos `origin` =
  `git@github.com:pedro-canedo/owcli.git`, `upstream` = openai/codex, **clone blobless**).
  Abaixo, `$FORK`.

```bash
APP=C:/Users/Pedro/projetos-pessoais/ai/LammaRunner
FORK=C:/Users/Pedro/projetos-pessoais/ai/owcli
```

A lei é o `$FORK/FORK.md`: leia-o inteiro antes do passo 2. Resumo das regras que este
roteiro aplica: só tag estável `rust-vX.Y.Z` (nada de -alpha/-beta); merge, **nunca rebase**,
numa branch `sync/upstream-<tag>` que entra na `main` com `git merge --no-ff` (a regra 4 do
`FORK.md` ainda fala em PR: o passo 5 a alinha a este fluxo); `Cargo.lock` regenerado sempre,
nunca mesclado à mão; nomes
internos `codex-*` mantidos; workflows do upstream **desligados** (não apagados);
`dependabot` e `CODEOWNERS` apagados; cada ponto editado do upstream leva o comentário
`OwCLI (fork)` e uma linha na tabela "Arquivos do upstream editados".

**Paradas obrigatórias.** Os passos marcados com **(ok do Pedro)** param e pedem
confirmação explícita *nesta conversa* antes de rodar: todo `git push` (fork e app), o merge
na `main` do fork, `gh workflow run … -f publish=true`, qualquer tag ou release. Commit local
e branch local não precisam. Mensagens de commit em português, só conteúdo técnico, sem
nenhuma linha de atribuição (Co-Authored-By, "Generated with", links claude.ai/claude.com).

## 1. Relatório (só leitura)

```bash
python "$APP/scripts/owcli-upstream.py" status --fork "$FORK"
# outra tag que não a mais nova:
python "$APP/scripts/owcli-upstream.py" status --fork "$FORK" --alvo rust-vX.Y.Z
```

Ele busca só as tags `rust-v*` do upstream (único efeito no fork), acha a base (a estável
mais nova ancestral de HEAD) e, para o alvo, mostra: commits trazidos, os arquivos da tabela
"Como reaplicar" do `FORK.md` que mudaram, os conflitos previstos (`git merge-tree`, sem tocar
no working tree), o registro de features (novas, removidas, padrão mudado, cruzado com o
`DESLIGADOS` do ow-launch), workflows/dependabot/CODEOWNERS novos, `codex-rs/model-provider`,
o formato do pedido Responses e os métodos/tipos `thread/*` do app-server. Código de saída:
0 = já está na mais nova, 10 = há atualização, outro = erro.

Mostre ao Pedro, junto com o relatório, as notas das releases entre a base e o alvo:

```bash
gh release view rust-vX.Y.Z -R openai/codex
```

**O Pedro escolhe a tag.** Sem a escolha dele, pare aqui.

## 2. Merge no fork

```bash
cd "$FORK"
git status --short                 # tem de estar limpo
git switch main && git pull --ff-only origin main
python "$APP/scripts/owcli-upstream.py" marcadores --fork "$FORK" --rev HEAD   # anote o total
BASE=rust-vA.B.C                    # a base que o relatório mostrou
git switch -c sync/upstream-rust-vX.Y.Z
git merge --no-ff rust-vX.Y.Z -m "Sincroniza com o upstream rust-vX.Y.Z"
git diff --name-only --diff-filter=U   # os arquivos em conflito
```

Conflitos, **nesta ordem**. O `git checkout --theirs` só troca o conteúdo: o arquivo continua
em conflito até o `git add` (ou o `git rm`) que o marca como resolvido.

1. **Arquivos da tabela do `FORK.md`** (os `Cargo.toml` entre eles, que o `Cargo.lock` lê):
   resolva com a coluna "Como reaplicar": fique com a versão do upstream e reaplique o
   trecho marcado `OwCLI (fork)` (procure-o na versão de antes com
   `git show HEAD:<arquivo> | grep -n -A8 "OwCLI (fork)"`). Depois, `git add <arquivo>`.
2. **Arquivos do upstream sem marcador** (correções que eles copiaram para os dois ramos de
   release): só com o fork NUNCA tendo mexido no arquivo desde a base:

   ```bash
   git diff --quiet "$BASE" HEAD -- <arquivo> && git checkout --theirs <arquivo> && git add <arquivo>
   ```

   Se o `git diff --quiet` sair 1, o fork mudou o arquivo sem registrar na tabela (o
   relatório lista esses em "Arquivos que o fork mudou fora da tabela" — hoje o `NOTICE`,
   com o parágrafo do OwCLI): **pare e mostre ao Pedro**; a resolução é à mão, e o arquivo
   entra na tabela no passo 5.
3. **Arquivos gerados** (ex.: `app-server-protocol/schema/precomputed/*.zst`, fixtures de
   schema): `git checkout --theirs <arquivo> && git add <arquivo>`; se o teste de schema
   reclamar, regenere com `just write-app-server-schema` na raiz do fork.
4. **`dependabot.yaml` ou `CODEOWNERS` que o upstream mudou** (o fork os apagou: conflito
   modify/delete, `DU` no `git status`): `git rm <arquivo>` dentro do próprio merge.
5. **`codex-rs/Cargo.lock`: SEMPRE, com ou sem conflito**, depois dos `Cargo.toml`. O lock do
   fork tem os membros do workspace na versão da base, e o da tag os tem em `0.0.0`: só o
   nosso lado mexeu nessas linhas, então o git o mescla sem conflito e ele fica preso à versão
   velha — e o `cargo build --locked` da CI recusa.

   ```bash
   git checkout rust-vX.Y.Z -- codex-rs/Cargo.lock      # o lock da tag (resolve o conflito, se houver)
   (cd codex-rs && cargo update -w)                     # o ow-launch e os membros voltam, sem mexer nas versões da tag
   (cd codex-rs && cargo metadata --locked --format-version 1 >/dev/null)   # tem de passar
   git add codex-rs/Cargo.lock
   ```

Antes de concluir o merge:

```bash
git diff --name-only --diff-filter=U   # tem de sair vazio
python "$APP/scripts/owcli-upstream.py" marcadores --fork "$FORK"   # working tree: mesmo total do HEAD de antes
git diff --cached --stat
git commit                          # conclui o merge (mensagem já preenchida)
```

Se a contagem de marcadores não bater, algum ponto editado se perdeu: compare por arquivo
com a contagem anotada e reaplique antes de commitar.

Workflows novos do upstream (o relatório lista): **não apague**; eles são desligados no
GitHub depois do push (passo 5). `dependabot.yaml` ou `CODEOWNERS` que o upstream recriou
como arquivo novo, sem conflito: apague de novo (`git rm`) num commit próprio da branch.

## 3. Revisão do que trava o desenho

Leia o diff de verdade (`git diff rust-vBASE rust-vX.Y.Z -- <caminho>`), não só o relatório:

- **Features novas ou que mudaram de padrão** (`codex-rs/features/src/lib.rs`): toda feature
  que fala com chatgpt.com, api.openai.com, GitHub ou qualquer serviço de fora entra no
  `DESLIGADOS` de `codex-rs/ow-launch/src/lib.rs` (atualize o `FORK.md` se a regra mudar).
  Feature removida que está no `DESLIGADOS`: tire de lá (senão o lançador passa
  `-c features.<x>=false` para uma chave que não existe).
- **Formato do pedido Responses** (`codex-rs/codex-api/src/common.rs`,
  `codex-rs/codex-api/src/requests/`, `codex-rs/protocol/src/models.rs`): o gateway do app
  (`$APP/src-tauri/crates/owgw/src/reescritas.rs`) assume que as mensagens de sistema vêm com
  papel `developer` dentro de `input` (`unificar_sistema` as move para `instructions`), que o
  raciocínio vai com `summary` (o llama.cpp recusa `null`) e que as chamadas de função são
  `function_call` com `arguments` string (`reparar_chamadas`). Se algo disso mudou, o
  gateway muda junto, no app.
- **`codex-rs/model-provider/src/provider.rs`:** o `if` do OwCLI no começo de
  `capabilities()` continua cobrindo as ferramentas hospedadas novas?
- **app-server** (`codex-rs/app-server-protocol`): o histórico do app
  (`$APP/src-tauri/src/owcli_historico.rs`) usa:
  - `initialize`;
  - `thread/list`: os parâmetros `limit`, `cursor`, `sortKey: "updated_at"` (enum
    `ThreadSortKey`), `archived`, `modelProviders: []` e `sourceKinds` com a lista
    `TODAS_AS_ORIGENS`, que tem de ter todas as variantes do enum `ThreadSourceKind` (uma nova
    que falte deixa as conversas dela fora da varredura de quem apaga uma pasta; uma renomeada
    derruba o pedido); e os campos `id`, `name`, `preview`, `cwd`, `model`, `updatedAt`,
    `nextCursor`;
  - `thread/read` (`thread.cwd`, `thread.createdAt`);
  - `thread/name/set`, `thread/archive`, `thread/unarchive` e `thread/delete`;
  - as mensagens de erro que `erro_de_inexistente` e `erro_de_aba_aberta` reconhecem
    ("no rollout found for thread id", "thread not loaded", "already has an active writer").

  O relatório compara as variantes do `ThreadSourceKind` com o `TODAS_AS_ORIGENS` do app.
  Método renomeado, campo, parâmetro ou mensagem mudados = mudança no app.

Mostre ao Pedro o que achou e o que vai mudar (no fork e no app) antes de seguir.

## 4. Validação local

O target do cargo fica **fora** dos repositórios e com caminho curto (os caminhos dentro do
target passam fácil de 260 caracteres):

```bash
export CARGO_TARGET_DIR=C:/owt
cd "$FORK/codex-rs"
cargo build --locked --release --bin codex   # --locked: um lock inconsistente falha aqui, não na CI
cargo test -p ow-launch
cargo test -p codex-core owcli_achatar
RUST_MIN_STACK=16777216 cargo test -p codex-tui    # sem a pilha maior, um teste aborta o binário inteiro
```

Testes do upstream que falham fora da CI deles (worktree, git, largura de cabeçalho) estão
no `FORK.md`: confira contra a tag pura antes de culpar o merge.

Pacote e fumaça para o Windows, com o script da CI (a revisão é o HEAD da branch de sync).
O working tree do fork tem de estar limpo: a CI compila o commit, não o que ficou sem commit
(o `build` do script recusa o fork com mudança em arquivo versionado).

```bash
test -z "$(git -C "$FORK" status --porcelain --untracked-files=no)" || echo "commite antes (o Cargo.lock?)"
REV=$(git -C "$FORK" rev-parse HEAD)
S=<pasta de rascunho fora de %TEMP%>
cd "$APP"
python scripts/package-owcli-runtime.py build   --source "$FORK" --target win32-x64 --revision "$REV" --out "$S/bins"
python scripts/package-owcli-runtime.py package --source "$FORK" --target win32-x64 --revision "$REV" --tag "owcli-runtime-${REV:0:8}-v1" --bins "$S/bins" --output "$S/out"
python scripts/package-owcli-runtime.py smoke   --target win32-x64 --revision "$REV" --archive "$S/out/openweights-owcli-runtime-${REV:0:8}-v1-win32-x64.zip" --work "$S/smoke" --build-info "$S/bins/build.json" --sandbox tentar
```

Teste real no app (build debug, sem tocar em `~/.owcli`): `OW_OWCLI_BIN=$CARGO_TARGET_DIR/release/codex.exe`
e `OWCLI_HOME=<scratch>` (com `OWCLI_HOME` definido, o `codex` entra no modo OwCLI). Faça um
turno que roda um comando no shell, um turno com uma ferramenta MCP, retome a conversa e
exclua-a pelo histórico.

Se o Windows não compilar o fork, o `owcli-runtime.yml` com `publish=false` faz esse papel
nos 4 alvos: empurre a branch de sync (passo 5, com ok) e faça o passo 6 até o
`publish=false` com `OWCLI_REVISION` = HEAD da branch (o checkout do workflow aceita qualquer
commit empurrado). Depois do merge na main do fork, o sha muda: troque o pin para o da main
e rode de novo antes do `publish=true`.

## 5. Fechar no fork

No `FORK.md`, troque a linha da base **neste formato exato**, porque o workflow
`owcli-upstream-check.yml` do app a lê pela API:

```
Base atual: `rust-vX.Y.Z` (AAAA-MM-DD).
```

e acrescente uma linha a uma seção `## Sincronizações` (crie-a no fim do arquivo na
primeira vez): data, de qual tag para qual, conflitos resolvidos, features que entraram no
`DESLIGADOS`, testes que passaram. Na mesma edição:

- se a regra 4 ainda disser "num PR `sync/upstream-<tag>`", troque por "numa branch
  `sync/upstream-<tag>`, mesclada na `main` com `git merge --no-ff`" — é o fluxo deste
  roteiro (o Actions do fork está desligado: um PR não rodaria nada, e o merge `--no-ff` com
  a linha em `## Sincronizações` já é o registro);
- todo arquivo da seção "Arquivos que o fork mudou fora da tabela" do relatório que for do
  upstream ganha linha na tabela "Arquivos do upstream editados" (o `NOTICE`: "o parágrafo
  OwCLI no fim; reaplicar depois da versão do upstream"). Arquivo novo nosso não precisa.

Commit na branch.

**(ok do Pedro)** antes de cada comando abaixo:

```bash
cd "$FORK"
git push -u origin sync/upstream-rust-vX.Y.Z  # o clone é parcial: o push busca no upstream os blobs que faltam
git switch main && git merge --no-ff sync/upstream-rust-vX.Y.Z -m "Merge da sincronização rust-vX.Y.Z"
git push origin main
```

Workflows novos do upstream: desligue cada um (o Actions do fork está desligado, mas eles
ficam desligados para o dia em que for religado):

```bash
gh workflow disable <arquivo.yml> -R pedro-canedo/owcli
# se o gh recusar com o Actions desligado: gh api -X PUT repos/pedro-canedo/owcli/actions/workflows/<arquivo.yml>/disable
```

Se nem assim der, anote no `## Sincronizações` do `FORK.md` quais faltam.

## 6. Pin novo no app

Em `$APP/.github/workflows/owcli-runtime.yml`, troque nos **três** lugares (a tag leva os 8
primeiros caracteres da revisão):

- `concurrency.group: owcli-runtime-<sha8>-v1`
- `OWCLI_REVISION: <sha completo da main do fork>`
- `OWCLI_TAG: owcli-runtime-<sha8>-v1`

O `workflow_dispatch` só enxerga workflows da branch padrão, então **esse commit sobe
sozinho para a main**, sem os outros commits locais:

```bash
cd "$APP"
git add .github/workflows/owcli-runtime.yml
git commit -m "OwCLI: runtime da rust-vX.Y.Z (fork em <sha8>)"
```

**(ok do Pedro)** — se a main local tem outros commits na frente da `origin/main`, suba só
este: `git fetch origin && git switch -c pin-owcli origin/main && git cherry-pick <sha> &&
git push origin HEAD:main`, depois volte à main local e rebase sobre a `origin/main`.

```bash
gh workflow run owcli-runtime.yml -R pedro-canedo/openweights -f publish=false
gh run list -R pedro-canedo/openweights --workflow owcli-runtime.yml -L 1
gh run watch <id> -R pedro-canedo/openweights
```

Quando os 3 alvos obrigatórios passarem (o macOS Intel é opcional e leva ~2 h):
**(ok do Pedro)** `gh workflow run owcli-runtime.yml -R pedro-canedo/openweights -f publish=true`.

Depois da pré-release publicada:

```bash
cd "$APP"
gh release download owcli-runtime-<sha8>-v1 -R pedro-canedo/openweights -p pins.json -D src-tauri/crates/owcli --clobber
cargo test --manifest-path src-tauri/Cargo.toml -p lr_owcli os_pins_embutidos_sao_validos
node scripts/release-gate.mjs        # o pin tem de bater com OWCLI_TAG/OWCLI_REVISION do workflow
```

Teste a instalação num build debug **sem** `OW_OWCLI_BIN`, `OW_OWCLI_PINS` ou
`OW_OWCLI_URL_BASE`: o app baixa do GitHub, confere o sha256 e roda `--version`.

Por último, a nota da próxima versão em `docs/releases/<versão>.md` (português e inglês,
no formato das anteriores; o portão docs-parity cobra) e, se a base mudou de forma visível,
`docs/owcli.md`. Commit local; push, tag e release só com **(ok do Pedro)**.

## 7. Armadilhas conhecidas

- **Clone parcial:** o fork é blobless (`remote.upstream.promisor=true`,
  `partialclonefilter=blob:none`). O push busca no upstream, sob demanda, os blobs que
  faltam: o upstream tem de estar acessível na hora do push. `git fetch --refetch upstream`
  **não** completa o clone (o `--refetch` reaplica o filtro da config e só baixa de novo
  commits e árvores); para ter tudo local, `git fetch --refetch --no-filter upstream`, que
  baixa o histórico inteiro do openai/codex.
- **`workflow_dispatch`** só vê workflows da branch padrão: o commit do pin sobe sozinho
  para a main antes de rodar o workflow.
- **macOS Intel** leva cerca de 2 h no runner; é alvo opcional (`continue-on-error`), o
  `pins.json` sai sem ele se falhar.
- **`--version`** do runtime imprime `codex-cli X.Y.Z`, não "OwCLI": o app só olha o código
  de saída.
- **"We're currently experiencing high demand"** é o Codex traduzindo qualquer HTTP 500 da
  fonte; a causa real está no corpo do 500 (log do llama-server ou do gateway, painel de logs
  do app `Ctrl+Shift+L`).
- **Tags de release do upstream moram em ramos próprios:** o ancestral comum do merge não é a
  tag base, e correções copiadas para os dois ramos aparecem como conflito em arquivo sem
  nada nosso (o relatório avisa).
- **Testes da TUI** precisam de `RUST_MIN_STACK=16777216`.
- **Actions do fork está desligado**: nada roda lá; a CI do runtime é a do app.
