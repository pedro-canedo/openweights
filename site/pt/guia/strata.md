# Modelos gigantes com o Strata

O llama.cpp roda um modelo quando ele cabe na placa de vídeo, ou na placa mais
a RAM. O [Strata](https://github.com/Niko1221/Strata) vai além: reparte cada
modelo **entre a placa, a RAM e o SSD**, guarda perto da placa os especialistas
que o modelo mais usa e lê o resto do disco quando precisa. Com isso, modelos
MoE de dezenas a centenas de bilhões de parâmetros — Qwen3.8-Flash-Next,
Qwen4-35B-A3B, Inkling 2 Mini, Ling-3.2, Hy4-Flash — respondem num PC comum.

No OpenWeights ele é um **segundo motor**, ao lado do llama.cpp. Você não
instala nada à parte, não abre terminal e não escolhe motor: escolhe o modelo,
e o app sobe o motor certo.

## Quando vale a pena

- **Use o Strata** para os modelos grandes que ele oferece. Um Qwen4-35B-A3B
  ou um Inkling 2 Mini roda melhor nele do que em GGUF numa placa de 12 a
  24 GB, porque só os especialistas em uso ficam na placa.
- **Fique no llama.cpp** para todo o resto: os GGUF do Hugging Face, modelos
  pequenos, quantizações que você já conhece. O llama.cpp continua sendo o
  motor padrão.

## O que o seu computador precisa

| Placa | Sistema |
|---|---|
| NVIDIA (CUDA 12 ou 13, driver 575 ou mais novo) | Windows e Linux |
| AMD (HIP: RDNA 2, RDNA 3, RX 9070) | Windows e Linux |
| AMD Strix Halo | Linux |
| Intel Arc (SYCL) | Windows e Linux |
| Apple Silicon (Metal) | macOS |

Não há motor do Strata para rodar só na CPU, nem para Vulkan, nem para Mac
com Intel. Nessas máquinas o Descobrir diz isso em uma frase, e os modelos do
Hugging Face continuam rodando pelo llama.cpp.

## Do Descobrir ao chat

1. Escolha **Strata** no seletor de motor, no topo da barra lateral (ou nas
   boas-vindas), e abra **Descobrir**: ele já vem no catálogo **Strata ·
   gigantes**. Clique em **Ver os modelos**. Na primeira vez o app baixa o programa do Strata (de 40
   a 90 MB, conforme o sistema), uma vez só.
2. Cada família mostra os tamanhos com o veredito do próprio Strata para esta
   máquina:
   - **Recomendado**: o tamanho que a regra de memória do Strata escolhe para
     a sua placa e a sua RAM — é o que as boas-vindas sugerem;
   - **Cabe**: o modelo cabe na placa mais a RAM;
   - **Pode ficar mais lento**: parte dele será lida do SSD, ou o Strata avisa
     que o tamanho é grande para esta máquina (o aviso aparece ao parar o mouse
     no selo).
   Lendo do SSD tudo roda; o que muda é a velocidade.
3. **Baixar e conversar** mostra antes o tamanho do download, o espaço livre e
   o tempo esperado. No primeiro download vem também o motor do Strata para a
   sua placa (até 800 MB; no Mac, poucos MB).
4. A barra mostra quanto já chegou e a velocidade. Se nada chegar por 3
   minutos, a linha diz que o download parou, com **Tentar de novo** (que
   continua do que já chegou) e o log. O download leva de 10 a 90 minutos e não
   prende a tela. Ao terminar, o chat
   abre com o modelo — ou, se você estiver em outra tela, um aviso leva até
   ele. Cancelar guarda o que já chegou; baixar de novo continua dali.

## Conversando

Os modelos do Strata aparecem no seletor do chat com a etiqueta **Strata**. Ao
escolher um, o app sobe o motor e a bolha mostra a carga com o tempo e a
etapa. A primeira carga leva um ou dois minutos; as seguintes, menos.

O Strata usa a placa inteira. Por isso **um motor por vez**: ao escolher um
modelo do Strata, o app descarrega o que o llama.cpp tinha na placa, e ao
voltar a um GGUF, para o Strata. A barra de status mostra qual está no ar.

Se a carga falhar, o cartão no lugar da resposta diz o motivo, oferece tentar
de novo e mostra o log do Strata.

## Usando de outros programas

Com um modelo do Strata no ar, **Servidor Local** mostra o endereço, a chave e
o nome do modelo, cada um com botão de copiar. O servidor fala a API da
OpenAI (`/v1/chat/completions`, `/v1/responses`) e a da Anthropic
(`/v1/messages`), e só aceita conexões desta máquina. A chave continua a mesma
quando você troca de modelo.

O OwCLI e o AgenticOw enxergam o modelo do Strata sozinhos enquanto ele está
no ar, com o prefixo `strata:`.

## Atualizações

O Strata solta versões a cada poucos dias, e o app o mantém **atualizado
sozinho** — programa e motor da placa — um pouco depois de abrir, quando nada
está rodando. Em **Configurações → Strata** você desliga isso, procura
atualização na hora ou desinstala.

Cada atualização é conferida antes de rodar: a lista de versões é assinada
(Ed25519) e verificada com uma chave gravada no próprio app, e cada pacote é
conferido pelo tamanho e pelo sha256 dessa lista. Uma lista mais antiga que a
última aceita é recusada.

## Onde ficam os arquivos

| O quê | Onde |
|---|---|
| Programa, motor da placa e logs do Strata | `strata/` na pasta de dados do app |
| Modelos do Strata | `Strata/` dentro da pasta de modelos |

O Strata roda isolado: as pastas que ele usaria no seu usuário (`%APPDATA%`,
`%LOCALAPPDATA%`, `~/.config`) são redirecionadas para dentro de `strata/`.
Desinstalar em **Configurações → Strata** apaga o programa e o motor; marcar
a opção leva os modelos junto.

## Privacidade e créditos

O Strata não envia telemetria. Os downloads vêm só das releases do Strata no
GitHub e dos modelos no Hugging Face.

O Strata é um projeto aberto de Niko1221, sob licença MIT. Os textos do
catálogo e do plano de download vêm do próprio Strata, em inglês. Cada modelo
tem a licença dele, mostrada antes de baixar.

## Ainda não

- **Otimizar para este PC** (a calibração do Strata, que pode levar horas)
  ainda não tem botão no app; os modelos rodam com os ajustes padrão.
- Usar com o Strata um GGUF que já está no disco, sem baixar de novo, fica para
  uma próxima versão.
