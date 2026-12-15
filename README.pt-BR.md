# OpenWeights

**Models. Your machine. Your rules.**

*[English](README.md) · **Português***

[![CI](https://github.com/pedro-canedo/openweights/actions/workflows/ci.yml/badge.svg)](https://github.com/pedro-canedo/openweights/actions/workflows/ci.yml)
[![Release](https://github.com/pedro-canedo/openweights/actions/workflows/release.yml/badge.svg)](https://github.com/pedro-canedo/openweights/releases)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue.svg)](LICENSE)
![Windows, macOS e Linux](https://img.shields.io/badge/plataformas-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-lightgrey)

📖 **[Documentação](https://pedro-canedo.github.io/openweights/pt/)** — guia de
instalação, modelos e quantização e as integrações.

Rode LLMs no seu PC sem terminal, sem CUDA e sem chute de quantização.

OpenWeights é um app desktop open-source que esconde o [llama.cpp](https://github.com/ggml-org/llama.cpp) atrás de uma interface simples: detecta o hardware, instala o runtime certo e indica quais modelos cabem na sua máquina. Tudo local — nada vai para a nuvem. Windows, macOS e Linux.

- 🔍 **Hardware no piloto automático** — identifica CPU, RAM, GPU e VRAM e baixa o build do llama.cpp que combina (CUDA, Vulkan ou só CPU).
- 🔎 **Uma tela de descoberta que responde antes do download** — a lista de
  modelos fica ao lado de um painel de detalhe com todas as quantizações e o
  veredito de hardware de cada uma, o que o modelo sabe fazer (visão,
  ferramentas, raciocínio) e o cartão que o autor escreveu, lido dentro do app.
- 🤗 **Modelos do Hugging Face, já filtrados** — busca GGUF e recomenda a quantização para o *seu* PC: verde roda inteiro na GPU, amarelo divide com a CPU, cinza fica só no processador.
- 💬 **Chat local** — streaming, markdown e histórico no disco; o modelo carregado troca pela barra de status.
- 🤖 **Um agente de código com tela própria** — o **AgenticOw**, nosso fork do [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) ([pedro-canedo/agenticow](https://github.com/pedro-canedo/agenticow)), é um item da barra lateral, ao lado do chat, e roda dentro da janela do app: trocar de tela nunca recarrega a sessão. Ele vem como runtime pré-compilado pela nossa CI e conferido contra o sha256 gravado no app — nada de `npm install` na sua máquina — e se atualiza junto com o OpenWeights. Fala português e inglês, escuta só em loopback, tem a telemetria do projeto original desligada e sempre enxerga os seus provedores e modelos atuais: a lista se atualiza ao vivo quando você sobe o motor, baixa um modelo ou troca uma chave, e as chaves de API ficam só na memória do processo, nunca em arquivo. Os outros agentes — Claude Code, Aider, OpenCode — abrem numa sessão de terminal dentro do app, apontados para a API local.
- 🖥️ **Terminais de verdade e um agente de código dentro do app** — a tela OwCLI roda shells (bash, zsh, PowerShell) e o **agente OwCLI**, nosso fork do [Codex CLI](https://github.com/openai/codex) ([pedro-canedo/owcli](https://github.com/pedro-canedo/owcli)) que pensa só com os modelos do app, lado a lado numa grade de 1, 2 ou 4 painéis. O agente se instala na primeira vez, com o tamanho mostrado antes e o pacote conferido contra o sha256 gravado no app. As conversas moram em projetos (uma pasta nova ou um repositório que já existe), e a que não tem projeto ganha uma pasta só dela em `~/OwCLI`, nunca a pasta pessoal; excluir vem com Desfazer. As sessões continuam rodando quando você troca de tela, e a que precisa de você ganha uma marca na lista e, com a janela sem foco, uma notificação do sistema.
- 🧭 **Simples para começar, tudo quando você quiser** — uma instalação nova abre no modo Simples, e o primeiro uso vai da detecção do hardware a um primeiro modelo que cabe e à primeira conversa. O Avançado mostra todas as telas e ajustes; a paleta de comandos (Ctrl+K) chega a qualquer tela ou ação nos dois modos.
- 🎛️ **Se ajusta à sua máquina sozinho** — ninguém precisa aprender o que são `-ts`, `-ub` ou `-ctk`. O app pergunta ao motor quais dispositivos existem e quanto sobra em cada um, lê o número real de camadas no arquivo e pergunta ao próprio llama.cpp quanto cada configuração custa de memória — então converge numa, em segundo plano, e refaz quando o retrato do hardware muda. O que você definiu na mão nunca é tocado. Se quiser os números, o painel mostra cada candidato e mede tokens/s de verdade em vez de confiar na estimativa.
- 🔌 **API compatível com OpenAI** — outros apps apontam para `localhost` e usam o mesmo modelo.
- 🩺 **O motor é verificado, não presumido** — o llama.cpp do app vive numa pasta dele, isolado do que você tenha no sistema. Pouco depois de abrir, o app **executa** o binário e lê a build que ele reporta: é o que separa "os arquivos estão lá" de "o motor funciona" (um pacote CUDA sem as DLLs ao lado passa na primeira checagem e falha na primeira carga). Build antiga depois de uma atualização, variante errada porque a placa mudou, pacote incompleto — cada caso tem uma frase e um botão, e as builds que ficaram para trás aparecem com o tamanho e a opção de devolver o espaço.
- 🎚️ **Todos os botões do llama.cpp, no visual** — especulação MTP, RoPE/YaRN, cache KV, reaproveitamento de cache e o resto: as flags que importam têm rótulo e dica em português, e **todas as outras são lidas do binário instalado**, então uma atualização do motor nunca deixa a interface para trás. Presets com nome (*MTP turbo*, *Economia de VRAM*), prévia do comando e do INI exatos, e o modelo carrega pela própria tela.
- 🖧 **GPU extra na rede** — duas máquinas na mesma rede carregam um modelo juntas: o arquivo fica em uma, a outra só empresta a placa, e um PC de 12 GB ao lado de um Mac de 18 GB viram 30 GB. Vem desligado, não anuncia nada até você ligar, e quem empresta a placa precisa aceitar o pedido na mão.
- 🌐 **Outras fontes de modelo** — além da sua máquina, as conversas podem ser atendidas pelo **OpenRouter** (centenas de modelos por uma chave só, com catálogo nativo mostrando preço e contexto) ou pelo **9router**, um roteador local com painel próprio que o app instala, roda e remove numa pasta isolada — Node portátil incluído, sem tocar no seu sistema. O painel do 9router abre embutido no app.
- 🎚️ **Decisões, um reflexo na frente dos seus modelos (opcional)** — um decisor local (um segundo llama-server compilado do fork parallel-decision do llama.cpp, com um modelo pequeno só para decidir) olha cada mensagem e decide em milissegundos se o modelo local deve pensar e quanto, em vez de um esforço fixo por conversa — sem a mensagem sair da sua máquina. Mensagens simples respondem mais rápido; as difíceis mantêm o orçamento inteiro. A mesma decisão chega aos agentes de código por um proxy local pequeno, que também serve `POST /v1/decision`. O Jev da TypeSafe no OpenRouter é a reserva opcional.
- 🏔️ **Modelos gigantes com o Strata** — um segundo motor, ao lado do llama.cpp, para MoEs grandes (Qwen3.8-Flash-Next, Qwen4-35B-A3B, Inkling 2) repartidos entre a placa, a RAM e o SSD. O Descobrir mostra o veredito do próprio Strata para a sua máquina, "Baixar e conversar" prepara tudo, e o app troca de motor ao escolher o modelo. Isolado na pasta do app e atualizado sozinho a partir de um feed assinado.
- 🌳 **Modelos Bonsai, com o motor que eles pedem** — os arquivos Ternary Bonsai 2 da PrismML usam tipos de tensor que o llama.cpp padrão recusa. O app lê o cabeçalho do arquivo, instala o fork da PrismML do llama.cpp junto com o download, num clique, e troca o servidor local para ele ao escolher o modelo (e volta à build oficial ao escolher outro). No Linux com NVIDIA, a versão CUDA 12.8 desse motor põe o PQ2_0 na placa.
- 🚪 **Ponto de entrada único (opcional)** — um Traefik local que encaminha um endereço só para o motor local e para o 9router, por prefixo, para apontar outra ferramenta ao OpenWeights sem decorar portas. Não é túnel: nada fica acessível pela internet.
- 📊 **Uso em tempo real** — CPU, RAM, GPU, VRAM e tokens/s enquanto você conversa.
- 🪶 **Leve de verdade** — núcleo em Rust + Tauri 2. Instalador de poucos MB, sem Electron.

## Instalar

Uma linha, sempre a versão mais recente:

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/pedro-canedo/openweights/main/scripts/install.ps1 | iex
```

```bash
# macOS e Linux
curl -fsSL https://raw.githubusercontent.com/pedro-canedo/openweights/main/scripts/install.sh | sh
```

Ou baixe o instalador à mão, da **[última versão](https://github.com/pedro-canedo/openweights/releases/latest)**:

| Sistema | Arquivo |
|---|---|
| Windows 10/11 (x64) | `OpenWeights_x.y.z_x64-setup.exe` |
| macOS 11+ (Apple Silicon e Intel) | `OpenWeights_x.y.z_universal.dmg` |
| Linux x64 (Debian/Ubuntu) | `OpenWeights_x.y.z_amd64.deb` |
| Linux x64 (qualquer distro) | `OpenWeights_x.y.z_amd64.AppImage` |

Depois de instalado, o app **procura versão nova sozinho** e atualiza com um clique —
não precisa voltar aqui.

**Os binários não são assinados** — assinar exige um certificado pago e anual, que
o projeto ainda não tem. O sistema vai avisar, e o contorno é este:

- **Windows**: em "Windows protegeu o computador", clique em *Mais informações* →
  *Executar assim mesmo*.
- **macOS**: o jeito mais simples é instalar pela linha de comando acima — o
  script já libera o app. Se você baixou o `.dmg` à mão e apareceu *"a Apple não
  conseguiu verificar se este app tem software malicioso"*:
  - **macOS 15 (Sequoia) ou mais novo**: tente abrir uma vez, depois vá em
    *Ajustes do Sistema → Privacidade e Segurança*, role até o aviso sobre o
    OpenWeights e clique em *Abrir assim mesmo*.
  - **macOS 14 ou mais antigo**: clique com o botão direito no app → *Abrir*.
  - **Em qualquer versão**, isto resolve de uma vez pelo Terminal:
    `xattr -dr com.apple.quarantine /Applications/OpenWeights.app`

Na primeira execução o app **baixa o runtime do llama.cpp** que combina com a sua
placa (CUDA, Vulkan ou CPU) — algumas centenas de MB. É por isso que o instalador
é pequeno: nada de GPU vai junto no pacote.

> Prefere compilar você mesmo? A seção abaixo tem o passo a passo.

## Rodando o projeto (desenvolvimento)

### 1. Pré-requisitos

| Ferramenta | Versão | Para quê |
|---|---|---|
| [Node.js](https://nodejs.org/) | 22+ | frontend (React + Vite) |
| [Rust](https://rustup.rs/) | estável (1.85+) | núcleo do app (Tauri) |
| Ferramentas de build C++ | — | linker do Rust em cada SO (ver abaixo) |

#### Windows

```powershell
# 1. Node.js (se ainda não tiver)
winget install OpenJS.NodeJS.LTS

# 2. Rust — quando o instalador perguntar sobre o Visual Studio,
#    ACEITE a instalação automática dos "Visual Studio Build Tools"
#    (obrigatório: é ele que fornece o linker). Download de alguns GB.
winget install Rustlang.Rustup
```

> **Importante:** depois de instalar, **feche e abra um PowerShell novo** — o
> PATH só atualiza em sessões novas. Confirme com `cargo --version`.

Se o instalador do Rust não ofereceu os Build Tools, instale manualmente:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

O PowerShell costuma bloquear o `npm.ps1` ("execução de scripts foi
desabilitada"). Libere scripts locais só para o seu usuário (sem admin):

```powershell
Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser
```

*(Alternativa sem mudar a política: use `npm.cmd` no lugar de `npm`.)*

O WebView2 (motor da interface) já vem instalado no Windows 10/11.

#### macOS

```bash
xcode-select --install          # ferramentas de linha de comando (linker)
curl https://sh.rustup.rs -sSf | sh
```

#### Linux (para quem for contribuir)

```bash
curl https://sh.rustup.rs -sSf | sh
# Dependências do Tauri (Debian/Ubuntu):
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev build-essential \
  libayatana-appindicator3-dev librsvg2-dev
```

### 2. Instalar e rodar

```bash
git clone https://github.com/pedro-canedo/openweights.git
cd openweights
npm install                 # dependências do frontend
npm run tauri dev           # compila e abre o app
```

> ⏳ A **primeira** execução compila ~500 crates Rust e leva de 5 a 15
> minutos. As seguintes são incrementais (segundos).

Na primeira abertura, o app detecta seu hardware e oferece baixar o motor de
IA (build do llama.cpp adequado à sua GPU, ~100–600 MB) — isso acontece uma
única vez.

### 3. Comandos úteis

| Comando | O que faz |
|---|---|
| `npm run tauri dev` | roda o app em modo desenvolvimento (hot reload) |
| `npm run tauri build` | gera o instalador de produção (NSIS no Windows) |
| `npm run build` | checagem de tipos + build só do frontend |
| `npm run dev` | UI no navegador com dados simulados (sem Rust) |
| `cd src-tauri && cargo test --workspace` | testes do backend Rust |

### Estrutura

```
src/                  frontend React (telas, componentes, i18n pt-BR/en)
src-tauri/src/        app Tauri (comandos, estado, telemetria)
src-tauri/crates/     núcleo Rust, um crate por assunto:
                        hw, runtime, models, advisor      hardware e modelos
                        engine, store, types              llama-server, SQLite, contratos
                        providers, ninerouter, agenticow  fontes externas, roteador local,
                        gateway, nodejs                   harness gerenciado, entrada única, Node
                        proc, fetch                       supervisão de processos, HTTP
```

## Contribuir

Issues e pull requests são bem-vindos. Antes de abrir um PR, rode o que o CI roda:

```bash
npm run build                                   # tipos + build do frontend
cd src-tauri
cargo test --workspace                          # testes do backend Rust
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Convenções do projeto, em uma linha cada:

- **Comentários e mensagens de commit em português**, explicando o **porquê** — o
  que o código faz já está no código.
- **Nomes de teste em inglês, em forma de frase** (`a_cancelled_run_keeps_what_it_already_said`).
- **Toda mudança de comportamento vem com teste**; um teste que não falha sem a
  correção não prova nada.
- A interface é bilíngue: chaves novas entram em `src/i18n/pt-BR.json` **e** em
  `en.json`, sempre nas duas.
- A documentação também é bilíngue: uma página em `site/` ganha a contraparte em
  `site/pt/`, no mesmo commit.

O guia completo — incluindo como as notas de release são escritas uma vez só e
onde mora cada tipo de documentação — está no
[CONTRIBUTING.md](CONTRIBUTING.md). Relatos de segurança e as limitações
conhecidas por decisão estão no [SECURITY.md](SECURITY.md).

### Sobre suas chaves de API

As chaves que você cola no app (OpenRouter, Hugging Face) ficam em
texto puro no banco SQLite local, ao lado das demais configurações. Ainda não há
integração com o cofre de senhas do sistema — o mesmo já valia para todos os
segredos que o app guardava, então isto é uma limitação conhecida, não uma
novidade. O arquivo nunca sai da sua máquina.

## Créditos

O motor é o [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT), baixado na
primeira execução e usado em *Router mode*. Os modelos vêm do
[Hugging Face Hub](https://huggingface.co/). Nada é enviado para servidor nosso —
não existe servidor nosso.

O segundo motor, para modelos MoE grandes, é o
[Strata](https://github.com/Niko1221/Strata), de Niko1221 (MIT), baixado das
releases dele no GitHub quando você o usa pela primeira vez. Cada modelo tem a
licença dele.

Em placas NVIDIA, o app também baixa o **CUDA Runtime** redistribuído pela release
do llama.cpp, sujeito à [NVIDIA CUDA EULA](https://docs.nvidia.com/cuda/eula/).
Esse download acontece na sua máquina, direto do upstream: o instalador do
OpenWeights não distribui bibliotecas da NVIDIA.

## Licença

MIT — veja [LICENSE](LICENSE).
