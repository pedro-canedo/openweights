# Modelos e quantização

## GGUF, e só GGUF

O OpenWeights roda modelos pelo llama.cpp, que lê arquivos **GGUF**. MLX (o
formato da Apple), safetensors, GPTQ e AWQ não rodam aqui. Quando você cai num
modelo que só publica um desses, o app avisa e oferece procurar a versão GGUF —
para modelos populares, quase sempre alguém já publicou uma.

## O que a quantização realmente custa

Quantização é quantos bits cada peso guarda. Menos bits significa arquivo menor,
menos memória e geração mais rápida, com alguma perda de qualidade:

| Quantização | Tamanho aproximado vs. F16 | Uso típico |
|---|---|---|
| `Q8_0` | ~50% | o mais próximo do original, se couber |
| `Q6_K` | ~40% | bem próximo, comum em placas de 24 GB |
| `Q5_K_M` | ~33% | bom equilíbrio |
| `Q4_K_M` | ~28% | o padrão de fato — mais qualidade por GB |
| `Q3_K_M` | ~22% | quando nada mais cabe |
| `Q2_K` | ~16% | último recurso, degradação visível |

A regra que importa é mais simples que a tabela: **o modelo inteiro na VRAM
ganha de uma quantização melhor dividida com a CPU**. Um `Q4_K_M` inteiro na GPU
costuma ser mais rápido *e* mais agradável que um `Q6_K` transbordando para a
RAM do sistema.

## Lendo as cores

Escolha um modelo em **Descobrir** e o painel da direita pontua cada arquivo
dele contra o seu hardware de verdade:

- <span class="ow-verdict ow-verdict--gpu"></span> **Verde** — cabe inteiro na VRAM, com espaço para a janela de contexto.
- <span class="ow-verdict ow-verdict--moe"></span> **Azul** — mistura de especialistas, com os roteados na RAM do sistema. Não é rebaixamento: veja abaixo.
- <span class="ow-verdict ow-verdict--split"></span> **Amarelo** — parte das camadas vai para a CPU. Funciona; é mais lento.
- <span class="ow-verdict ow-verdict--cpu"></span> **Cinza** — só CPU. Usável em modelos pequenos, sofrido nos grandes.

A conta inclui a janela de contexto, porque o cache KV mora na mesma memória: um
modelo que cabe com 4k tokens pode não caber com 32k.

### Por que o azul não é um amarelo

Um modelo de mistura de especialistas com 35 bilhões de parâmetros lê, por
token, os pesos de uns oito especialistas — não os de todos. Os outros ficam
parados, e peso parado não precisa da memória rápida. Manter os especialistas
roteados na RAM do sistema deixa a atenção inteira na placa, que é a divisão
que funciona; pintar isso de amarelo diria "muito mais devagar" sobre a
configuração que faz o arquivo caber. É assim que um arquivo de 22 GB responde
em tempo real numa placa de 6 GB.

## O que o painel conta

Ao lado dos arquivos, o painel de detalhe responde as duas perguntas que antes
mandavam você para o navegador:

- **O que este modelo sabe fazer** — visão, ferramentas e raciocínio. Nada
  disso é adivinhado pelo nome: visão é a etiqueta que o próprio autor
  escolheu, e ferramentas e raciocínio saem do chat template que o llama.cpp de
  fato executa. Se o ramo está lá, a capacidade existe.
- **O que o autor escreveu** — o cartão do modelo do repositório, renderizado
  aqui dentro.

Na lista de resultados, um selo antecipa os casos claros: **Cabe na GPU** quando
a versão de 4 bits do modelo cabe inteira na placa, e **Grande demais** quando
ela não cabe nem somando a memória da placa e a do sistema. É uma estimativa
pela contagem de parâmetros, e por isso só os extremos viram selo; o meio (um
modelo que divide entre placa e CPU, ou um MoE com os especialistas na RAM) fica
para o detalhe, que faz a conta de cada versão.

A versão recomendada para esta máquina vem no topo, com o tamanho no próprio
botão (**Baixar recomendado**); as outras ficam em **Outras versões**, na ordem
de sempre. Antes de começar, o app confere o espaço em disco — o que este
download ainda precisa, mais o que falta aos outros em andamento e uma folga de
1 GB — e, se não couber, diz quanto falta em vez de parar no meio.

O botão de cada arquivo acompanha o download de verdade: **Baixar**, **Baixando…**
com a porcentagem, **Retomar** se ele foi pausado, **Tentar de novo** se parou
com erro (o motivo aparece logo abaixo) e **Conversar** quando o arquivo já está
na biblioteca, com o selo **Na biblioteca**. Se o download nem começa, o aviso
diz por quê. Quando um download termina, de qualquer tela aparece o aviso de que
o modelo está pronto, com **Conversar**; com a janela do app sem foco, chega
também uma notificação do sistema.

## Meus Modelos

Tudo que foi baixado aparece em **Meus Modelos**, com tamanho e quantização,
atalho para conversar e apagar. Modelos importados na mão — jogados na pasta sem
passar pelo Descobrir — aparecem marcados como tal.

A visão em **Tabela** (ao lado da busca, e lembrada) lista os mesmos modelos por
coluna — nome, origem, quantização, tamanho — ordenáveis com um clique. Marque
várias linhas para excluir de uma vez: o diálogo diz quanto espaço volta antes
de tirar qualquer coisa. **Abrir pasta** mostra o arquivo no gerenciador de
arquivos. Descartar um download, ou excluir um modelo, sempre diz antes
quantos gigabytes estão em jogo.

Downloads que pararam no meio ficam listados à parte, com **Retomar** e
**Descartar**. Retomar sobrevive a fechar o app e reiniciar a máquina.


## Ajuste, sem você ajustar nada

Cada botão que o llama.cpp expõe — tamanho da janela, tipo do KV cache, flash
attention, quantas camadas vão para a GPU, como a carga se divide entre duas
máquinas — tem uma resposta certa para o *seu* hardware e para aquele modelo. O
app chega nela sozinho.

Ele não chuta. Três coisas são perguntadas em vez de estimadas:

| A pergunta | Quem responde |
|---|---|
| Quais dispositivos existem e quanto sobra em cada um | `llama-server --list-devices`, com a GPU emprestada dentro quando há par |
| Quantas camadas o modelo tem de verdade | o cabeçalho do GGUF (`block_count`) |
| Quanto uma configuração custa de memória | o `llama-fit-params`, em cerca de um segundo e meio, sem carregar o modelo |
| Quantos especialistas disparam por token, e que fatia do arquivo é especialista roteado | o cabeçalho do GGUF — e, antes do download, o `config.json` do repositório que a tag `base_model:` aponta |

Com essas, uma busca dirigida converge numa configuração: a maior janela que
ainda mantém os pesos na placa, comprimindo o KV cache só quando a janela
exige, flash attention onde ajuda, e a razão do split tirada da memória livre
real.

Para uma mistura de especialistas que não cabe, a busca é outra. Em vez de
partir camadas — o que manda a atenção para a CPU, e a atenção roda em todo
token —, ela procura o menor número de camadas de especialista que precisam
morar na RAM do sistema. Como o custo de memória cai de forma monótona
conforme esse número sobe, uma busca binária o encontra em umas sete perguntas
ao `llama-fit-params`, em vez das dezenas de tentativas de carregar que a
receita manual pede.

Ela roda sozinha em segundo plano assim que o motor sobe, e de novo quando o
conjunto de dispositivos muda — parear com outra máquina muda o que cabe tanto
quanto trocar de placa. Cada modelo guarda a impressão digital da situação em
que foi ajustado (máquina, versão do motor, dispositivos), então nada é medido
duas vezes.

**O que você escolheu na mão nunca é tocado.** A passada automática só preenche
o que ela mesma deixou, ou o que nunca teve nada. E como o preset do Router é
lido no boot, uma configuração encontrada com o motor rodando vale no próximo
start — a tela avisa.

### Quando você quiser ver os números

**Meus Modelos → Ajustar para esta máquina** leva a Servidor Local › Desempenho
com o painel já aberto para aquele modelo: cada candidato com
a memória que custa por dispositivo, qual foi escolhido e por quê, e a opção de
medir tokens/s de verdade com o `llama-bench` em vez de confiar na estimativa.
Está lá para quando você quiser olhar, não porque o app precise de você.

Daí em diante, **Configuração completa** leva à tela Servidor Local, onde a
mesma configuração é editável flag a flag — inclusive as que este painel não
propõe. Veja
[configurar o llama.cpp](/pt/integracoes/api-local#configurar-o-llama-cpp).

::: tip Uma coisa que não dá para fazer por você
No Apple Silicon, o macOS limita o Metal a cerca de 75% da memória unificada.
Levantar isso exige terminal e a sua senha, então o app mostra o comando em vez
de executá-lo.
:::

## Modelos Bonsai e o motor da PrismML

Os modelos **Ternary Bonsai 2** da PrismML vêm em dois formatos de arquivo,
`PTQ1_0` e `PQ2_0`, que usam tipos de tensor que o llama.cpp padrão não
conhece. O motor oficial que o app fixa recusa esses arquivos com "unknown
type"; só o fork da PrismML do llama.cpp os abre. O app trata isso como um fato
sobre o arquivo, não como algo para você administrar.

Antes do download, a gaveta de quantizações diz quais arquivos precisam do
motor da PrismML e que ele será **instalado junto com o download** — um clique
começa os dois, e o painel de downloads mostra as duas barras. Depois do
download, o app lê o cabeçalho do arquivo e sabe com certeza.

Quando você escolhe um Bonsai no chat, o servidor local reinicia no motor da
PrismML; escolha qualquer outro modelo e ele reinicia de volta na build
oficial. A faixa do Servidor Local diz qual motor está no ar. Se um Bonsai
acabar na sua biblioteca sem o motor (importado à mão, ou a instalação
falhou), o cartão do modelo e o chat mostram um botão **Instalar motor
PrismML** em vez de um erro.

O ajuste e a otimização seguem a mesma regra: medir é rodar um binário do
llama.cpp contra o arquivo, então num Bonsai eles rodam o da PrismML.

No Linux com placa NVIDIA, um arquivo `PQ2_0` ganha a versão **CUDA 12.8** do
fork (cerca de 792 MB de download, cerca de 1,1 GB no disco): a versão Vulkan do
fork roda esse formato na CPU. A release do fork não traz o CUDA runtime nem o
cuBLAS da NVIDIA, então o app os baixa dos pacotes da própria NVIDIA no PyPI,
fixados por tamanho e checksum, e guarda ao lado do motor só as três
bibliotecas e a licença delas. Antes de dar a instalação por concluída, o app
confere que o motor enxerga a sua placa. A versão Vulkan continua servindo os
arquivos `PTQ1_0` sem baixar nada; onde o CUDA não é possível (AMD ou Intel,
driver anterior ao 570, RTX 50), prefira o arquivo `PTQ1_0`, que roda na GPU
pelo Vulkan.

Nem todo arquivo Bonsai precisa do fork: o `Q1_0` da primeira geração e o
`Q2_g64` do Ternary Bonsai 27B rodam na build oficial.
