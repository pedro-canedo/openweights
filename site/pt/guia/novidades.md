# Novidades

## 0.30.1

**"Baixar e conversar" do Strata abre o plano à vista.** Em famílias com muitos
tamanhos, como o Qwen4-35B-A3B, o quadro "Antes de baixar" abria no fim da
tabela, fora da tela, e o clique parecia não fazer nada. Agora ele abre logo
abaixo do tamanho escolhido, com o foco no **Baixar**.

## 0.30.0

**Modelos gigantes no seu PC, com o Strata.** O llama.cpp roda um modelo
quando ele cabe na placa, ou na placa mais a RAM. O
[Strata](https://github.com/Niko1221/Strata) reparte o modelo também pelo SSD
e mantém perto da placa os especialistas que ele mais usa — e é assim que
MoEs como o Qwen3.8-Flash-Next, o Qwen4-35B-A3B e o Inkling 2 Mini respondem
numa máquina comum. Ele entra como um segundo motor, sem terminal: as
boas-vindas perguntam qual motor você quer, e um seletor no topo da barra
lateral troca o motor padrão quando quiser. Em **Descobrir → Strata ·
gigantes**, cada tamanho diz se cabe nesta máquina e qual o próprio Strata
recomenda, **Baixar e conversar** prepara tudo, e escolher o modelo no chat
troca de motor sozinho, porque o Strata quer a placa inteira. Fica
isolado na pasta do app, se atualiza a partir de um feed assinado que o app
confere, e um teste roda duas vezes por semana contra a versão mais nova para
a atualização automática não pegar ninguém de surpresa. Veja
[modelos gigantes com o Strata](/pt/guia/strata).

**Um motor atual.** O llama.cpp do app pula da b10441, de agosto, para a b12977
(v1.1.1): cerca de 2.500 builds de correções e suporte aos modelos que saíram
desde então, como o Qwen4 e o Inkling 2, que o primeiro uso agora sugere. O
pacote CUDA 13 do Windows passa a ser o 13.5 e continua rodando com driver 580
ou mais novo. O aviso de motor novo tinha parado de funcionar sem dizer nada —
a "última release" do llama.cpp virou uma tag semver sem número de build — e
volta a ler as builds recentes. O fork da PrismML, dos modelos Bonsai
ternários, vai para a `prism-b12303`, e arquivos MXFP4, NVFP4, FP8 e TQ1_0/TQ2_0
são reconhecidos com os bits por peso certos. Veja [modelos](/pt/guia/modelos).

**OwCLI na base do Codex 0.174.** O agente alcança dois meses e meio de
correções do upstream. Tudo de novo que fala com a OpenAI ou com nuvens de
terceiros vem desligado, então nada sai da sua máquina, e as ferramentas MCP
continuam chegando ao modelo local: o upstream passou a mandá-las num formato
que o llama.cpp descarta calado, e o OwCLI segue traduzindo. Veja o
[OwCLI](/pt/guia/owcli). A aba nova do agente também para de morrer com "local
database appears to be damaged" — os bancos estavam bons, só eram abertos por
dois processos ao mesmo tempo —, e se um banco um dia estiver danificado de
verdade, o app o guarda à parte e reabre a aba sozinho.

**Por baixo.** Tauri 2.13 e Vite 8; a referência da API passa a cobrir
`/v1/responses` e `/v1/messages`, e um nível de raciocínio que o modelo não
aceita volta HTTP 400 com os aceitos. Veja a
[referência da API](/pt/integracoes/referencia-api).

## 0.28.0

**O OwCLI ganha projetos, e a conversa nova não abre mais na sua pasta
pessoal.** Sem pasta escolhida, o agente abria na pasta pessoal, e com o
sandbox recomendado podia escrever em qualquer lugar dela. Agora cada conversa
sem projeto ganha uma pasta só dela em `~/OwCLI`, e um **projeto** — um nome e
uma pasta, nova ou um repositório que já existe — junta as conversas feitas
nele, como no claude.ai. Conversas também podem ser **excluídas**, com
**Desfazer** por 8 segundos; a pasta avulsa vazia vai junto, e se houver
arquivos nela o app pergunta antes. Veja o [OwCLI](/pt/guia/owcli).

**Desativar P2 em CUDA.** Com CUDA rodando, o driver NVIDIA deixa a memória
abaixo do clock de fábrica, e gerar tokens depende dessa banda. Uma opção nova
no card Energia da GPU grava no driver um perfil só para o `llama-server` e o
`llama-bench` que devolve a VRAM ao clock de fábrica — uns 2–3% de tokens por
segundo numa RTX 3090. Desmarcar apaga o perfil. Só no Windows; veja
[API local](/pt/integracoes/api-local).

## 0.27.2

**O OwCLI não fica mais preso em "high demand" depois de uma chamada de
ferramenta cortada.** Numa tarefa grande, o modelo podia parar no meio dos
argumentos de uma chamada; o motor a entrega como completa, o agente a guarda e
todo pedido seguinte falhava com HTTP 500 — até o "continue". O app agora troca,
no histórico, a chamada cortada por um aviso que guarda o começo dela: o modelo
vê que a chamada não rodou e refaz em partes menores. Veja
[solução de problemas](/pt/guia/solucao-de-problemas).

## 0.27.1

**O OwCLI mostra o modelo pensando.** Modelos locais pensam antes de responder,
às vezes por minutos, e a tela do agente só dizia "Working". As sessões abertas
pelo app agora mostram o raciocínio do modelo à medida que ele o escreve, para
você acompanhar o que ele está pesando em vez de esperar no escuro. Veja o
[OwCLI](/pt/guia/owcli).

## 0.27.0

**Dá para ver o que está rodando, os erros dizem o que fazer, e o número de
conversas de cada modelo finalmente vale.** `Ctrl+Shift+L` abre um painel de logs
com tudo que roda por baixo do app — o servidor, o decisor, o 9router, o gateway
do OwCLI e o próprio OpenWeights — com filtros, pausa, copiar e salvar; o que o
servidor disse enquanto subia continua lá quando você abre depois. Em Servidor
Local › Desempenho, a prévia do comando mostra se o que está rodando é o que está
configurado, copia como comando de shell com a chave da API mascarada e fica ao
lado da recomendação ("Ajustar para esta máquina") e dos números de concorrência,
agora todos num lugar só. No caminho corrigimos um defeito real: o `--parallel`
global ia na linha de comando, que vence a seção do próprio modelo no Router, e o
número escolhido por modelo era ignorado em silêncio; agora ele é o padrão no INI
e o número do modelo vale.

Os erros viram um cartão que diz o que houve e traz o botão que resolve (instalar
o motor, abrir as Fontes, começar uma conversa nova, tentar de novo), com o texto
original recolhido e copiável. Apagar uma mensagem dá cinco segundos para
desfazer; cancelar um download ou excluir um modelo diz antes quantos gigabytes
estão em jogo; o AgenticOw só baixa depois do seu clique, com o tamanho na frente.
Configurações ganha um backup da configuração (JSON, sem as chaves a menos que
você marque), Meus Modelos uma tabela ordenável com exclusão em lote, o modo
Avançado do chat `min_p`, penalidades, semente, sequências de parada, resposta em
JSON e **Copiar requisição** (cURL, Python, JavaScript), e os termos técnicos
ganham um **?** que os explica. O comando `owcli` pode agora ir para o PATH de
qualquer terminal (opt-in). Veja [Servidor Local](/pt/integracoes/api-local),
[Chat](/pt/guia/chat), [modelos](/pt/guia/modelos) e [OwCLI](/pt/guia/owcli).

## 0.26.1

**O agente OwCLI passa a responder com o Ternary Bonsai 2 e o Qwen3.8.** Com
esses modelos ele mostrava "We're currently experiencing high demand" a cada
mensagem, mesmo com o modelo funcionando no chat: o modelo aceita uma única
mensagem de sistema, e o agente manda várias, então o motor recusava o pedido.
O app agora as reúne antes de o pedido chegar ao motor. Os modelos do 9router
também deixam de dar "401 Missing API key" logo depois de o 9router subir: o app
espera a chave aparecer e refaz a lista sozinho. Veja
[solução de problemas](/pt/guia/solucao-de-problemas).

## 0.26.0

**O agente OwCLI chega ao app, e o Descobrir passa a dizer o que acontece com
cada download.** Na tela OwCLI, toda sessão nova oferece duas saídas: um
terminal comum ou o agente OwCLI, o nosso fork do Codex CLI da OpenAI, que lê,
escreve e roda código na pasta que você escolher pensando só com os modelos do
app. Na primeira vez, o agente se instala: o app mostra o tamanho antes de
baixar, confere o pacote e testa o agente na sua máquina. Ele não fala com a
OpenAI nem com o GitHub. No Descobrir, o botão de cada arquivo acompanha o
download de verdade, a versão recomendada vem no topo com o tamanho no botão, o
espaço em disco é conferido antes, e quando o modelo fica pronto um aviso leva
direto à conversa. Veja [o OwCLI](/pt/guia/owcli) e [os modelos](/pt/guia/modelos).

## 0.25.1

**No Linux, a janela do app deixa de apagar quando aparece um emoji.** O
navegador que vai dentro do AppImage foi compilado contra uma versão do
FreeType, a biblioteca que desenha as fontes, e usa a do sistema. Em sistemas
com FreeType mais novo e o emoji colorido no formato COLRv1, como o Fedora 44,
ele lia no lugar errado as cores dos emojis com gradiente e caía — bastava o
modelo terminar a resposta com um rosto sorrindo. Agora o app esconde essas
fontes da própria interface quando as versões não batem, e os emojis aparecem
em preto e branco. O primeiro modelo sugerido também ficou mais leve de
baixar: numa máquina com placa de vídeo, vem numa versão de 4 a 5 bits por peso
em vez da de qualidade máxima. Veja [solução de problemas](/pt/guia/solucao-de-problemas).

## 0.25.0

**Terminais de verdade dentro do app, e um caminho mais curto para quem está
começando.** A tela OwCLI abre shells de verdade, lado a lado numa grade, que
continuam rodando quando você troca de tela e avisam quando precisam de você.
É também ali que o Claude Code, o Aider e o OpenCode passam a abrir: no Linux
e no macOS eles rodavam sem terminal nenhum, e uma interface de terminal sem
terminal não tem como funcionar. Para quem chega agora, o app começa no modo
Simples, com a barra lateral só com o que leva à primeira conversa, e o
primeiro uso vai até ela: sugere um modelo que cabe na máquina, baixa e abre o
Chat com ele. Quem já usava continua no Avançado, e nada fica fora de alcance:
a paleta de comandos (Ctrl+K) chega a qualquer tela ou ação. No Linux com
NVIDIA, o Bonsai 2 sai da CPU para a GPU, e todo modelo que cabe inteiro na
placa fica mais rápido, porque o app deixava a última camada de fora. Veja
[a primeira execução](/pt/guia/primeira-execucao) e [os terminais](/pt/guia/owcli).

## 0.24.2

**No Linux, o AgenticOw volta a abrir pastas — e o chat do Bonsai 2 no
esforço Alto volta a responder.** O AppImage leva as próprias bibliotecas
(uma glib mais antiga, o GTK, o Python) e as põe na frente das do sistema
para o app achar o que precisa. Tudo o que o app abria herdava isso: o
seletor de pasta do AgenticOw, o `python3` e o `curl` que o agente roda no
workspace e o navegador dos links morriam contra a biblioteca errada, e os
links nem chegavam a mostrar erro. Agora cada programa do sistema recebe o
ambiente do sistema, e o pacote fica só para o próprio app. No chat, o
Qwen3.8 e o Ternary Bonsai 2 só aceitam os próprios níveis de raciocínio e
recusavam o `high` que o Alto mandava; o app passa a traduzir o esforço para
o nível que o modelo declara no arquivo. Veja [o chat](/pt/guia/chat).

## 0.24.1

**O AgenticOw pensa só com os modelos do OpenWeights.** Abrir o AgenticOw sem
servidor local no ar e sem provedor configurado caía no onboarding do projeto
original, pedindo a chave de API da DeepSeek — um provedor que não tem nada a
ver com o app. Agora o AgenticOw não tem provedor próprio: o da DeepSeek e a
busca na web dela ficam fora do build, e o cérebro dele vem sempre das fontes
que você configura no OpenWeights. Quando ainda não há modelo, a tela mostra o
Servidor Local, o OpenRouter e o 9router com o que cada um tem e o próximo
passo, subindo o Servidor Local ali mesmo quando a biblioteca já tem um modelo.
Veja [o agente de código](/pt/guia/harness).

## 0.24.0

**O agente de código agora é o AgenticOw, e ele se atualiza com o app.** Até
esta versão o app instalava o DeepSeek Harness pelo npm, numa versão fixada em
cada release — e não conseguia sair dela. As versões mais novas caem ao subir
no modo que o app usa e passaram a exigir um cookie de login que o painel
embutido nunca recebia, então o app ficava numa versão antiga enquanto o
projeto andava. O AgenticOw é o nosso fork do DeepSeek Harness (MIT), mantido
do jeito que o Cursor mantém o VS Code: o núcleo do original, a nossa camada
por cima, sincronização periódica. O runtime dele é compilado na nossa própria
CI, então um AgenticOw novo vem dentro de um OpenWeights novo e chega pela
mesma atualização.

A primeira abertura deixa de gastar de dez a trinta minutos resolvendo pacotes
npm. Ela baixa um pacote pré-compilado para o seu sistema, confere contra o
sha256 e o tamanho gravados no app e sobe; dali em diante, abre em segundos. A
interface mora dentro da janela principal em vez de um painel separado, então
ir ao Chat e voltar nunca recarrega a sessão, e ela fala português além de
inglês, acompanhando o idioma do app.

Os modelos que ele enxerga ficam em dia enquanto ele roda: subir o motor,
baixar ou apagar um modelo, ligar o Jev, trocar a chave ou os favoritos do
OpenRouter e subir o 9router atualizam o seletor de modelos sem reiniciar. As
chaves de API passam a ficar só na memória do processo. A telemetria e o envio
de feedback do projeto original estão desligados. As sessões e configurações
do DeepSeek Harness são copiadas na primeira abertura, e a pasta original fica
intacta. Veja [o agente de código](/pt/guia/harness).

## 0.23.1

**O Linux ganha motor e GPU.** Até aqui o app no Linux pedia o pacote do
llama.cpp feito para o Windows, e a preparação parava em "llama-server não
encontrado dentro de …-bin-win-cpu-x64.zip". Agora ele baixa o pacote do
Linux: Vulkan quando há placa de vídeo, CPU quando não há. A versão do
llama.cpp que o app usa não publica CUDA para Linux, então as placas NVIDIA
também rodam pelo Vulkan, que o driver proprietário já instala.

A detecção de GPU, que só existia no Windows, passa a funcionar no Linux: a
NVIDIA é lida pelo driver (NVML), com os mesmos números do Windows, e AMD e
Intel pelo que o kernel informa. Por isso a tela de boas-vindas deixa de dizer
"Sem GPU dedicada" numa máquina com placa, o monitor de hardware mostra uso,
VRAM, temperatura e consumo, e o limite de energia das placas NVIDIA aparece
também no Linux — aplicar um novo pede a senha do sistema.

O instalador de uma linha passa a deixar o atalho do AppImage com o ícone do
app, e a janela aberta fica associada a ele no dock, em vez da engrenagem
genérica. Quem já instalou pode rodar o instalador de novo.

## 0.23.0

**As decisões rodam na sua GPU.** A camada de decisão do Jev deixa de depender
da API do OpenRouter: um **decisor local** — um segundo `llama-server`
compilado do fork parallel-decision do llama.cpp, com um modelo pequeno só para
decidir (Qwen2.5-1.5B-Instruct por padrão) — responde quanto raciocínio cada
mensagem pede em milissegundos, sem a mensagem sair da máquina. Instale com um
clique na nova aba **Decisões** de Fontes de modelo; o motor e o modelo aparecem
no painel de downloads, e o decisor sobe e para junto do servidor local. O Jev
no OpenRouter vira a reserva, usada só quando o decisor local não está
instalado, ainda está carregando ou falha — e dá para desligar a reserva para
manter as decisões estritamente locais. Os detalhes da execução no chat e o
cabeçalho `x-openweights-jev` passam a dizer qual decisor respondeu.

A técnica é a que dá nome ao decisor: em vez de escrever o JSON token a token, o
servidor pontua só o primeiro token de cada valor permitido de cada campo, em
paralelo, a partir de um prefixo em cache. A resposta nunca sai do esquema. O
proxy local em `127.0.0.1:11712` também repassa `POST /v1/decision`, então
agentes de código, o gateway e o decision playground podem fazer as próprias
perguntas estruturadas. Ver
[Fontes externas de modelo](/pt/integracoes/provedores#decisoes-o-reflexo-na-frente-dos-seus-modelos).

O decisor ocupa cerca de 2,6 GB de VRAM enquanto roda, então liga sozinho só em
GPUs com 12 GB ou mais; abaixo disso o cartão mostra o custo e deixa você ligar
à mão. Por enquanto, Windows e Linux com GPU NVIDIA em CUDA 13.

## 0.22.3

A janela do painel do agente de código passa a abrir o endereço que o harness
imprime ao subir, em vez de remontar um a partir do número da porta, e a
verificação de prontidão consulta esse mesmo endereço. As versões mais novas do
harness anunciam um endereço com credencial de sessão e recusam a página sem
ela, então é isto que mantém o painel abrindo. A versão do harness que o app
instala continua a mesma: a publicada depois dela não conclui a inicialização
nos nossos testes.

## 0.22.2

Otimizar ou ajustar um modelo Bonsai não termina mais em "a comparação não foi
concluída". Toda medição roda um binário do llama.cpp contra o arquivo do
modelo, e o app pegava sempre o oficial, que não abre esses arquivos. Agora
cada medição usa o motor que consegue abrir: o da PrismML num Bonsai, o oficial
no resto. O braço do MoE-cache é pulado em modelos Bonsai, porque é outro fork.

## 0.22.1

Instalar o motor da PrismML no Windows falhava com "Acesso negado": o app
executava o `llama-server --version` recém-extraído e movia a pasta logo em
seguida, enquanto o Windows ainda segurava o executável. A pasta agora é movida
primeiro e conferida no lugar, e a movida repete quando o antivírus ainda está
escaneando arquivos novos.

## 0.22.0

**Modelos Bonsai rodam.** Os arquivos Ternary Bonsai 2 da PrismML (`PTQ1_0`,
`PQ2_0`) usam tipos de tensor que o llama.cpp padrão recusa, e até agora
acabavam num HTTP 500. O app passa a ler os tipos de tensor do cabeçalho do
arquivo, sabe quais arquivos precisam do fork da PrismML do llama.cpp e
**instala esse motor junto com o download** — um clique, as duas barras no
painel de downloads. Escolher um Bonsai reinicia o servidor local no motor da
PrismML; escolher qualquer outro modelo o reinicia na build oficial. A faixa do
Servidor Local diz qual está no ar. Um Bonsai sem o motor mostra um botão
**Instalar motor PrismML** no chat e na biblioteca em vez de um erro. Veja
[modelos](/pt/guia/modelos#modelos-bonsai-e-o-motor-da-prismml).

Apagar um modelo com o servidor no ar não deixa mais uma entrada fantasma que
o chat ainda podia escolher (e que respondia HTTP 500): o modelo é
descarregado na hora e o servidor reinicia quando está ocioso.

## 0.21.0

O **Jev** entra em **Fontes → OpenRouter** como camada de decisão para os
modelos locais. Um modelo de decisão da TypeSafe, alcançado pela chave do
OpenRouter, olha cada mensagem e decide se o modelo local deve pensar e quanto —
nenhum, médio ou alto — em vez do esforço fixo da conversa. Mensagens simples
respondem mais rápido; as difíceis mantêm o orçamento inteiro. Os detalhes da
execução da resposta mostram o que foi decidido.

A mesma decisão chega aos agentes de código: com o interruptor ligado, um proxy
local pequeno na porta 11712 fica na frente do motor, e o DeepSeek Harness e os
outros agentes que o app abre passam a apontar para ele. Streaming e todas as
outras requisições atravessam intocados; sempre que o Jev não consegue decidir,
a requisição vai como o agente mandou. Vem desligado, e o cartão diz o que sai
da sua máquina quando está ligado. Veja
[fontes externas de modelo](/pt/integracoes/provedores#jev-camada-de-decisao).

## 0.20.5

O 9router pode ser atualizado diretamente em **Fontes → 9router**. A tela
verifica a versão disponível no npm, mostra a versão instalada e oferece
**Atualizar** quando há uma versão mais recente. Contas e configurações são
preservadas; se estiver ligado, o serviço reinicia depois da troca e pode
interromper solicitações em andamento.

O pacote novo é preparado antes de substituir a instalação. Falhas no download
ou na preparação mantêm o pacote anterior, e o progresso do npm aparece na tela.
A aba **Máquina local (llama.cpp)** reúne os controles do motor, incluindo sua
verificação e atualização. O OpenRouter recebe atualizações como serviço online.

## 0.20.4

A tela inicial do Studio agora apresenta projetos em cartões e um histórico
que distingue preparação, treinamento e comparação. Busque por nome, modelo
ou etapa e filtre os modelos prontos para abri-los diretamente no chat.
Datas e identificadores ajudam a diferenciar execuções do mesmo documento.

A seção de gerenciamento e importação do MVP saiu da tela. A navegação salva
seu projeto antes de iniciar outro, e o layout funciona em janelas estreitas
nos temas claro e escuro. Veja o [guia do Studio](/pt/guia/studio).

## 0.20.3

O Studio de treinamento agora tem projetos persistentes: fontes, datasets
preparados, execuções e linhagem do modelo ficam juntos. O seletor de bases
inclui Qwen3 0.6B e Qwen3 1.7B, mostra os recursos estimados e valida importações
de repositórios Hugging Face ou pastas safetensors locais. Receitas rápida e
recomendada, painel Avançado, pré-validação e comparação entre base e modelo
treinado deixam o caminho de um documento até o chat mais fácil de conferir.

O desktop empacotado também inicia o backend Python e a interface do Studio pelo
runtime privado incluído pelo Tauri. O [guia do Studio](/pt/guia/studio) explica
o novo fluxo de projetos e modelos.

## 0.20.2

Corrige a falha real no download do Studio no Windows: o modo de abertura do
arquivo impedia ajustar seu tamanho antes de receber dados. A versão 0.20.1
não resolvia esse erro. Atualize e tente instalar novamente; downloads existentes
podem continuar sem apagar seus dados.

## 0.20.1

O instalador do Studio de treinamento agora trata corretamente um marcador de
runtime já existente no Windows, evitando **Acesso negado (os error 5)**. Ele
tenta novamente em bloqueios breves do antivírus e orienta a recuperação. O
[guia do Studio](/pt/guia/studio) cobre preparação, OCR, retomada, recursos e
solução de problemas.

## 0.20.0 — Studio pelo atualizador

A versão 0.20.0 remove o sufixo de pré-release do desktop e oferece novos
instaladores e artefatos de atualização assinados. Inclui o Studio e o OCR local
descritos abaixo, com os mesmos pacotes de runtime já verificados.

## 0.20.0-rc.1 — Studio opcional de treinamento local

A release candidata adiciona **Treinar**, com runtime privado para Windows,
preparação automática, OCR local opcional e exportação Q4_K_M para a biblioteca.
A receita inicial usa Qwen3-0.6B e foi exercitada numa RTX 3090. Um treino curto
é um experimento, sem garantia de respostas corretas. A candidata fica separada
do updater estável; o treino inicialmente atende Windows com NVIDIA.

## 0.19.3 — um espaço de trabalho mais claro

Configurações, Fontes, DeepSeek Harness e Meus Modelos agora compartilham uma
hierarquia visual mais clara. Os cabeçalhos explicam a finalidade da tela, a
ação principal aparece no lugar esperado e os detalhes técnicos continuam
disponíveis sem disputar atenção com a próxima decisão.

Meus Modelos ganhou busca, totais da biblioteca e mais espaço para os nomes.
Os cartões de fontes explicam para que servem llama.cpp local, 9router e
OpenRouter e abrem os controles certos. O tema claro, telas estreitas, foco de
teclado e as traduções foram revisados juntos.

Esta página conta o que mudou no app que você baixaria hoje, e por quê. O
histórico completo de todas as versões está no
[changelog](/pt/guia/changelog); os instaladores ficam no
[GitHub](https://github.com/pedro-canedo/openweights/releases).

## 0.19.2 — o que a escolha nova levou junto

Deixar você escolher qual configuração medida usar exigiu afrouxar as guardas
em torno de aplicar uma delas. Uma dessas guardas fazia dois trabalhos, e só um
deles atrapalhava.

A verificação antiga só deixava aplicar se o perfil em uso fosse exatamente o
de antes da medição. Isso impedia trocar entre as opções medidas — que é o
sentido da tela nova —, então ela saiu. Mas ela também impedia aplicar por cima
de um ajuste feito à mão *depois* de medir, e essa metade ficou sem substituto:
bastava mexer numa flag, clicar em "usar configuração", e o ajuste sumia sem
uma palavra. Os dois casos agora são distinguidos, e um perfil editado à mão é
avisado antes do clique, em vez de recusado depois dele.

Mais duas coisas saíram da mesma revisão. Um perfil que não diz nada sobre qual
motor usar estava sendo lido como "use o oficial" — e o assistente de ajuste
nunca preenche esse campo, então aceitar uma recomendação de flags devolvia ao
motor oficial, caladamente, quem estava no opcional. E uma falha ao reverter o
motor podia abortar antes de o perfil ser restaurado, deixando a configuração
nova gravada com o motor parado.

Os três passavam na suíte de testes, no lint e no formatador. Nenhum era
visível sem ler o que a mudança tirou junto com o que ela queria tirar.

## 0.19.1 — a medição estava cronometrando a própria repetição

O mesmo modelo, o mesmo perfil e a mesma máquina apareciam com 129 tok/s na
tela de otimização, 28 no histórico de desempenho e 31 numa conversa de
verdade. Quem estava errado era a otimização.

O prompt longo dela era o curto repetido trinta e duas vezes. Parecia
inofensivo e não era: num perfil com especulação por n-grama, o rascunho
encontra a continuação *dentro do próprio prompt*, a aceitação vai ao teto, e
tokens-gerados-sobre-tempo-de-geração deixa de descrever o modelo e passa a
descrever o quanto o texto de teste se repete. A aritmética bate com o sintoma
exatamente — um rascunho de até 4 tokens, e 32 × 4 = 128.

O histórico de desempenho nunca caiu nessa, porque o `llama-bench` não usa
especulação nenhuma; o chat também não, porque lê texto real. Foi por isso que
esses dois concordavam em torno de 30 e só a otimização destoava.

O prompt longo agora traz quatro formas de função e quatro enunciados
diferentes. Variar só o identificador não bastaria: um mesmo corpo com nomes
diferentes ainda repete `for value in values { if *value > limit {` em todos os
blocos, e uma sequência dessas é justamente o que um n-grama copia.

## 0.19.0 — escolha a configuração que você mediu

- **Escolha qualquer opção concluída na otimização.** Cada configuração tem
  geração, leitura do prompt e tempo total visíveis. A recomendação continua
  considerando tempo total e estabilidade, mas agora você pode selecionar uma
  alternativa com geração mais rápida e clicar em **Usar configuração**, mesmo
  sem um vencedor recomendado. A medição preserva o perfil atual até esse clique.
- **O histórico funciona com o servidor ligado e ocioso.** Perfis completos
  salvos têm uma ação explícita para aplicar e carregar o modelo. Medições
  antigas sem perfil completo são identificadas; o limite de energia mostrado
  pertence à medição e não é alterado ao reaplicar o perfil.
- **A aba de desempenho foi reorganizada.** Cards com ícones, métricas
  separadas, indicação da configuração em uso e layout responsivo destacam
  otimização e histórico. Ajustes manuais e presets ficam em uma seção expansível.
- **Aplicar mantém os controles sincronizados.** O editor e o histórico são
  atualizados após uma aplicação bem-sucedida. A escolha usa o motor associado
  ao perfil; atividade em andamento impede a aplicação, e falhas de carga
  acionam a recuperação da configuração anterior.

As velocidades exibidas são resultados do teste realizado, não uma promessa
para todas as conversas. Esta versão não altera automaticamente a configuração
ao terminar a otimização: você escolhe a opção e confirma em **Usar configuração**.

## 0.18.4 — o download estava travando a máquina inteira

O download em paralelo, que chegou na 0.18.2, deixou as transferências muito
mais rápidas e passou a travar tudo: o app parava de responder, o botão de
pausa não fazia nada, e as outras aplicações travavam junto. O Gerenciador de
Tarefas mostrava o defeito inteiro numa linha — **85 MB/s de disco com 0 Mbps
de rede**. O app escrevia 85 megabytes por segundo sem baixar nada.

No NTFS, definir o tamanho de um arquivo move o fim dele, mas não o *valid data
length*. Escrever depois no meio faz o sistema zerar fisicamente tudo que vem
antes, para o arquivo novo não expor o que havia naqueles setores. Enquanto o
download era sequencial isso nunca aparecia: o arquivo crescia byte a byte e o
valid data length ia junto. Pré-alocar e então escrever de oito conexões ao
mesmo tempo inverteu o jogo — cada conexão começa longe do início, e cada uma
dispara um zeramento de vários gigabytes. O disco é do sistema inteiro, então o
sistema inteiro esperou.

Marcar o arquivo como esparso diz ao NTFS que as regiões intocadas são buracos,
e buraco não precisa ser zerado. Medido aqui num arquivo de 16 GiB, escrevendo
1 MiB na marca de 14 GB: 9,54 s antes, 0,51 ms depois.

A barra de status também parou de quebrar. Os nomes escritos custavam mais
largura que os números que apresentavam, então em telas menores "26 GB / 64 GB"
se partia em duas linhas e a barra crescia. Agora cada medidor traz um
pictograma e guarda o nome para quando o ponteiro passar.

Duas coisas menores na mesma versão. A tabela do histórico de desempenho
sempre filtrou por modelo, mas nunca disse qual — e um número de geração não
significa nada sem o modelo que o produziu, que foi como 32 tokens/s numa
tabela e 143 em outra tela puderam parecer uma contradição. Cada linha também
virou um botão que volta àquela configuração, para quando uma mudança sai pior.
E uma otimização que termina sem vencedor deixa de oferecer "restaurar": nada
foi aplicado, então não há o que desfazer.

## 0.18.3 — um catálogo público escondido atrás de uma sessão vencida

O login do Hugging Face dura algumas horas. O **Descobrir**, o README do modelo
e a lista de quantizações pegavam cada um o cliente montado quando a janela
abriu, com token e tudo, e nunca o renovavam. Vencido esse token, o Hub
respondia 401 e a tela inteira desabava em "Algo deu errado" — sendo que o
catálogo de modelos é público e não precisa de token nenhum. Renovar a sessão
antes de perguntar resolve; além disso, a busca agora repete sem token quando
ele é recusado, para que uma sessão revogada também não esconda uma lista
pública.

O cartão de erro era parte do problema. Ele dizia "Algo deu errado" e jogava o
motivo no console do navegador, onde ninguém olha. Agora traz um "detalhes
técnicos" com a mensagem real — que foi justamente como este defeito apareceu,
lendo um 401 que o app vinha engolindo.

## 0.18.2 — um modelo que sempre esteve lá, e um download que usa a linha

Repositórios grandes do Hugging Face guardam cada quantização na sua pasta —
`UD-Q2_K_XL/`, `UD-Q4_K_XL/`. O download preservava esse caminho; a varredura
da biblioteca parava um nível antes, em `<autor>/<repo>`. Então um modelo de
73 GB podia terminar de baixar, ficar no disco com cada shard no tamanho exato
que o Hub publica, e nunca aparecer em **Meus Modelos**. Nada avisava que ele
estava lá. Excluir e baixar de novo daria no mesmo silêncio. A varredura agora
entra nessas pastas, e o que já está no disco aparece na próxima abertura sem
baixar nada de novo.

O download também deixou de usar um cano só. Uma transferência de 73 GB
andava a 8 MB/s numa linha de 206 Mbps, e não era limite do Hugging Face: a
CDN entrega 20 MB/s quando se pede em paralelo. Uma conexão TCP carrega no
máximo `janela ÷ tempo de ida e volta`, e a ida e volta até a CDN de LFS é de
146 ms. O app abria uma conexão por arquivo, e baixava os arquivos em fila.

Agora os shards de um modelo baixam juntos, e cada arquivo grande é dividido
em faixas com uma conexão para cada. Essa última parte veio com uma armadilha
que vale conhecer: a CDN fala HTTP/2, e sobre HTTP/2 um cliente HTTP multiplexa
as requisições concorrentes ao mesmo host numa *única* conexão TCP — então as
oito faixas voltavam a dividir a janela de uma só, e o paralelismo era enfeite.
Exigir HTTP/1.1 na transferência dos bytes foi o que tornou tudo real.

Medido de ponta a ponta contra o Hub, o mesmo arquivo de 742 MiB saiu de 41,9 s
para 21,9 s, com pico de 51,5 MB/s, e o SHA256 do arquivo remontado bateu
exatamente com o publicado. Arquivos abaixo de 16 MB continuam com uma conexão
só, porque um arquivo pequeno acaba antes de a conexão nova parar de
acelerar.

No Windows, o atalho na Área de Trabalho voltou. Ele nascia só na instalação
nova: a rotina de atalho do instalador do Tauri desiste quando está rodando
como atualização, e o updater do app sempre a roda assim. Então quem instalou
uma vez e desde então só atualiza nunca ganhou um atalho, por mais versões que
passassem — o app estava lá, e achá-lo era procurar no menu Iniciar. A regra em
si está certa, porque um atalho apagado de propósito não deve voltar pelas
costas de quem apagou; ela só não distinguia "apaguei" de "nunca tive". Agora
uma marca no registro separa os dois casos.

## 0.18.0 — um botão só decide o motor, as threads e o cache de especialistas

Ajustar um modelo com especialistas exigia saber que existe um fork do
llama.cpp com cache de especialistas na GPU, compilá-lo, descobrir quantos
slots cabem na placa e comparar à mão contra o motor oficial. Quase ninguém faz
isso — e quem faz, faz uma vez e nunca refaz quando troca de modelo.

**Otimizar para meu computador** faz o ciclo inteiro. Baixa o motor opcional
numa revisão fixada, confere identidade e SHA256 contra a release, executa o
binário para provar que ele expõe mesmo as capacidades que promete, e só então
mede: o seu perfil atual, dois números de threads e — quando o GGUF declara
especialistas roteados — o fork sem cache e com 16, 32 e 64 slots. Aquecimento
descartado, três repetições, um prompt curto e um longo, mediana com faixa,
RAM e VRAM observadas.

O motor oficial continua sendo o padrão, e o opcional só é cogitado quando o
arquivo do modelo diz que tem especialistas roteados. O dimensionamento do
cache lê a geometria do próprio arquivo, em vez de uma tabela de
bytes-por-parâmetro que envelheceria a cada quantização nova; sem essa
geometria, o braço do fork não roda e diz por quê. Se o pacote não tiver digest
publicado, o app se recusa a executar binário não verificado e segue no motor
oficial.

Nada é aplicado sozinho. Seu perfil manual é preservado, aplicar grava
exatamente o que foi medido, e trocar de placa, de motor ou de arquivo do
modelo depois invalida a evidência em vez de aplicá-la em silêncio.

Modelos com licença também deixaram de pedir token colado: entrar no Hugging
Face acontece no navegador. Quem já tinha aceitado a licença via o aviso de
"portão fechado" para sempre, porque ele vinha de um campo do repositório que
nunca muda; agora o veredito vem de perguntar ao próprio portão. E token
ausente, token revogado e licença não aceita — três problemas diferentes —
deixaram de dividir a mesma frase.

Os ícones deixaram de ser caracteres de texto. Trinta glifos — `✓ × ▾ ▸ ♥ ↓ ↑
↗ ⚠ ⧉ → • ⭐` — faziam papel de ícone em dezesseis arquivos, o que deixava a
fonte instalada no sistema, e não o app, decidir a forma e o peso de cada um.
Agora são pictogramas de linha, desenhados num grid só e com um traço só. Onde
o desenho carrega o sentido sozinho — a seta que distingue taxa de download da
de upload, o coração que diz que o número é de curtidas — ele é anunciado ao
leitor de tela em vez de escondido.

## 0.17.0 — chat mais fluido e configurações comparáveis

Conversas longas usam histórico virtualizado, o streaming atualiza a tela a cada
50 ms e o destaque de código espera a resposta terminar. Cancelar preserva o
texto parcial. Gerações em segundo plano deixam de atualizar todas as conversas.

Fases de espera e métricas persistidas distinguem fila, carregamento,
raciocínio e resposta visível. A fila local respeita a capacidade configurada;
títulos automáticos têm prioridade menor e entrada limitada.

**Servidor Local → Desempenho** compara a configuração atual com um candidato
do advisor, com aquecimento e três repetições por configuração. O resultado
mostra variação, não recomenda ganhos inconclusivos e oferece aplicar/restaurar.
Veja o [fluxo e os limites das medições](./desempenho). Esta versão não promete
aumento de velocidade do motor de inferência.

## 0.16.1 — a verificação do motor lia o número errado

Corrige um erro da 0.16.0 que aparecia para todo mundo: o card do motor dizia
**"o motor está instalado, mas não executa"** mesmo com o llama.cpp rodando um
modelo naquele instante.

A saída do `llama-server --version` é
`version: 0.1.0-dev (build 10441, commit 0177dcc73)`, e a verificação lia o
primeiro número depois de `version:` — o zero do `0.1.0-dev`. Como a pasta se
chama `b10441` e o binário "respondia" build 0, a conclusão era divergência
entre pasta e conteúdo. O número agora vem do `build`, que é onde ele sempre
esteve.

## 0.16.0 — as telas ganham forma, e o motor passa a ser conferido

### O motor é verificado, não presumido

O app instala o seu próprio llama.cpp, numa pasta dele, isolado de qualquer
coisa que você tenha no sistema. Até agora o card de Configurações dizia
`b10441 · cuda13 · instalado` — um número de versão que vinha da build que o
app *instalaria*, mais a presença de um arquivo no disco. As duas metades
podiam estar erradas ao mesmo tempo: quem atualizava o OpenWeights lia o número
novo e continuava rodando a build antiga, e um pacote CUDA sem as DLLs do
runtime passa numa checagem de arquivo e só falha quando você carrega um
modelo.

Agora o app **executa** `llama-server --version` e lê a build que o próprio
binário reporta. A resposta é uma de cinco, cada uma com a sua providência:

| Veredito | O que quer dizer |
|---|---|
| **Pronto** | Executou e respondeu com a build que esta versão espera |
| **Não instalado** | Primeira execução, ou a pasta foi apagada |
| **Atualização disponível** | O disco tem outra build, diferente da testada com esta versão |
| **Variante errada** | Sua placa ou o driver mudaram desde a instalação |
| **Não executa** | Os arquivos estão lá e o executável não sobe |

A verificação roda sozinha pouco depois de o app abrir, e o que pede
providência aparece como um ponto no item **Configurações** da barra lateral —
você descobre antes de uma conversa falhar, não durante. Builds deixadas para
trás por atualizações antigas aparecem com o tamanho e um botão que devolve o
espaço; a que está em uso nunca é tocada.

### Servidor Local: uma faixa fixa e quatro abas

A tela era onze cards de peso idêntico. Agora o estado do servidor — ligado ou
parado, o endereço com botão de copiar, o modelo carregado e a velocidade de
geração — fica preso no topo enquanto você rola, e o resto se organiza pela
pergunta que você traz:

| Aba | O que tem |
|---|---|
| **Visão geral** | Conectar, usar em outro app e o que já foi servido |
| **Desempenho** | Configurar llama.cpp, especulação, histórico de benchmark, energia |
| **Rede** | Porta, acesso pela rede local, simultaneidade, GPU extra na rede |
| **Avançado** | Flags globais e o log do servidor |

Numa instalação nova, a Visão geral abre com três passos numerados — ligue,
copie o endereço, cole no app que vai usar. Eles somem sozinhos quando o
servidor atende a primeira requisição.

### O harness avisa quando está desatualizado

A versão mostrada agora é a que está realmente instalada, lida do manifesto do
próprio pacote. Toda vez que você abre a tela, o app compara com a versão que
esta release traz; divergência vira **atualização pendente**, com o botão que
resolve. A última versão publicada no npm aparece como informação — o app
instala a que passou pelos nossos testes.

### Os cartões de modelo voltam a ser texto

Os READMEs do Hugging Face são Markdown misturado com HTML, e o app mostrava
esse HTML literalmente: uma parede de `<div style="display: flex">` no lugar da
descrição do modelo. Agora ele é traduzido para Markdown puro — links, imagens,
tabelas e blocos de código inclusive — antes de chegar à tela.

### Configurações, Fontes e a marca

Configurações está ordenada pelo que importa (motor, credencial, preferências,
máquina), e o token do Hugging Face passa a dizer se existe um gravado — um
campo de senha preenchido é idêntico a um vazio. Fontes trocou a lista de
bolinhas por um cartão por fonte, e clicar no cartão leva à aba onde aquilo se
resolve; o catálogo do OpenRouter diz quantos modelos você fixou (só os fixados
aparecem no seletor do chat) e avisa quando a lista foi cortada.

A marca dentro do app passou a ser a mesma geometria dos ícones, gerada de uma
fonte única em vez de redesenhada à mão em dois lugares.
