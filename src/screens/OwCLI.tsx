// OwCLI: terminais de verdade dentro do app.
//
// À esquerda, três listas, no modelo do claude.ai:
// - Abertas: as sessões, cada uma um processo no backend (lr_pty): o agente
//   OwCLI, um shell ou um harness. Ali se vê, sem abrir, quem terminou, quem
//   ainda roda e quem está pedindo você (o agente manda OSC 9 ao pedir
//   aprovação; com a janela sem foco vira aviso do sistema).
// - Projetos: um nome e uma pasta. As conversas do projeto rodam nela e
//   aparecem dentro dele, recolhível.
// - Conversas: as que o OwCLI gravou fora de projeto — as avulsas, cada uma
//   na sua pasta `~/OwCLI/<id>`, e as antigas, que rodaram na pasta pessoal.
// Uma conversa se continua, renomeia ou exclui (com Desfazer).
// À direita, uma grade de 1, 2 ou 4 painéis, cada um com uma sessão. O
// terminal mora em `lib/terminals.ts` e continua vivo, e desenhando, com a
// tela fechada ou fora da grade.

import {
  useEffect,
  useId,
  useRef,
  useState,
  useSyncExternalStore,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import i18n from "../i18n";
import {
  ajustar,
  arquivarConversa,
  atualizarAgente,
  ativar,
  carregarHistorico,
  carregarProjetos,
  colarNo,
  copiarSelecao,
  criarProjeto,
  definirLayout,
  desfazerExclusao,
  desmontar,
  excluirConversa,
  fechar,
  focarPainel,
  iniciar,
  instalarAgente,
  lembrarModelo,
  limpar,
  limparErro,
  marcarTelaVisivel,
  modeloPreferido,
  modelosDoOwcli,
  montar,
  novoOwcli,
  novoShell,
  removerProjeto,
  renomearConversa,
  renomearProjeto,
  resumoDaPasta,
  retomarOwcli,
  temSelecao,
  terminaisStore,
  type Layout,
  type ModelosDoOwcli,
  type OpcoesOwcli,
  type ProjetoOwcli,
  type SessaoPassada,
  type SessaoTerminal,
} from "../lib/terminals";
import {
  agruparConversas,
  codigoDoErro,
  motivoDoOwcli,
  pareceAvulsa,
  projetoDaPasta,
  slugDoProjeto,
} from "../lib/owcliConversas";
import { pickWorkspace, revealWorkspace } from "../lib/api";
import { formatAgo, formatBytes } from "../lib/format";
import { Button, IconButton, Input, inputClass } from "../components/ui/Button";
import { Dialog, confirmar } from "../components/ui/Dialog";
import Icon, { type IconName } from "../components/ui/Icon";
import { Menu, usePopover, type MenuItem } from "../components/ui/Popover";
import { StatusDot } from "../components/ui/Shell";
import { Split } from "../components/ui/Split";
import { toast } from "../components/ui/Toast";
import CartoesDasFontes from "../components/agents/CartoesDasFontes";

type MenuAberto = { x: number; y: number; id: number };

/** O último pedido de agente vindo de fora da tela (a paleta) já atendido. */
let pedidoAtendido = 0;

/** Quanto tempo o "Desfazer" fica na tela depois de excluir uma conversa. */
const DESFAZER_MS = 8000;

/** Os projetos recolhidos e abertos na barra lateral (`id → aberto`). */
const CHAVE_PROJETOS_ABERTOS = "ow.owcli.projetosAbertos";

function projetosAbertosGuardados(): Record<string, boolean> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(CHAVE_PROJETOS_ABERTOS) ?? "{}");
    return v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, boolean>) : {};
  } catch {
    return {};
  }
}

function guardarProjetosAbertos(abertos: Record<string, boolean>) {
  try {
    localStorage.setItem(CHAVE_PROJETOS_ABERTOS, JSON.stringify(abertos));
  } catch {
    // sem armazenamento: vale até fechar o app
  }
}

// --------------------------------------------- excluir com Desfazer ---
//
// Fora do componente de propósito: o aviso continua contando com a tela
// fechada, e o fim dele (apagar de vez, perguntar da pasta) não pode depender
// de a tela ainda estar montada. A pergunta usa o `confirmar()` do app, que
// mora no App e aparece em qualquer tela.

/** As conversas com o arquivar em curso: um segundo Delete não repete o pedido. */
const excluindo = new Set<string>();

/**
 * Arquiva já, tira da lista e oferece o Desfazer; ao expirar, apaga de vez.
 * `true` se a conversa saiu da lista.
 */
async function excluirComDesfazer(conversa: SessaoPassada): Promise<boolean> {
  if (excluindo.has(conversa.id)) return false;
  excluindo.add(conversa.id);
  try {
    await arquivarConversa(conversa.id);
  } catch (err) {
    toast({ message: motivoDoOwcli(err), tone: "bad" });
    if (codigoDoErro(err) === "owcli-conversa-inexistente") void carregarHistorico();
    return false;
  } finally {
    excluindo.delete(conversa.id);
  }
  toast({
    message: i18n.t("owcli.deleted", { title: conversa.titulo }),
    duration: DESFAZER_MS,
    action: { label: i18n.t("owcli.undo"), run: () => void desfazer(conversa) },
    // Fechar no "x" também confirma: é o que o "apagar com Desfazer" do Chat faz.
    onClose: (motivo) => {
      if (motivo !== "acao") void concluirExclusao(conversa);
    },
  });
  return true;
}

/**
 * O Desfazer. O backend tira a conversa das pendentes antes de pedir a
 * volta, então uma falha aqui nunca vira exclusão: a conversa fica fora da
 * lista (arquivada), e o aviso fica até a pessoa tentar de novo ou fechar.
 */
async function desfazer(conversa: SessaoPassada) {
  try {
    await desfazerExclusao(conversa.id);
  } catch (err) {
    // A volta pode ter acontecido e só a resposta se perdido: a lista do
    // backend é a que vale.
    void carregarHistorico();
    toast({
      message: i18n.t("owcli.undoFailed", { title: conversa.titulo, error: motivoDoOwcli(err) }),
      tone: "bad",
      duration: 0,
      action: { label: i18n.t("owcli.tryAgain"), run: () => void desfazer(conversa) },
    });
  }
}

/**
 * Apaga de vez. A pasta avulsa vazia vai sem perguntar; com arquivos, a
 * pessoa decide, vendo quantos são. Fechar a pergunta mantém a pasta. Só se
 * conta a pasta que pode ser avulsa: a de projeto, ou a pasta pessoal das
 * conversas antigas, não é apagada de jeito nenhum (quem decide é o backend).
 */
async function concluirExclusao(conversa: SessaoPassada) {
  let apagarPasta = false;
  const resumo =
    conversa.pasta && pareceAvulsa(conversa.pasta)
      ? await resumoDaPasta(conversa.pasta).catch(() => null)
      : null;
  if (resumo?.avulsa && resumo.arquivos > 0) {
    // As perguntas fazem fila (`confirmar`): duas exclusões que expiram
    // juntas perguntam uma de cada vez, cada uma com o nome da sua conversa.
    apagarPasta = await confirmar({
      title: i18n.t("owcli.deleteFolderTitle", { title: conversa.titulo }),
      message: i18n.t("owcli.deleteFolderBody", {
        folder: conversa.pasta,
        files: i18n.t("owcli.deleteFolderFiles", { count: resumo.arquivos }),
        size: formatBytes(resumo.bytes),
      }),
      confirmLabel: i18n.t("owcli.deleteFolderConfirm"),
      cancelLabel: i18n.t("owcli.deleteFolderKeep"),
      tone: "danger",
    });
  }
  try {
    await excluirConversa(conversa.id, apagarPasta);
  } catch (err) {
    // Se o delete falhou, a conversa fica arquivada e pendente: o próximo
    // arranque tenta de novo. Se foi a pasta que ficou (`owcli-pasta-ficou`),
    // a conversa já se foi e o aviso diz isso.
    toast({ message: motivoDoOwcli(err), tone: "bad", duration: 0 });
    void carregarHistorico();
  }
}

/**
 * Exclui pelo item da lista e, se o foco estava nele (Delete, ou o menu
 * aberto pelo teclado), leva o foco à conversa vizinha — a de baixo, senão a
 * de cima, senão o "+" das sessões —, em vez de deixá-lo cair no `body`.
 */
async function excluirPelaLista(conversa: SessaoPassada) {
  const itens = [...document.querySelectorAll<HTMLElement>("[data-conversa]")];
  const i = itens.findIndex((b) => b.dataset.conversa === conversa.id);
  const vizinho = i < 0 ? undefined : (itens[i + 1] ?? itens[i - 1])?.dataset.conversa;
  if (!(await excluirComDesfazer(conversa))) return;
  requestAnimationFrame(() => {
    const ativo = document.activeElement;
    if (ativo && ativo !== document.body && ativo.isConnected) return;
    const alvo =
      (vizinho &&
        document.querySelector<HTMLElement>(`[data-conversa="${CSS.escape(vizinho)}"]`)) ||
      document.querySelector<HTMLElement>("[data-owcli-nova]");
    alvo?.focus();
  });
}

// ------------------------------------------------- menu de um item ---

/** Largura mínima do `Menu` (`min-w-44`), para ele não sair da janela. */
const LARGURA_DO_MENU = 176;

/**
 * O menu de um item da lista lateral, aberto pelo "⋯" ou pelo clique
 * direito. Fica `fixed` no ponto: dentro da lista com rolagem, um menu
 * `absolute` seria cortado na borda de baixo.
 */
function useMenuDoItem() {
  const [ponto, setPonto] = useState<{ x: number; y: number } | null>(null);
  const botao = useRef<HTMLButtonElement>(null);
  const caber = (x: number, y: number) => ({
    x: Math.max(8, Math.min(x, window.innerWidth - LARGURA_DO_MENU - 8)),
    y: Math.max(8, Math.min(y, window.innerHeight - 160)),
  });
  return {
    ponto,
    botao,
    fechar: () => setPonto(null),
    alternarNoBotao() {
      if (ponto) {
        setPonto(null);
        return;
      }
      const r = botao.current?.getBoundingClientRect();
      if (r) setPonto(caber(r.right - LARGURA_DO_MENU, r.bottom + 4));
    },
    abrirNoMouse(ev: MouseEvent<HTMLElement>) {
      ev.preventDefault();
      // Pela tecla de menu (ou Shift+F10) o evento vem sem coordenadas.
      if (ev.clientX === 0 && ev.clientY === 0) {
        const r = ev.currentTarget.getBoundingClientRect();
        setPonto(caber(r.left + 16, r.bottom));
      } else {
        setPonto(caber(ev.clientX, ev.clientY));
      }
    },
  };
}

function MenuDoItem({
  menu,
  label,
  items,
}: {
  menu: ReturnType<typeof useMenuDoItem>;
  label: string;
  items: MenuItem[];
}) {
  if (!menu.ponto) return null;
  return (
    <div className="fixed z-50" style={{ left: menu.ponto.x, top: menu.ponto.y }}>
      <Menu open onClose={menu.fechar} anchorRef={menu.botao} label={label} items={items} />
    </div>
  );
}

export default function OwCLI() {
  const { t } = useTranslation();
  const e = useSyncExternalStore(terminaisStore.subscribe, terminaisStore.get);
  const [menu, setMenu] = useState<MenuAberto | null>(null);
  const [dialogo, setDialogo] = useState(false);
  /** O projeto que o diálogo do agente já traz escolhido (o "+" do projeto). */
  const [projetoDoDialogo, setProjetoDoDialogo] = useState<string | null>(null);
  const [renomeando, setRenomeando] = useState<SessaoPassada | null>(null);
  const [novoProjeto, setNovoProjeto] = useState(false);
  const [renomeandoProjeto, setRenomeandoProjeto] = useState<ProjetoOwcli | null>(null);
  const [pastaSumida, setPastaSumida] = useState<SessaoPassada | null>(null);
  const [abertos, setAbertos] = useState(projetosAbertosGuardados);
  const [preparar, setPreparar] = useState(false);
  const nova = usePopover("menu");

  // O agente abre direto quando está instalado. Senão, a tela mostra o que
  // falta: instalar (com o tamanho, só se a pessoa aceitar) ou que não há
  // pacote do agente para esta máquina.
  async function abrirAgente(projeto: string | null = null) {
    setProjetoDoDialogo(projeto);
    const agente = (await atualizarAgente()) ?? e.agente;
    if (agente?.installed) setDialogo(true);
    else setPreparar(true);
  }

  /** Projeto sem marca guardada nasce aberto. */
  const projetoAberto = (id: string) => abertos[id] ?? true;
  function mostrarProjeto(id: string, aberto: boolean) {
    setAbertos((atual) => {
      const novo = { ...atual, [id]: aberto };
      guardarProjetosAbertos(novo);
      return novo;
    });
  }

  async function removerDaLista(p: ProjetoOwcli) {
    const sim = await confirmar({
      title: t("owcli.projectRemoveTitle", { name: p.nome }),
      message: t("owcli.projectRemoveBody", { folder: p.pasta }),
      confirmLabel: t("owcli.projectRemove"),
    });
    if (!sim) return;
    try {
      await removerProjeto(p.id);
    } catch (err) {
      toast({ message: motivoDoOwcli(err), tone: "bad" });
    }
  }

  useEffect(() => {
    if (e.pedidoDeAgente > pedidoAtendido) {
      pedidoAtendido = e.pedidoDeAgente;
      void abrirAgente();
    }
  }, [e.pedidoDeAgente]);

  useEffect(() => {
    void iniciar();
    void carregarHistorico();
    void carregarProjetos();
    marcarTelaVisivel(true);
    return () => marcarTelaVisivel(false);
  }, []);

  function setas(ev: KeyboardEvent<HTMLDivElement>) {
    const i = e.sessoes.findIndex((s) => s.id === e.ativa);
    const n = e.sessoes.length;
    if (n === 0) return;
    const destino =
      ev.key === "ArrowDown" ? (i + 1) % n
      : ev.key === "ArrowUp" ? (i - 1 + n) % n
      : -1;
    if (destino < 0) return;
    ev.preventDefault();
    ativar(e.sessoes[destino].id, false);
    ev.currentTarget
      .querySelectorAll<HTMLButtonElement>("[data-sessao]")
      [destino]?.focus();
  }

  // Continuar uma conversa pede um modelo: o dela, se ainda existe. Sem
  // modelo nenhum, o diálogo mostra de onde tirar um. Se a pasta dela sumiu
  // (e não era avulsa, que o backend recria), a tela diz o que fazer.
  async function continuar(conversa: SessaoPassada) {
    const m = await modelosDoOwcli().catch(() => null);
    const modelo = m && modeloPreferido(m.modelos, conversa.modelo);
    if (!modelo) {
      void abrirAgente();
      return;
    }
    const id = await retomarOwcli(conversa, modelo);
    if (id == null && codigoDoErro(terminaisStore.get().erro) === "owcli-pasta-sumiu") {
      limparErro();
      setPastaSumida(conversa);
    }
  }

  const grupos = agruparConversas(e.historico, e.projetos);
  // Sem o agente para esta máquina, projeto não serve para nada.
  const comProjetos = e.agente?.supported !== false;
  const temListas = comProjetos || e.historico.length > 0;
  const itemConversa = (c: SessaoPassada, mostrarPasta: boolean) => (
    <ItemConversa
      key={c.id}
      conversa={c}
      mostrarPasta={mostrarPasta}
      aoContinuar={() => void continuar(c)}
      aoRenomear={() => setRenomeando(c)}
      aoExcluir={() => void excluirPelaLista(c)}
    />
  );

  const abrirMenu = (x: number, y: number, id: number) => setMenu({ x, y, id });
  const painel = (i: number) => (
    <Painel indice={i} aoMenu={abrirMenu} aoAgente={() => void abrirAgente()} />
  );

  let grade: ReactNode;
  if (e.layout === 1) {
    grade = painel(0);
  } else if (e.layout === 2) {
    grade = (
      <Split
        label={t("owcli.splitWidth")}
        defaultSize={560}
        min={240}
        minSecond={240}
        storageKey="ow.owcli.split.2"
        first={painel(0)}
        second={painel(1)}
        className="h-full"
      />
    );
  } else {
    const linha = (a: number, b: number, chave: string) => (
      <Split
        label={t("owcli.splitWidth")}
        defaultSize={560}
        min={240}
        minSecond={240}
        storageKey={chave}
        first={painel(a)}
        second={painel(b)}
        className="h-full"
      />
    );
    grade = (
      <Split
        direction="vertical"
        label={t("owcli.splitHeight")}
        defaultSize={340}
        min={140}
        minSecond={140}
        storageKey="ow.owcli.split.4v"
        first={linha(0, 1, "ow.owcli.split.4a")}
        second={linha(2, 3, "ow.owcli.split.4b")}
        className="h-full"
      />
    );
  }

  return (
    <div className="flex h-full min-h-0 bg-bg">
      <aside className="flex w-60 shrink-0 flex-col border-r border-edge bg-panel">
        <div className="flex items-center justify-between gap-2 px-3 pt-3 pb-2">
          <h2 className="text-[11px] font-semibold tracking-wide text-dim uppercase">
            {t("owcli.sessions")}
          </h2>
          {/* Sempre as duas saídas: o agente (que se instala na primeira vez)
              ou um terminal comum. */}
          <span className="relative">
            <IconButton
              icon="plus"
              label={t("owcli.newSession")}
              data-owcli-nova=""
              {...nova.triggerProps}
            />
            <Menu
              {...nova.popoverProps}
              label={t("owcli.newSession")}
              className="absolute right-0 top-full mt-1"
              items={[
                {
                  id: "agente",
                  label: t("owcli.newAgent"),
                  icon: "sparkles",
                  onSelect: () => void abrirAgente(),
                },
                {
                  id: "terminal",
                  label: t("owcli.newShell"),
                  icon: "terminal",
                  onSelect: () => void novoShell(),
                },
              ]}
            />
          </span>
        </div>
        {/* Lista, não tablist: cada sessão tem o próprio botão de fechar, e
            um tablist só pode conter abas. A ativa leva aria-current. */}
        <div
          role="list"
          aria-label={t("owcli.tabs")}
          onKeyDown={setas}
          className={`overflow-y-auto px-2 pb-2 ${
            temListas ? "max-h-[40%] shrink-0" : "min-h-0 flex-1"
          }`}
        >
          {e.sessoes.map((s) => (
            <ItemSessao
              key={s.id}
              sessao={s}
              ativa={s.id === e.ativa}
              naGrade={e.paineis.slice(0, e.layout).includes(s.id)}
              projeto={projetoDaPasta(s.pasta, e.projetos)?.nome ?? null}
            />
          ))}
        </div>
        {temListas && (
          <div className="min-h-0 flex-1 overflow-y-auto border-t border-edge">
            {comProjetos && (
              <section aria-labelledby="owcli-projetos">
                <div className="flex items-center justify-between gap-2 px-3 pt-3 pb-1">
                  <h2
                    id="owcli-projetos"
                    className="text-[11px] font-semibold tracking-wide text-dim uppercase"
                  >
                    {t("owcli.projects")}
                  </h2>
                  <IconButton
                    icon="plus"
                    size="sm"
                    label={t("owcli.newProject")}
                    onClick={() => setNovoProjeto(true)}
                  />
                </div>
                {e.projetos.length === 0 ? (
                  <p className="px-3 pb-2 text-[11px] leading-relaxed text-dim">
                    {t("owcli.projectsEmpty")}
                  </p>
                ) : (
                  <ul className="px-2 pb-2">
                    {e.projetos.map((p) => (
                      <ItemProjeto
                        key={p.id}
                        projeto={p}
                        aberto={projetoAberto(p.id)}
                        aoAlternar={() => mostrarProjeto(p.id, !projetoAberto(p.id))}
                        aoNovoAgente={() => {
                          mostrarProjeto(p.id, true);
                          void abrirAgente(p.id);
                        }}
                        aoRenomear={() => setRenomeandoProjeto(p)}
                        aoRemover={() => void removerDaLista(p)}
                      >
                        {(grupos.porProjeto.get(p.id) ?? []).map((c) => itemConversa(c, false))}
                      </ItemProjeto>
                    ))}
                  </ul>
                )}
              </section>
            )}
            {grupos.soltas.length > 0 && (
              <section aria-labelledby="owcli-conversas">
                <h2
                  id="owcli-conversas"
                  className="px-3 pt-3 pb-2 text-[11px] font-semibold tracking-wide text-dim uppercase"
                >
                  {t("owcli.conversations")}
                </h2>
                <ul className="px-2 pb-2">{grupos.soltas.map((c) => itemConversa(c, true))}</ul>
              </section>
            )}
          </div>
        )}
      </aside>

      <section className="flex min-w-0 flex-1 flex-col">
        <div className="flex shrink-0 items-center justify-end gap-1 border-b border-edge bg-panel px-2 py-1">
          <span className="mr-1 text-[11px] text-dim">{t("owcli.layout")}</span>
          {(
            [
              [1, "painel-1", "owcli.layout1"],
              [2, "painel-2", "owcli.layout2"],
              [4, "painel-4", "owcli.layout4"],
            ] as [Layout, IconName, string][]
          ).map(([n, icone, rotulo]) => (
            <IconButton
              key={n}
              icon={icone}
              size="sm"
              label={t(rotulo)}
              aria-pressed={e.layout === n}
              onClick={() => definirLayout(n)}
              className={e.layout === n ? "bg-panel2 text-ink" : ""}
            />
          ))}
        </div>
        {e.erro && (
          <p
            role="alert"
            className="border-b border-bad/40 bg-bad/10 px-4 py-2 text-[12px] text-bad"
          >
            {e.erro}
          </p>
        )}
        <div className="relative min-h-0 flex-1">
          {e.pronto && e.sessoes.length === 0 ? (
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-8 text-center">
              <div className="workspace-icon">
                <Icon name="terminal" className="h-6 w-6" />
              </div>
              <h1 className="text-lg font-semibold text-ink">{t("owcli.emptyTitle")}</h1>
              <p className="max-w-md text-sm leading-relaxed text-dim">{t("owcli.emptyHint")}</p>
              <div className="flex flex-wrap justify-center gap-2">
                <Button variant="primary" icon="sparkles" onClick={() => void abrirAgente()}>
                  {t("owcli.openAgent")}
                </Button>
                <Button icon="terminal" onClick={() => void novoShell()}>
                  {t("owcli.newShell")}
                </Button>
              </div>
            </div>
          ) : (
            <div className="absolute inset-0">{grade}</div>
          )}
        </div>
      </section>

      <RenomearConversa conversa={renomeando} aoFechar={() => setRenomeando(null)} />

      <NovoProjeto
        aberto={novoProjeto}
        aoFechar={() => setNovoProjeto(false)}
        aoCriar={(p) => {
          setNovoProjeto(false);
          mostrarProjeto(p.id, true);
        }}
      />

      <RenomearProjeto projeto={renomeandoProjeto} aoFechar={() => setRenomeandoProjeto(null)} />

      <PastaSumida
        conversa={pastaSumida}
        aoFechar={() => setPastaSumida(null)}
        aoTentar={(c) => {
          setPastaSumida(null);
          void continuar(c);
        }}
        aoExcluir={(c) => {
          setPastaSumida(null);
          void excluirComDesfazer(c);
        }}
      />

      <PrepararAgente
        aberto={preparar}
        aoFechar={() => setPreparar(false)}
        aoPronto={() => {
          setPreparar(false);
          setDialogo(true);
        }}
      />

      <NovaSessaoOwcli
        aberto={dialogo}
        projetoInicial={projetoDoDialogo}
        aoFechar={() => setDialogo(false)}
        aoAbrir={(opcoes) => {
          setDialogo(false);
          void novoOwcli(opcoes);
        }}
      />

      {menu && (
        <div className="fixed z-50" style={{ left: menu.x, top: menu.y }}>
          <Menu
            open
            onClose={() => setMenu(null)}
            label={t("owcli.menu")}
            items={[
              {
                id: "copiar",
                label: t("owcli.copy"),
                icon: "copy",
                disabled: !temSelecao(menu.id),
                onSelect: () => void copiarSelecao(menu.id),
              },
              { id: "colar", label: t("owcli.paste"), onSelect: () => void colarNo(menu.id) },
              { id: "limpar", label: t("owcli.clear"), onSelect: () => limpar(menu.id) },
              {
                id: "fechar",
                label: t("owcli.closeSession"),
                icon: "close",
                danger: true,
                onSelect: () => void fechar(menu.id),
              },
            ]}
          />
        </div>
      )}
    </div>
  );
}

/**
 * O agente ainda não abre aqui: oferece a instalação, com o tamanho, e só
 * baixa se a pessoa aceitar; mostra o progresso e o erro; ou diz que não há
 * pacote do agente para esta máquina. Instalado, segue para o diálogo de
 * abrir. Fechar durante a instalação não a interrompe.
 */
function PrepararAgente({
  aberto,
  aoFechar,
  aoPronto,
}: {
  aberto: boolean;
  aoFechar: () => void;
  aoPronto: () => void;
}) {
  const { t } = useTranslation();
  const e = useSyncExternalStore(terminaisStore.subscribe, terminaisStore.get);
  const agente = e.agente;
  const inst = e.instalacao;
  const emCurso =
    agente?.installing || (inst != null && inst.fase !== "failed" && inst.fase !== "installed");
  const falhou = !emCurso && inst?.fase === "failed";
  const tamanho = agente?.downloadBytes != null ? formatBytes(agente.downloadBytes) : null;

  async function instalar() {
    if (await instalarAgente()) aoPronto();
  }

  if (agente && !agente.supported) {
    return (
      <Dialog
        open={aberto}
        onClose={aoFechar}
        title={t("owcli.agentUnavailableTitle")}
        description={t("owcli.agentUnavailableBody")}
        footer={<Button onClick={aoFechar}>{t("common.close")}</Button>}
      />
    );
  }

  const pct = inst && inst.total > 0 ? Math.round((inst.recebidos / inst.total) * 100) : null;
  return (
    <Dialog
      open={aberto}
      onClose={aoFechar}
      title={t("owcli.installTitle")}
      description={t("owcli.installBody", { size: tamanho ?? "?" })}
      footer={
        emCurso ? (
          <Button onClick={aoFechar}>{t("owcli.installInBackground")}</Button>
        ) : (
          <>
            <Button onClick={aoFechar}>{t("owcli.installLater")}</Button>
            <Button variant="primary" icon="download" data-autofocus="" onClick={() => void instalar()}>
              {falhou
                ? t("owcli.installRetry")
                : tamanho
                  ? t("owcli.installAction", { size: tamanho })
                  : t("owcli.installActionNoSize")}
            </Button>
          </>
        )
      }
    >
      {emCurso && inst && (
        <div className="mt-5">
          <div role="status" className="text-[13px] text-dim">
            {t(`owcli.installPhase.${inst.fase}`)}
          </div>
          <div
            role="progressbar"
            aria-label={t("owcli.installTitle")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={pct ?? undefined}
            className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-panel2"
          >
            <div
              className="h-full rounded-full bg-accent transition-[width]"
              style={{ width: inst.fase === "download" && pct != null ? `${pct}%` : "100%" }}
            />
          </div>
          {inst.fase === "download" && inst.total > 0 && (
            <div className="mt-1 text-[11px] text-dim tabular-nums">
              {formatBytes(inst.recebidos)} / {formatBytes(inst.total)}
            </div>
          )}
        </div>
      )}
      {falhou && inst?.erro && (
        <p role="alert" className="mt-5 text-[13px] leading-relaxed text-bad select-text">
          {t("owcli.installFailed", { error: inst.erro })}
        </p>
      )}
    </Dialog>
  );
}

/** O valor da opção "+ Novo projeto…" no campo Projeto. */
const NOVO_PROJETO = "__novo__";

/**
 * Modelo, projeto, aprovação e sandbox do agente, antes de abrir. Sem
 * projeto, a conversa é avulsa: o backend cria uma pasta só dela em
 * `~/OwCLI`. Sem modelo nenhum no catálogo, o que falta em cada fonte.
 *
 * Cada abertura começa do zero (o projeto pedido, aprovação e sandbox
 * recomendados): a escolha da vez anterior não vaza para a seguinte. Só o
 * modelo é lembrado, de propósito.
 */
function NovaSessaoOwcli({
  aberto,
  projetoInicial,
  aoFechar,
  aoAbrir,
}: {
  aberto: boolean;
  projetoInicial: string | null;
  aoFechar: () => void;
  aoAbrir: (opcoes: OpcoesOwcli) => void;
}) {
  const { t } = useTranslation();
  const projetos = useSyncExternalStore(terminaisStore.subscribe, terminaisStore.get).projetos;
  const [catalogo, setCatalogo] = useState<ModelosDoOwcli | null>(null);
  const [modelo, setModelo] = useState<string | null>(null);
  const [projeto, setProjeto] = useState("");
  const [criandoProjeto, setCriandoProjeto] = useState(false);
  const [aprovacao, setAprovacao] = useState<OpcoesOwcli["aprovacao"]>("on-request");
  const [sandbox, setSandbox] = useState<OpcoesOwcli["sandbox"]>("workspace-write");
  const dica = useId();
  const selecionado = projetos.find((p) => p.id === projeto) ?? null;
  const escolhido = selecionado?.pastaExiste ? selecionado : null;
  // O projeto escolhido cuja pasta sumiu (relida com o diálogo aberto, ou
  // depois que a tela montou): abrir não vira conversa avulsa em silêncio.
  const sumiu = selecionado != null && !selecionado.pastaExiste;

  async function carregar() {
    try {
      const c = await modelosDoOwcli();
      setCatalogo(c);
      setModelo(modeloPreferido(c.modelos));
    } catch (err) {
      setCatalogo(null);
      toast({ message: String(err), tone: "bad" });
    }
  }

  useEffect(() => {
    if (!aberto) return;
    setCatalogo(null);
    setProjeto(projetoInicial ?? "");
    setCriandoProjeto(false);
    setAprovacao("on-request");
    setSandbox("workspace-write");
    void carregar();
    void carregarProjetos();
  }, [aberto]);

  const semModelos = catalogo != null && catalogo.modelos.length === 0;
  const grupos = new Map<string, ModelosDoOwcli["modelos"]>();
  for (const m of catalogo?.modelos ?? []) {
    grupos.set(m.fonte, [...(grupos.get(m.fonte) ?? []), m]);
  }

  return (
    <Dialog
      open={aberto}
      onClose={aoFechar}
      title={semModelos ? t("owcli.brainTitle") : t("owcli.agentDialogTitle")}
      description={semModelos ? t("owcli.brainBody") : t("owcli.agentDialogHint")}
      footer={
        semModelos ? (
          <Button onClick={aoFechar}>{t("common.close")}</Button>
        ) : (
          <>
            <Button onClick={aoFechar}>{t("common.cancel")}</Button>
            <Button
              variant="primary"
              icon="sparkles"
              data-autofocus=""
              disabled={!modelo || sumiu}
              onClick={() => {
                if (!modelo || sumiu) return;
                lembrarModelo(modelo);
                aoAbrir({ pasta: escolhido?.pasta ?? null, aprovacao, sandbox, modelo });
              }}
            >
              {t("owcli.open")}
            </Button>
          </>
        )
      }
    >
      {catalogo == null ? (
        <p role="status" className="mt-5 text-sm text-dim">
          {t("owcli.loadingModels")}
        </p>
      ) : semModelos ? (
        <div className="mt-5">
          <CartoesDasFontes fontes={catalogo.fontes} aoMudar={carregar} aoSair={aoFechar} />
        </div>
      ) : (
        <div className="mt-5 grid gap-4">
          <label className="grid gap-1">
            <span className="text-[12px] text-dim">{t("owcli.model")}</span>
            <select
              value={modelo ?? ""}
              onChange={(e) => setModelo(e.target.value)}
              className={inputClass}
            >
              {[...grupos].map(([fonte, modelos]) => (
                <optgroup key={fonte} label={fonte}>
                  {modelos.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.nome}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
          </label>
          <div className="grid gap-1">
            <label className="grid gap-1">
              <span className="text-[12px] text-dim">{t("owcli.projectField")}</span>
              <select
                value={projeto}
                aria-describedby={dica}
                onChange={(ev) => {
                  // "+ Novo projeto…" não fica escolhido: abre o diálogo, e
                  // o projeto criado é que passa a ser a escolha.
                  if (ev.target.value === NOVO_PROJETO) setCriandoProjeto(true);
                  else setProjeto(ev.target.value);
                }}
                className={inputClass}
              >
                <option value="">{t("owcli.projectNone")}</option>
                {projetos.map((p) => (
                  <option key={p.id} value={p.id} disabled={!p.pastaExiste}>
                    {p.pastaExiste ? p.nome : t("owcli.projectMissingOption", { name: p.nome })}
                  </option>
                ))}
                <option value={NOVO_PROJETO}>{t("owcli.projectNewOption")}</option>
              </select>
            </label>
            <p
              id={dica}
              className={`text-[11px] ${sumiu ? "text-warn" : "truncate text-dim"}`}
              title={selecionado?.pasta ?? undefined}
            >
              {sumiu
                ? t("owcli.projectMissing", { folder: selecionado.pasta })
                : escolhido
                  ? t("owcli.projectFolderHint", { folder: escolhido.pasta })
                  : t("owcli.projectNoneHint")}
            </p>
          </div>
          <label className="grid gap-1">
            <span className="text-[12px] text-dim">{t("owcli.approval")}</span>
            <select
              value={aprovacao}
              onChange={(e) => setAprovacao(e.target.value as OpcoesOwcli["aprovacao"])}
              className={inputClass}
            >
              <option value="on-request">{t("owcli.approvalOnRequest")}</option>
              <option value="untrusted">{t("owcli.approvalUntrusted")}</option>
              <option value="never">{t("owcli.approvalNever")}</option>
            </select>
          </label>
          <label className="grid gap-1">
            <span className="text-[12px] text-dim">{t("owcli.sandbox")}</span>
            <select
              value={sandbox}
              onChange={(e) => setSandbox(e.target.value as OpcoesOwcli["sandbox"])}
              className={inputClass}
            >
              <option value="workspace-write">{t("owcli.sandboxWrite")}</option>
              <option value="read-only">{t("owcli.sandboxRead")}</option>
              <option value="danger-full-access">{t("owcli.sandboxFull")}</option>
            </select>
          </label>
        </div>
      )}
      <NovoProjeto
        aberto={criandoProjeto}
        aoFechar={() => setCriandoProjeto(false)}
        aoCriar={(p) => {
          setCriandoProjeto(false);
          setProjeto(p.id);
        }}
      />
    </Dialog>
  );
}

/**
 * Um projeto novo: o nome e a pasta, nova em `~/OwCLI/projetos/<nome>` (o
 * padrão) ou uma que já existe. O backend confere a pasta e diz por que
 * recusa (a pasta pessoal, a de outro projeto…).
 */
function NovoProjeto({
  aberto,
  aoFechar,
  aoCriar,
}: {
  aberto: boolean;
  aoFechar: () => void;
  aoCriar: (projeto: ProjetoOwcli) => void;
}) {
  const { t } = useTranslation();
  const [nome, setNome] = useState("");
  const [existente, setExistente] = useState(false);
  const [pasta, setPasta] = useState<string | null>(null);
  const [erroNome, setErroNome] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const grupo = useId();

  useEffect(() => {
    if (!aberto) return;
    setNome("");
    setExistente(false);
    setPasta(null);
    setErroNome(null);
    setErro(null);
    setSalvando(false);
  }, [aberto]);

  async function escolher() {
    const p = await pickWorkspace().catch(() => null);
    if (!p) return;
    setPasta(p);
    setExistente(true);
    setErro(null);
  }

  const pode = !!nome.trim() && (!existente || !!pasta) && !salvando;

  async function criar() {
    if (!pode) return;
    setSalvando(true);
    setErro(null);
    setErroNome(null);
    try {
      aoCriar(await criarProjeto(nome, existente ? pasta : null));
    } catch (err) {
      if (codigoDoErro(err) === "owcli-projeto-nome") setErroNome(motivoDoOwcli(err));
      else setErro(motivoDoOwcli(err));
    } finally {
      setSalvando(false);
    }
  }

  const radio = "mt-0.5 accent-[var(--color-accent)]";
  return (
    <Dialog
      open={aberto}
      onClose={aoFechar}
      title={t("owcli.newProjectTitle")}
      description={t("owcli.newProjectHint")}
      footer={
        <>
          <Button onClick={aoFechar}>{t("common.cancel")}</Button>
          <Button variant="primary" icon="folder" disabled={!pode} onClick={() => void criar()}>
            {t("owcli.createProject")}
          </Button>
        </>
      }
    >
      <form
        className="mt-4 grid gap-4"
        onSubmit={(ev) => {
          ev.preventDefault();
          void criar();
        }}
      >
        <Input
          label={t("owcli.projectNameLabel")}
          value={nome}
          maxLength={80}
          data-autofocus=""
          error={erroNome}
          onChange={(ev) => {
            setNome(ev.target.value);
            setErroNome(null);
          }}
        />
        <fieldset className="grid gap-2">
          <legend className="mb-1 text-[12px] text-dim">{t("owcli.projectFolderLegend")}</legend>
          <label className="flex items-start gap-2 text-sm text-ink">
            <input
              type="radio"
              name={grupo}
              checked={!existente}
              onChange={() => setExistente(false)}
              className={radio}
            />
            <span className="min-w-0 break-all">
              {t("owcli.projectFolderNew", {
                folder: `~/OwCLI/projetos/${slugDoProjeto(nome)}`,
              })}
            </span>
          </label>
          <label className="flex items-start gap-2 text-sm text-ink">
            <input
              type="radio"
              name={grupo}
              checked={existente}
              onChange={() => setExistente(true)}
              className={radio}
            />
            <span>{t("owcli.projectFolderExisting")}</span>
          </label>
          {existente && (
            <div className="ml-6 flex items-center gap-2">
              <span
                className="min-w-0 flex-1 truncate rounded-lg border border-edge-strong bg-panel2 px-3 py-1.5 font-mono text-[12px] text-ink select-text"
                title={pasta ?? undefined}
              >
                {pasta ?? t("owcli.projectFolderNone")}
              </span>
              <Button size="sm" onClick={() => void escolher()}>
                {t("owcli.chooseFolder")}
              </Button>
            </div>
          )}
        </fieldset>
        {erro && (
          <p role="alert" className="text-[13px] leading-relaxed text-bad select-text">
            {erro}
          </p>
        )}
      </form>
    </Dialog>
  );
}

/** Outro nome para o projeto; a pasta fica onde está. */
function RenomearProjeto({
  projeto,
  aoFechar,
}: {
  projeto: ProjetoOwcli | null;
  aoFechar: () => void;
}) {
  const { t } = useTranslation();
  const [nome, setNome] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  useEffect(() => {
    if (projeto) {
      setNome(projeto.nome);
      setErro(null);
    }
  }, [projeto]);

  async function salvar() {
    if (!projeto || !nome.trim()) return;
    setSalvando(true);
    try {
      await renomearProjeto(projeto.id, nome);
      aoFechar();
    } catch (err) {
      setErro(motivoDoOwcli(err));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Dialog
      open={projeto != null}
      onClose={aoFechar}
      title={t("owcli.projectRenameTitle")}
      footer={
        <>
          <Button onClick={aoFechar}>{t("common.cancel")}</Button>
          <Button
            variant="primary"
            disabled={!nome.trim() || salvando}
            onClick={() => void salvar()}
          >
            {t("owcli.rename")}
          </Button>
        </>
      }
    >
      <form
        className="mt-4"
        onSubmit={(ev) => {
          ev.preventDefault();
          void salvar();
        }}
      >
        <Input
          label={t("owcli.projectNameLabel")}
          value={nome}
          maxLength={80}
          data-autofocus=""
          error={erro}
          onChange={(ev) => {
            setNome(ev.target.value);
            setErro(null);
          }}
        />
      </form>
    </Dialog>
  );
}

/**
 * A conversa que se quis continuar rodava numa pasta que não existe mais (e
 * não era avulsa, que o backend recria sozinho). Ou a pessoa recria a pasta
 * e tenta de novo, ou exclui a conversa.
 */
function PastaSumida({
  conversa,
  aoFechar,
  aoTentar,
  aoExcluir,
}: {
  conversa: SessaoPassada | null;
  aoFechar: () => void;
  aoTentar: (c: SessaoPassada) => void;
  aoExcluir: (c: SessaoPassada) => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog
      open={conversa != null}
      onClose={aoFechar}
      title={t("owcli.folderGoneTitle")}
      description={t("owcli.folderGoneBody", { folder: conversa?.pasta ?? "" })}
      footer={
        conversa && (
          <>
            <Button onClick={aoFechar}>{t("common.close")}</Button>
            <Button variant="danger" icon="trash" onClick={() => aoExcluir(conversa)}>
              {t("owcli.deleteConversation")}
            </Button>
            <Button variant="primary" data-autofocus="" onClick={() => aoTentar(conversa)}>
              {t("owcli.tryAgain")}
            </Button>
          </>
        )
      }
    />
  );
}

/** Um nome para a conversa, no lugar do começo da primeira mensagem. */
function RenomearConversa({
  conversa,
  aoFechar,
}: {
  conversa: SessaoPassada | null;
  aoFechar: () => void;
}) {
  const { t } = useTranslation();
  const [nome, setNome] = useState("");
  const [salvando, setSalvando] = useState(false);
  useEffect(() => {
    if (conversa) setNome(conversa.renomeada ? conversa.titulo : "");
  }, [conversa]);

  async function salvar() {
    if (!conversa || !nome.trim()) return;
    setSalvando(true);
    try {
      await renomearConversa(conversa.id, nome);
      aoFechar();
    } catch (err) {
      toast({ message: t("owcli.renameFailed", { error: String(err) }), tone: "bad" });
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Dialog
      open={conversa != null}
      onClose={aoFechar}
      title={t("owcli.renameTitle")}
      footer={
        <>
          <Button onClick={aoFechar}>{t("common.cancel")}</Button>
          <Button
            variant="primary"
            disabled={!nome.trim() || salvando}
            onClick={() => void salvar()}
          >
            {t("owcli.rename")}
          </Button>
        </>
      }
    >
      <form
        className="mt-4"
        onSubmit={(ev) => {
          ev.preventDefault();
          void salvar();
        }}
      >
        <Input
          label={t("owcli.renameLabel")}
          value={nome}
          placeholder={conversa?.titulo}
          maxLength={120}
          data-autofocus=""
          onChange={(ev) => setNome(ev.target.value)}
        />
      </form>
    </Dialog>
  );
}

/** O que só aparece com o mouse em cima ou o foco dentro do item. */
const AO_PASSAR = "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 focus-visible:opacity-100";

/**
 * Uma conversa gravada: clicar continua de onde parou, numa sessão nova. O
 * "⋯" (ou o clique direito) tem Continuar, Renomear e Excluir; Delete exclui.
 * A pasta só aparece quando diz algo: dentro de um projeto ela é a dele, e a
 * avulsa é só um id.
 */
function ItemConversa({
  conversa,
  mostrarPasta,
  aoContinuar,
  aoRenomear,
  aoExcluir,
}: {
  conversa: SessaoPassada;
  mostrarPasta: boolean;
  aoContinuar: () => void;
  aoRenomear: () => void;
  aoExcluir: () => void;
}) {
  const { t, i18n } = useTranslation();
  const menu = useMenuDoItem();
  const quando = formatAgo(i18n.language, conversa.atualizadaEm * 1000, "short");
  const pasta = mostrarPasta && conversa.pasta && !pareceAvulsa(conversa.pasta);
  const detalhe = pasta ? `${quando} · ${pastaCurta(conversa.pasta)}` : quando;
  return (
    <li
      onContextMenu={menu.abrirNoMouse}
      className="group flex items-center gap-1 rounded-lg pr-1 transition-colors hover:bg-panel2/60"
    >
      <button
        type="button"
        data-conversa={conversa.id}
        onClick={aoContinuar}
        onKeyDown={(ev) => {
          if (ev.key === "Delete") {
            ev.preventDefault();
            aoExcluir();
          }
        }}
        title={`${conversa.titulo}\n${t("owcli.resumeHint", { folder: conversa.pasta })}`}
        // O nome acessível contém o texto visível inteiro (WCAG 2.5.3): quem
        // dita "clicar em <título> <data>" acha o botão.
        aria-label={`${t("owcli.resume", { title: conversa.titulo })}, ${detalhe}`}
        className="flex min-w-0 flex-1 items-start gap-2.5 px-2 py-1.5 text-left"
      >
        <Icon name="history" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-dim" />
        <span className="min-w-0">
          <span className="block truncate text-[13px] text-ink">{conversa.titulo}</span>
          {/* Sem o espaço, o texto do botão sai "títulohá 2 h" para o leitor de tela. */}{" "}
          <span className="block truncate text-[11px] text-dim">
            {detalhe}
          </span>
        </span>
      </button>
      <IconButton
        ref={menu.botao}
        icon="more"
        size="sm"
        label={t("owcli.conversationActions", { title: conversa.titulo })}
        aria-haspopup="menu"
        aria-expanded={menu.ponto != null}
        onClick={menu.alternarNoBotao}
        className={menu.ponto ? "" : AO_PASSAR}
      />
      <MenuDoItem
        menu={menu}
        label={t("owcli.conversationActions", { title: conversa.titulo })}
        items={[
          { id: "continuar", label: t("owcli.continue"), icon: "history", onSelect: aoContinuar },
          { id: "renomear", label: t("owcli.rename"), icon: "pencil", onSelect: aoRenomear },
          {
            id: "excluir",
            label: t("owcli.delete"),
            icon: "trash",
            danger: true,
            onSelect: aoExcluir,
          },
        ]}
      />
    </li>
  );
}

/**
 * Um projeto: recolhível, com as conversas dele embaixo. Com o mouse em cima
 * aparecem o "+" (agente novo na pasta do projeto) e o "⋯" (Renomear, Abrir
 * a pasta, Remover da lista). Pasta sumida: esmaecido, com o aviso, e sem
 * como abrir agente nela.
 */
function ItemProjeto({
  projeto,
  aberto,
  aoAlternar,
  aoNovoAgente,
  aoRenomear,
  aoRemover,
  children,
}: {
  projeto: ProjetoOwcli;
  aberto: boolean;
  aoAlternar: () => void;
  aoNovoAgente: () => void;
  aoRenomear: () => void;
  aoRemover: () => void;
  children: ReactNode[];
}) {
  const { t } = useTranslation();
  const menu = useMenuDoItem();
  const sumiu = !projeto.pastaExiste;
  const lista = useId();
  return (
    <li>
      <div
        onContextMenu={menu.abrirNoMouse}
        className="group flex items-center gap-0.5 rounded-lg pr-1 transition-colors hover:bg-panel2/60"
      >
        <button
          type="button"
          aria-expanded={aberto}
          aria-controls={aberto ? lista : undefined}
          onClick={aoAlternar}
          title={sumiu ? t("owcli.projectMissing", { folder: projeto.pasta }) : projeto.pasta}
          className="flex min-w-0 flex-1 items-center gap-1.5 px-2 py-1.5 text-left"
        >
          <Icon
            name={aberto ? "chevron-down" : "chevron-right"}
            className="h-3.5 w-3.5 shrink-0 text-dim"
          />
          <Icon name="folder" className="h-3.5 w-3.5 shrink-0 text-dim" />
          <span className={`min-w-0 flex-1 truncate text-[13px] ${sumiu ? "text-dim italic" : "text-ink"}`}>
            {projeto.nome}
          </span>
          {sumiu && (
            <Icon
              name="alert"
              className="h-3.5 w-3.5 shrink-0 text-warn"
              title={t("owcli.projectMissingShort")}
            />
          )}
        </button>
        <IconButton
          icon="plus"
          size="sm"
          label={t("owcli.projectNewAgent", { name: projeto.nome })}
          disabled={sumiu}
          onClick={aoNovoAgente}
          className={AO_PASSAR}
        />
        <IconButton
          ref={menu.botao}
          icon="more"
          size="sm"
          label={t("owcli.projectActions", { name: projeto.nome })}
          aria-haspopup="menu"
          aria-expanded={menu.ponto != null}
          onClick={menu.alternarNoBotao}
          className={menu.ponto ? "" : AO_PASSAR}
        />
        <MenuDoItem
          menu={menu}
          label={t("owcli.projectActions", { name: projeto.nome })}
          items={[
            { id: "renomear", label: t("owcli.rename"), icon: "pencil", onSelect: aoRenomear },
            {
              id: "pasta",
              label: t("owcli.projectOpenFolder"),
              icon: "external",
              disabled: sumiu,
              onSelect: () => {
                revealWorkspace(projeto.pasta).catch((err) =>
                  toast({ message: motivoDoOwcli(err), tone: "bad" }),
                );
              },
            },
            { id: "remover", label: t("owcli.projectRemove"), icon: "close", onSelect: aoRemover },
          ]}
        />
      </div>
      {aberto && (
        <div id={lista} className="ml-4 border-l border-edge pl-1">
          {sumiu && (
            <p className="px-2 py-1 text-[11px] leading-relaxed text-warn">
              {t("owcli.projectMissing", { folder: projeto.pasta })}
            </p>
          )}
          {children.length > 0 ? (
            <ul aria-label={t("owcli.projectConversations", { name: projeto.nome })}>{children}</ul>
          ) : (
            <p className="px-2 py-1 text-[11px] text-dim">{t("owcli.projectEmpty")}</p>
          )}
        </div>
      )}
    </li>
  );
}

/** Um painel da grade: pendura o terminal da sessão que é dele. */
function Painel({
  indice,
  aoMenu,
  aoAgente,
}: {
  indice: number;
  aoMenu: (x: number, y: number, id: number) => void;
  aoAgente: () => void;
}) {
  const { t } = useTranslation();
  const e = useSyncExternalStore(terminaisStore.subscribe, terminaisStore.get);
  const corpo = useRef<HTMLDivElement>(null);
  const id = e.paineis[indice] ?? null;
  const sessao = e.sessoes.find((s) => s.id === id);
  const grade = e.layout > 1;
  const comFoco = e.foco === indice;

  useEffect(() => {
    const el = corpo.current;
    if (id == null || !el) return;
    const s = terminaisStore.get();
    montar(id, el, s.focar && s.foco === indice);
    return () => desmontar(id);
  }, [id, indice]);

  // O painel muda de tamanho com a janela, a barra lateral e o divisor.
  useEffect(() => {
    const el = corpo.current;
    if (id == null || !el) return;
    const ro = new ResizeObserver(() => ajustar(id));
    ro.observe(el);
    return () => ro.disconnect();
  }, [id]);

  return (
    <div
      data-painel={indice}
      onMouseDownCapture={() => focarPainel(indice)}
      className={`flex h-full min-h-0 flex-col ${
        grade ? `border ${comFoco ? "border-accent/60" : "border-transparent"}` : ""
      }`}
    >
      {grade && (
        <div className="flex h-7 shrink-0 items-center gap-2 border-b border-edge px-2 text-[12px]">
          {sessao ? (
            <>
              <StatusDot
                tone={sessao.atencao ? "warn" : sessao.viva ? "ok" : "off"}
                pulse={sessao.atencao}
              />
              <span className={`truncate ${comFoco ? "text-ink" : "text-dim"}`}>
                {sessao.titulo}
              </span>
            </>
          ) : (
            <span className="text-dim">{t("owcli.paneLabel", { n: indice + 1 })}</span>
          )}
        </div>
      )}
      <div className="relative min-h-0 flex-1">
        <div
          ref={corpo}
          role="region"
          aria-label={sessao?.titulo ?? t("owcli.paneLabel", { n: indice + 1 })}
          onContextMenu={(ev) => {
            if (id == null) return;
            ev.preventDefault();
            aoMenu(ev.clientX, ev.clientY, id);
          }}
          className="absolute inset-0 overflow-hidden px-2 pt-1"
        />
        {id == null && (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 p-4 text-center">
            <p className="max-w-xs text-[12px] leading-relaxed text-dim">{t("owcli.emptyPane")}</p>
            <div className="flex flex-wrap justify-center gap-2">
              <Button
                size="sm"
                icon="sparkles"
                onClick={() => {
                  focarPainel(indice);
                  aoAgente();
                }}
              >
                {t("owcli.paneAgent")}
              </Button>
              <Button
                size="sm"
                icon="terminal"
                onClick={() => {
                  focarPainel(indice);
                  void novoShell();
                }}
              >
                {t("owcli.newShell")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

/** "/home/pedro/projetos/api" → "projetos/api": o fim do caminho é o que distingue. */
function pastaCurta(pasta: string): string {
  const partes = pasta.split(/[\\/]+/).filter(Boolean);
  return partes.slice(-2).join("/") || pasta;
}

function ItemSessao({
  sessao,
  ativa,
  naGrade,
  projeto,
}: {
  sessao: SessaoTerminal;
  ativa: boolean;
  naGrade: boolean;
  /** O nome do projeto em cuja pasta a sessão roda, que diz mais que a pasta. */
  projeto: string | null;
}) {
  const { t } = useTranslation();
  const tom = sessao.atencao ? "warn" : sessao.viva ? "ok" : "off";
  const detalhe = sessao.atencao
    ? t("owcli.needsYou")
    : !sessao.viva
      ? t("owcli.exited", { code: sessao.codigoSaida ?? "?" })
      : (projeto ?? pastaCurta(sessao.pasta));
  return (
    <div
      role="listitem"
      className={`group flex items-center gap-1 rounded-lg pr-1 transition-colors ${
        ativa ? "bg-panel2" : naGrade ? "bg-panel2/50" : "hover:bg-panel2/60"
      }`}
    >
      <button
        type="button"
        data-sessao={sessao.id}
        aria-current={ativa ? "true" : undefined}
        onClick={() => ativar(sessao.id)}
        title={sessao.pasta}
        className="flex min-w-0 flex-1 items-start gap-2.5 px-2 py-1.5 text-left"
      >
        <span className="mt-1.5">
          <StatusDot tone={tom} pulse={sessao.atencao} />
        </span>
        <span className="min-w-0">
          <span className="block truncate text-[13px] text-ink">{sessao.titulo}</span>
          <span
            className={`block truncate text-[11px] ${sessao.atencao ? "text-warn" : "text-dim"}`}
          >
            {detalhe}
          </span>
        </span>
      </button>
      <IconButton
        icon="close"
        size="sm"
        label={t("owcli.close", { title: sessao.titulo })}
        onClick={() => void fechar(sessao.id)}
        className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 focus-visible:opacity-100"
      />
    </div>
  );
}
