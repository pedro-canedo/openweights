# Primeira execução

A primeira abertura faz três coisas que você nunca mais repete: olha a sua
máquina, prepara o motor que você escolher e te oferece um primeiro modelo.

## 1. Detecção de hardware

O OpenWeights lê CPU, RAM, GPU e VRAM. É sobre isso que toda recomendação
posterior é construída — quanto de um modelo cabe na placa, quantas camadas
mandar para a GPU, qual quantização recebe sinal verde.

Os números continuam visíveis na barra de status, embaixo: CPU, RAM, GPU, VRAM,
disco e rede, ao vivo, ao lado dos tokens/s do que estiver gerando.

## 2. O motor de IA

Primeiro a janela pergunta **qual motor**:

- **llama.cpp** roda modelos GGUF em qualquer máquina: na placa, na CPU ou nas
  duas. É o que o resto desta página descreve.
- **Strata** roda MoEs gigantes (Qwen4-35B-A3B, Inkling 2 Mini, Hy4-Flash)
  repartindo o modelo entre a placa, a RAM e o SSD. Precisa de placa NVIDIA,
  AMD, Intel Arc ou de um Mac com Apple Silicon; numa máquina sem uma delas a
  opção aparece desligada, com o motivo. Veja
  [modelos gigantes com o Strata](/pt/guia/strata).

A escolha vira o **motor padrão**, que fica no topo da barra lateral e nas
Configurações para trocar quando quiser. Ele decide por onde o app começa — o
catálogo que o Descobrir abre e quais modelos vêm primeiro no seletor do chat —,
mas não prende nada: a placa troca de motor sozinha pelo modelo da conversa.

Com o llama.cpp, o app baixa a build para o seu hardware — **algumas centenas
de MB**, uma vez só:

| Sua placa | O que é baixado |
|---|---|
| NVIDIA | Build CUDA (mais o runtime CUDA redistribuído pelo llama.cpp) |
| AMD, Intel, Apple e outras | Build Vulkan ou Metal |
| Sem GPU aproveitável | Build só de CPU |

É por isso que o instalador é pequeno: nenhuma pilha de GPU vai dentro do
pacote. O runtime CUDA vem direto da release do llama.cpp, na sua máquina,
sujeito à [EULA do CUDA da NVIDIA](https://docs.nvidia.com/cuda/eula/) — o
instalador do OpenWeights não redistribui bibliotecas da NVIDIA.

Esse motor é **do aplicativo**: fica numa pasta dele, isolado de qualquer
llama.cpp que você já tenha no sistema. Pouco depois de abrir, o app o verifica
sozinho — executa o binário e lê a build que ele reporta, o que separa "os
arquivos estão lá" de "o motor funciona". Se algo pede providência (build
antiga depois de uma atualização do OpenWeights, variante errada porque a placa
ou o driver mudaram, pacote incompleto), aparece um ponto no item
**Configurações** da barra lateral, e lá o card do motor diz o que fazer em uma
frase. Builds antigas que ficaram para trás aparecem com o tamanho e um botão
para devolver o espaço.

## 3. Seu primeiro modelo

Com o Strata, a janela sugere o tamanho que **o próprio Strata recomenda para
esta máquina** do Inkling 2 Mini e do Qwen4-35B-A3B. **Baixar e conversar**
começa o download e leva ao Descobrir, onde a barra anda; ao terminar, o chat
abre com o modelo.

Com o llama.cpp pronto, a janela de boas-vindas sugere **três modelos que cabem
neste computador**, cada um numa versão leve, de 4 a 5 bits por peso: baixa
rápido e roda onde a de qualidade máxima rodaria (inteira na GPU, se aquela cabe
lá). Numa máquina sem GPU aproveitável, a versão leve ainda responde mais
depressa, porque na CPU o tamanho é a velocidade. A de qualidade máxima que cabe
continua em **Descobrir**, com o selo *Recomendado*. **Baixar e conversar** baixa o escolhido e, quando o download
termina, abre o Chat com ele já selecionado. Fechar a janela não interrompe o
download: ele segue no painel de downloads.

Para escolher por conta própria, vá a **Descobrir**, busque um modelo (`qwen`,
`llama`, `gemma`…) e abra. A lista de quantizações é colorida para a *sua*
máquina:

- <span class="ow-verdict ow-verdict--gpu"></span> **verde** — roda inteiro na GPU;
- <span class="ow-verdict ow-verdict--split"></span> **amarelo** — divide entre GPU e CPU, mais devagar;
- <span class="ow-verdict ow-verdict--cpu"></span> **cinza** — só CPU.

Escolha uma, baixe, e ela aparece em **Meus Modelos**. Downloads interrompidos
podem ser retomados, mesmo depois de reiniciar o computador.

::: tip Modelos com licença
Alguns repositórios exigem aceitar uma licença no Hugging Face. O aceite fica
gravado na **sua conta**, não na máquina — o app precisa saber quem é você.

Em **Configurações**, clique em **Entrar com o Hugging Face**: o navegador
abre na página de autorização, você confirma, e a conta fica conectada. Não há
token a criar nem a colar, e o app renova a sessão sozinho enquanto baixa.

Feito isso, clique em **Aceitar a licença no Hugging Face** no aviso do
modelo. Enquanto a aba estiver aberta, o app pergunta ao Hub a cada poucos
segundos se o portão abriu — assim que você aceita, o aviso some e o download
que estava esperando começa sozinho.

Quem preferir continuar colando um token pode fazê-lo em **Ou usar um token
manualmente**. Nesse caminho vale a atenção de sempre: um token *fine-grained*
precisa da permissão "Read access to contents of all public gated repos", ou o
download falha mesmo com a licença aceita — e **Configurações** avisa quando é
esse o caso.
:::

## Ajuste para esta máquina

Com o modelo baixado, o OpenWeights pode perguntar ao próprio llama.cpp quanta
memória cada configuração custa **na sua placa**, recomendar uma com os números
por trás, aplicar e desfazer sozinho se o modelo não carregar.

Se você quiser, ele então mede os tokens/s reais e troca a estimativa pelo que a
sua máquina realmente entregou. Uma estimativa que você pode conferir vale mais
que uma promessa que você não pode.

## A barra de status

A faixa de baixo não é enfeite. Ela informa, ao vivo: CPU, RAM, GPU e VRAM; o
**consumo da placa contra o limite dela**; disco e rede; **qual modelo está
carregado** (com um ponto pulsando enquanto ele gera); **quanto da janela de
contexto está em uso**; e os **tokens por segundo** do momento.

Esse último número vem do servidor, não do chat — então ele conta o agente de
código e qualquer app externo apontado para a sua API, não só o que você digita
aqui.

Clicar no nome do modelo lista todos os que o Servidor Local sabe servir, com
os que estão na memória; **Carregar** e **Descarregar** ficam ali mesmo, sem
sair da tela em que você está. O ícone de gráfico, no canto direito, abre o
monitor de hardware: os últimos 15 minutos de CPU, GPU, VRAM, energia e
temperatura da GPU (quando o driver informa) e tokens por segundo. Fixado, ele
fica aberto enquanto você trabalha, mesmo trocando de tela.

## Simples e Avançado

Uma instalação nova abre no modo **Simples**. A barra lateral mostra o que você
precisa para conversar com os seus modelos, em dois grupos: **Começar** (Chat,
Descobrir, Meus Modelos) e **Agentes** (AgenticOw, OwCLI). O Servidor Local, as
fontes de modelo e o Treinar saem da frente, e o chat fica sem os ajustes finos,
como o esforço de raciocínio.

Nada deixa de funcionar no Simples. Um botão que leva a uma dessas telas
continua abrindo, e a barra mostra a tela enquanto você está nela. Para ver
tudo, troque para **Avançado** em **Configurações → Preferências → Modo**. Se
você já usava o OpenWeights antes deste modo existir (o motor instalado ou um
modelo na biblioteca), o app abre no Avançado e nada muda de lugar.

## Paleta de comandos e atalhos

**Ctrl+K** abre a paleta de comandos: digite algumas letras do que você quer
(uma tela, uma aba como *Servidor Local › Desempenho*, *Nova conversa*,
*Iniciar o Servidor Local*, trocar de modo ou de tema) e aperte **Enter**. É
também o que mantém a um atalho de distância tudo o que o modo Simples esconde.

Alguns atalhos valem em qualquer lugar: **Ctrl+N** começa uma conversa,
**Ctrl+,** abre Configurações e **Ctrl+1…9** vão às telas na ordem da barra
lateral. **?** mostra a lista completa. Com o foco num terminal do OwCLI, o
teclado é do programa que roda nele (no shell, Ctrl+K apaga até o fim da linha),
e a paleta abre com **Ctrl+Shift+K**.

## Para onde ir agora

- [Modelos e quantização](/pt/guia/modelos) — como ler as cores.
- [Chat](/pt/guia/chat) — a tela de conversa, parâmetros e anexos.
- [Desempenho no chat](/pt/guia/desempenho) — por que a resposta demorou.
- [O agente de código](/pt/guia/harness) — quando você quer trabalho feito,
  não só resposta.
