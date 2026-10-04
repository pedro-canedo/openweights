# OwCLI: agente e terminais

O **OwCLI** é a tela de terminais do OpenWeights, logo abaixo do AgenticOw na
barra lateral. Cada sessão ali é um terminal de verdade: o agente OwCLI, um
shell comum (bash, zsh, PowerShell) ou um agente de fora, como o Claude Code.
Várias ficam abertas ao mesmo tempo, lado a lado, e continuam rodando quando
você troca de tela.

O agente OwCLI é o fork do OpenWeights do
[Codex CLI da OpenAI](https://github.com/openai/codex) (licença Apache-2.0):
o núcleo do upstream, com a marca, a privacidade e os seus modelos por cima. A
interface dele, por enquanto, é em inglês.

## A tela

À esquerda ficam três listas: **Abertas** (as sessões que estão rodando),
**Projetos** e **Conversas**. Cada sessão aberta mostra o título que o programa
deu ao terminal, a pasta onde está e um ponto de estado: verde enquanto roda,
apagado quando terminou (com o código de saída), amarelo quando precisa de
você. As setas do teclado andam pela lista.

À direita fica a grade. Os botões de **Disposição**, no alto, mostram 1, 2 ou 4
painéis, e o divisor entre eles se arrasta com o mouse ou com as setas. A
escolha fica guardada. Clicar numa sessão da lista a põe no painel com foco.
Uma sessão aparece em um painel só, e diminuir a grade esconde painéis sem
fechar nada.

O **+** no alto da lista (**Nova sessão**) abre as duas saídas: **Agente
OwCLI…** ou **Novo terminal**. Com a tela vazia, os mesmos dois botões ficam no
meio dela, e cada painel vazio da grade também oferece os dois.

Trocar de tela não para nenhuma sessão: o terminal continua rodando e
desenhando, e o que ele escreveu está lá quando você volta. Fechar a sessão (o
**×** na lista ou o menu do botão direito) encerra o programa e tudo o que ele
abriu.

## O agente

**Nova sessão → Agente OwCLI…** (ou **Abrir o agente OwCLI**, com a tela vazia,
ou o mesmo comando na paleta, Ctrl+K) pergunta quatro coisas antes de abrir:

- **Modelo**: os modelos que o OpenWeights sabe servir agora, agrupados por
  fonte. A escolha fica lembrada para a próxima sessão.
- **Projeto**: *Nenhum — conversa avulsa (~/OwCLI/…)*, o padrão, ou um dos
  seus projetos, ou **+ Novo projeto…** para criar um ali mesmo. Veja
  [Projetos e pastas](#projetos-e-pastas).
- **Quando pedir sua aprovação**: *quando precisar* (recomendado), *antes de
  qualquer comando* ou *nunca*.
- **O que ele pode fazer**: *ler e editar a pasta* (recomendado), *só ler* ou
  *tudo, sem limites*.

Lá dentro, o `/model` troca de modelo na mesma conversa, entre todas as fontes.
Cada abertura do diálogo começa do zero: só o modelo fica lembrado, e a
aprovação e o sandbox voltam ao recomendado.

### Instalar o agente

O agente não vem dentro do app: é um programa à parte, baixado na primeira vez
que você o escolhe. Antes de baixar, o app diz o tamanho no próprio botão, e só
baixa se você aceitar. O pacote é conferido pelo tamanho e pelo sha256 que o
app traz, e testado nesta máquina antes de ficar: um pacote que não roda aqui
não fica instalado, e **Tentar de novo** baixa outra vez. Ele mora na pasta do
app (`runtimes/owcli`). Fechar a janela durante o download não o interrompe, e
instalado, o app segue direto para o diálogo de abrir.

Há pacote para Linux x64, Windows x64 e macOS. Num computador sem pacote, o app
avisa que o agente não está disponível ali, e os terminais funcionam
normalmente.

### De onde vem o cérebro

O OwCLI não tem provedor, chave nem login próprios: ele pensa só com os
modelos do app. São os do Servidor Local, os favoritos do OpenRouter e os do
9router, os mesmos do AgenticOw. Quando não há nenhum (o servidor está parado
e nenhuma fonte remota está ligada), o diálogo vira **Escolha o cérebro do
OwCLI** e mostra o próximo passo de cada fonte. **Iniciar o Servidor Local**
sobe o motor ali mesmo, e o diálogo volta com os modelos.

**Você vê o modelo pensando.** Modelos locais pensam antes de responder, às
vezes por minutos, e o agente só mostrava "Working". As sessões abertas pelo app
agora mostram o raciocínio do modelo à medida que ele o escreve, para você
acompanhar o que ele está pesando e para onde vai. O
[painel de logs](/pt/integracoes/api-local#vendo-o-que-esta-rodando)
(`Ctrl+Shift+L`) mostra o lado do motor: tokens gerados e velocidade.

## Projetos e pastas

Uma conversa nova nunca abre na sua pasta pessoal. Com o sandbox recomendado,
o agente lê e edita a pasta em que trabalha, e a pasta pessoal inteira era
espaço demais. Agora cada conversa tem um lugar só dela, ou o de um projeto:

- **Conversa avulsa.** Sem projeto, o app cria uma pasta nova em
  `~/OwCLI`, com a data e a hora no nome (por exemplo,
  `~/OwCLI/20261004-142310-a3f9`). Ela é só daquela conversa. Se você
  abrir o agente e fechar sem escrever nada, a pasta vazia some sozinha.
- **Projeto.** Um nome e uma pasta, que juntam as conversas feitas nela. O
  **+** ao lado de **Projetos** cria um: com uma pasta nova em
  `~/OwCLI/projetos/<nome>` (o padrão) ou com uma pasta que já existe, como o
  repositório em que você trabalha. A pasta pessoal, a raiz do disco e a
  própria `~/OwCLI` não podem ser pasta de projeto, e o diálogo diz por quê.

Cada projeto na lista se abre e se recolhe com um clique, e a escolha fica
lembrada. Ao passar o mouse, o **+** do projeto abre um agente já nele, e o
**⋯** oferece **Renomear**, **Abrir a pasta** e **Remover da lista**. Remover
só tira o projeto da lista: a pasta e os arquivos ficam como estão, e as
conversas dele passam para **Conversas**. Um projeto cuja pasta foi apagada ou
movida aparece esmaecido, com um aviso, até você recriar a pasta ou removê-lo.

As conversas antigas, de antes dos projetos, que rodaram na pasta pessoal,
continuam em **Conversas** e podem ser retomadas — e, ao continuar, o agente
volta a abrir na pasta pessoal, onde elas rodaram. Para trabalhar com o sandbox
restrito a uma pasta, comece uma conversa nova ou num projeto.

O backup da configuração (Configurações) leva os projetos: o nome e o caminho
de cada um. Numa máquina em que a pasta não existe — inclusive a de outro
sistema, como um backup do Linux importado no Windows —, o projeto entra assim
mesmo e aparece com o aviso.

## Histórico

As conversas que o OwCLI gravou ficam no projeto delas ou, as que não são de
projeto nenhum, em **Conversas**. Cada uma mostra o nome (ou o começo da
primeira mensagem) e quando foi. Clicar continua a conversa numa sessão nova,
na pasta dela e com o modelo dela, se ele ainda estiver disponível. O **⋯** (ou
o botão direito) oferece **Continuar**, **Renomear** e **Excluir**. A lista
mostra até as 200 conversas mais recentes.

Se a pasta de uma conversa avulsa sumiu, continuar a recria. Se era a pasta de
um projeto, ou outra qualquer, o app não abre o agente em outro lugar: ele diz
que a pasta não existe mais e oferece **Tentar de novo** (depois de recriá-la)
ou **Excluir a conversa**.

### Excluir uma conversa

**Excluir** (no menu, ou a tecla Delete com a conversa em foco) tira a
conversa da lista na hora, e um aviso oferece **Desfazer** por 8 segundos.
Passado esse tempo (ou fechado o aviso), ela é apagada de vez.

A pasta avulsa da conversa vai junto quando está vazia. Se o agente deixou
arquivos nela, o app pergunta antes, com quantos são e quanto ocupam: **Manter
pasta** ou **Apagar**. A pasta de um projeto nunca é apagada, nem uma pasta que
outra conversa ainda usa.

Uma conversa aberta numa aba não pode ser excluída: feche a aba antes. Se o app
fechar antes de o aviso sumir, a exclusão termina na próxima vez que ele abrir,
sem apagar pasta com arquivos (ninguém foi perguntado); o app avisa quantas
pastas ficaram.

## Quando ele precisa de você

Quando o agente pede aprovação para um comando e você não está olhando para
aquela sessão, ela fica com o ponto amarelo e o aviso **pede sua atenção** na
lista. Com a janela do app sem foco, chega também uma notificação do sistema,
no máximo uma a cada 15 segundos por sessão. Abrir a sessão limpa o aviso.

## Copiar e colar

**Ctrl+Shift+C** copia a seleção e **Ctrl+Shift+V** cola; o menu do botão
direito faz o mesmo e também limpa a tela. Programas que copiam pelo terminal
(a sequência OSC 52, usada pelo tmux e pelo Neovim) chegam à área de
transferência do sistema.

## Outros agentes numa sessão

Claude Code, Aider e OpenCode abrem aqui também, a partir de **Servidor Local
→ Usar em outro app**: o app sobe o programa numa sessão desta tela, apontado
para a sua API local e com o modelo escolhido. No Windows, o cartão oferece
ainda **Terminal externo**, que abre o programa numa janela à parte.

## O comando `owcli` no terminal do sistema

Em **Configurações → OwCLI no terminal do sistema** (modo Avançado), **Ativar o
comando owcli** deixa o agente disponível em qualquer terminal, com os mesmos
modelos da tela OwCLI e a mesma casa (`~/.owcli`), onde ficam as conversas. Nada muda no seu terminal sem esse
clique, e **Desativar** desfaz só o que o app fez.

Como o `git`, o comando trabalha na pasta em que o terminal está: entre na
pasta do trabalho com `cd` antes de rodar `owcli`. O **Novo terminal** da tela
OwCLI abre na pasta pessoal, e rodar o agente ali dá a ele a pasta pessoal
inteira.

- **Linux e macOS:** um link em `~/.local/bin/owcli` para a versão instalada. Se
  já existir um arquivo com esse nome que não é do OpenWeights, o app avisa e não
  mexe nele. No macOS, e em alguns Linux, `~/.local/bin` não está no PATH: o
  cartão mostra a linha para pôr no `~/.zshrc` ou `~/.bashrc`.
- **Windows:** a pasta do agente entra no `Path` do seu usuário (o da máquina não
  é tocado). Abra um terminal novo depois de ativar.

Quando o agente é atualizado, o comando passa a apontar para a versão nova, e a
versão antiga só é apagada quando nenhuma sessão roda dela. Como o agente pensa
com os modelos do OpenWeights, **o app precisa estar aberto** quando você usa o
comando; fechado, o `owcli` diz isso e sai.

## Privacidade

- O OwCLI conversa só com o OpenWeights, em `127.0.0.1`, e prova quem é com um
  token do app. As chaves do OpenRouter e do 9router nunca saem do app: quem
  as põe em cada pedido é o próprio OpenWeights.
- Telemetria, envio de feedback, checagem de versão e os recursos que falam
  com serviços da OpenAI vêm desligados.
- As conversas e as configurações do OwCLI moram na casa dele (`~/.owcli`),
  separadas de qualquer Codex instalado na mesma máquina. As pastas em que ele
  trabalha (as avulsas e as dos projetos novos) ficam em `~/OwCLI`.
