// Os terminais da tela do OwCLI: sessões no backend (lr_pty), xterm.js aqui.
//
// A tela é desmontada ao trocar de tela, e um terminal não pode morrer por
// isso: cada sessão tem UMA instância do xterm, criada aqui, com um elemento
// próprio que a tela pendura no painel ao montar e solta ao desmontar. A
// saída continua chegando e sendo desenhada com a tela fechada.
//
// Endereço por byte: o backend numera a saída; `fim` é até onde este xterm
// desenhou. Uma mensagem que repete o que já foi desenhado é cortada, e o
// controle de fluxo confirma o que o xterm terminou de processar — é isso que
// segura um `cat` de 50 MB sem estourar a memória da webview.
//
// Webview recarregada: as sessões continuam vivas no backend. `iniciar()`
// lista as que existem, cria um xterm novo para cada uma e pede o anel
// inteiro — a tela volta como estava (o que coube em 1 MiB).
//
// No navegador (npm run dev, Playwright) não há backend: um shell simulado
// ecoa o que se digita e responde a `echo`.

import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import "@xterm/xterm/css/xterm.css";
import i18n from "../i18n";
import { copiarTexto, lerTexto } from "./clipboard";
import { openUrl } from "./openExternal";
import { invoke, isTauri, listen } from "./tauri";
import type { EstadoDasFontes } from "./fontes";
import { toast } from "../components/ui/Toast";
import { chaveDaPasta, pareceAvulsa, slugDoProjeto } from "./owcliConversas";

// ------------------------------------------------------------ tipos ---

export type TipoSessao =
  | { kind: "shell" }
  | { kind: "owCli" }
  | { kind: "harness"; id: string };

/** Espelho do `lr_pty::Resumo`. */
export interface SessaoTerminal {
  id: number;
  tipo: TipoSessao;
  titulo: string;
  pasta: string;
  atencao: boolean;
  viva: boolean;
  codigoSaida: number | null;
  pid: number | null;
  criadaEmMs: number;
  fim: number;
}

type Aviso =
  | { kind: "titulo"; titulo: string }
  | { kind: "pasta"; pasta: string }
  | { kind: "atencao"; texto: string }
  | { kind: "saiu"; codigo: number | null };

/** Como abrir o agente: pasta, quando pedir aprovação e o que ele pode fazer. */
export interface OpcoesOwcli {
  /** A pasta do projeto; sem ela, o backend cria a pasta avulsa `~/OwCLI/<id>`. */
  pasta: string | null;
  aprovacao: "on-request" | "untrusted" | "never";
  sandbox: "workspace-write" | "read-only" | "danger-full-access";
  /** Id de uma conversa gravada para continuar. */
  retomar?: string | null;
  /** O modelo, com o prefixo da fonte (`local:…`). */
  modelo?: string | null;
}

/** Espelho do `commands_owcli::ModeloDoOwcli`. */
export interface ModeloDoOwcli {
  /** Com o prefixo da fonte: o que vai no `--model`. */
  id: string;
  nome: string;
  /** O nome da fonte, para agrupar. */
  fonte: string;
}

export interface ModelosDoOwcli {
  modelos: ModeloDoOwcli[];
  fontes: EstadoDasFontes;
}

/** Espelho do `owcli_historico::SessaoPassada`: uma conversa gravada do OwCLI. */
export interface SessaoPassada {
  id: string;
  titulo: string;
  renomeada: boolean;
  pasta: string;
  modelo: string | null;
  /** Segundos desde a época. */
  atualizadaEm: number;
  /** A lista só traz as não arquivadas: sempre `false` nela. */
  arquivada: boolean;
}

/** Espelho do `owcli_projetos::ProjetoOwcli`: um nome e uma pasta. */
export interface ProjetoOwcli {
  id: string;
  nome: string;
  pasta: string;
  /** Segundos desde a época. */
  criadoEm: number;
  /** A pasta sumiu (apagada, disco desligado, import de outra máquina). */
  pastaExiste: boolean;
}

/** Espelho do `commands_owcli::Exclusao`: o que a exclusão fez. */
export interface Exclusao {
  id: string;
  /** A pasta em que a conversa rodou; `null` se ela já não existia. */
  pasta: string | null;
  pastaApagada: boolean;
  /** A pasta avulsa ficou porque tem arquivos e não era para apagá-la. */
  pastaComArquivos: boolean;
}

/** Espelho do `commands_owcli::ResumoDaPasta`. */
export interface ResumoDaPasta {
  arquivos: number;
  bytes: number;
  /** É pasta avulsa do agente: a única que o app apaga. */
  avulsa: boolean;
}

/** Espelho do `commands_owcli::OwcliStatus`: o runtime do agente. */
export interface EstadoDoAgente {
  /** Há pacote do agente para esta máquina (ou um build de desenvolvimento). */
  supported: boolean;
  /** O agente abre agora. */
  installed: boolean;
  dev: boolean;
  installing: boolean;
  /** Tamanho do download, para pedir consentimento. */
  downloadBytes: number | null;
  tag: string;
  lastError: string | null;
}

/** Espelho do `commands_owcli::EventoDoRuntime`. */
type EventoDoRuntime =
  | { kind: "phase"; phase: FaseDaInstalacao }
  | { kind: "progress"; receivedBytes: number; totalBytes: number }
  | { kind: "failed"; message: string };

export type FaseDaInstalacao =
  | "download"
  | "verifying"
  | "extracting"
  | "checking"
  | "installed";

/** A instalação do agente em andamento (ou a última, se falhou). */
export interface InstalacaoDoAgente {
  fase: FaseDaInstalacao | "failed";
  recebidos: number;
  total: number;
  erro: string | null;
}

/** Espelho do `owcli_casa::Reparo`: os bancos da casa do OwCLI conferidos. */
export interface ReparoDoOwcli {
  integros: string[];
  /** Danificados de verdade, renomeados para `<nome>.danificado-<data>`. */
  quarentena: string[];
  /** Não deu para conferir ou mover: ficaram como estavam. */
  falhas: string[];
}

interface Backend {
  listar(): Promise<SessaoTerminal[]>;
  abrirShell(pasta: string | null, colunas: number, linhas: number): Promise<number>;
  abrirOwcli(opcoes: OpcoesOwcli, colunas: number, linhas: number): Promise<number>;
  historico(): Promise<SessaoPassada[]>;
  /**
   * A aba `id` saiu na abertura: se foi por erro nos bancos da casa, confere
   * e repara. `null` quando a saída não fala de banco.
   */
  reparar(id: number): Promise<ReparoDoOwcli | null>;
  statusDoAgente(): Promise<EstadoDoAgente>;
  /** Baixa, confere e instala o runtime do agente. Rejeita com o motivo. */
  instalarAgente(): Promise<EstadoDoAgente>;
  aoInstalar(f: (ev: EventoDoRuntime) => void): Promise<() => void>;
  modelos(): Promise<ModelosDoOwcli>;
  renomear(id: string, nome: string): Promise<void>;
  projetos(): Promise<ProjetoOwcli[]>;
  criarProjeto(nome: string, pasta: string | null): Promise<ProjetoOwcli>;
  renomearProjeto(id: string, nome: string): Promise<void>;
  removerProjeto(id: string): Promise<void>;
  /** Tira da lista e deixa pendente: o começo do excluir com Desfazer. */
  arquivar(id: string): Promise<void>;
  desarquivar(id: string): Promise<SessaoPassada | null>;
  excluir(id: string, apagarPasta: boolean): Promise<Exclusao>;
  resumoDaPasta(caminho: string): Promise<ResumoDaPasta>;
  concluirExclusoesPendentes(): Promise<Exclusao[]>;
  anexar(id: number, desde: number | null, onBloco: (b: ArrayBuffer) => void): Promise<boolean>;
  escrever(id: number, dados: string): Promise<void>;
  redimensionar(id: number, colunas: number, linhas: number): Promise<void>;
  confirmar(id: number, ate: number): Promise<void>;
  fechar(id: number): Promise<void>;
  visto(id: number): Promise<void>;
  aoAvisar(f: (id: number, aviso: Aviso) => void): Promise<() => void>;
}

// ------------------------------------------------------------ estado ---

export type Layout = 1 | 2 | 4;

export interface EstadoTerminais {
  sessoes: SessaoTerminal[];
  /** Quantos painéis a grade mostra. */
  layout: Layout;
  /**
   * A sessão de cada painel. Sempre 4 posições; só as `layout` primeiras
   * aparecem — reduzir a grade esconde, não fecha, e crescer de novo traz
   * de volta. Uma sessão nunca está em dois painéis (um elemento DOM só).
   */
  paineis: (number | null)[];
  /** O painel com foco: é nele que entra a sessão escolhida na lista. */
  foco: number;
  /** A sessão do painel com foco. */
  ativa: number | null;
  /** A sessão ativa leva o foco ao montar? Não quando se anda pela lista com setas. */
  focar: boolean;
  erro: string | null;
  pronto: boolean;
  /** As conversas gravadas do OwCLI, a mais recente primeiro. */
  historico: SessaoPassada[];
  /** Os projetos do OwCLI, por nome. */
  projetos: ProjetoOwcli[];
  /** O runtime do agente OwCLI; `null` até a primeira consulta. */
  agente: EstadoDoAgente | null;
  instalacao: InstalacaoDoAgente | null;
  /** Sobe a cada pedido de abrir o agente de fora da tela (a paleta). */
  pedidoDeAgente: number;
}

const CHAVE_LAYOUT = "ow.owcli.layout";

function layoutGuardado(): Layout {
  try {
    const n = Number(localStorage.getItem(CHAVE_LAYOUT));
    return n === 2 || n === 4 ? n : 1;
  } catch {
    return 1;
  }
}

let estado: EstadoTerminais = {
  sessoes: [],
  layout: 1,
  paineis: [null, null, null, null],
  foco: 0,
  ativa: null,
  focar: true,
  erro: null,
  pronto: false,
  historico: [],
  projetos: [],
  agente: null,
  instalacao: null,
  pedidoDeAgente: 0,
};
const ouvintes = new Set<() => void>();

function mudar(parcial: Partial<EstadoTerminais>) {
  estado = { ...estado, ...parcial };
  ouvintes.forEach((f) => f());
}

/** Troca painéis e foco juntos, mantendo `ativa` coerente com eles. */
function mudarPaineis(paineis: (number | null)[], foco: number, focar: boolean) {
  mudar({ paineis, foco, ativa: paineis[foco] ?? null, focar });
}

/** A sessão está num painel que aparece agora? */
function visivel(id: number): boolean {
  const j = estado.paineis.indexOf(id);
  return j >= 0 && j < estado.layout;
}

function mudarSessao(id: number, parcial: Partial<SessaoTerminal>) {
  mudar({
    sessoes: estado.sessoes.map((s) => (s.id === id ? { ...s, ...parcial } : s)),
  });
}

export const terminaisStore = {
  subscribe(f: () => void) {
    ouvintes.add(f);
    return () => ouvintes.delete(f);
  },
  get: () => estado,
};

// ------------------------------------------------------------- xterm ---

interface Vivo {
  term: Terminal;
  fit: FitAddon;
  el: HTMLDivElement;
  aberto: boolean;
  /** Até onde este xterm desenhou (endereço do próximo byte). */
  fim: number;
  confirmado: number;
  timerConfirmacao: number | undefined;
}

const vivos = new Map<number, Vivo>();

/** Confirma no máximo a cada 32 KiB ou 40 ms: sem isso, cada bloco viraria uma ida ao backend. */
const LOTE_DE_CONFIRMACAO = 32 * 1024;

function cor(nome: string, reserva: string) {
  const v = getComputedStyle(document.documentElement).getPropertyValue(nome).trim();
  return v || reserva;
}

function temaDoApp(): ITheme {
  const claro = document.documentElement.dataset.theme === "light";
  return {
    background: cor("--lr-bg", claro ? "#f5f6f9" : "#0a0d14"),
    foreground: cor("--lr-ink", claro ? "#171b26" : "#e6e9f0"),
    cursor: cor("--lr-accent-ink", "#9d87ff"),
    cursorAccent: cor("--lr-bg", "#0a0d14"),
    selectionBackground: claro ? "#6a44ee40" : "#9d87ff55",
  };
}

// O tema do app muda com um atributo no <html>; os terminais acompanham.
if (typeof document !== "undefined") {
  new MutationObserver(() => {
    const tema = temaDoApp();
    vivos.forEach((v) => (v.term.options.theme = tema));
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
}

/**
 * A primeira fonte monoespaçada que existe DE VERDADE nesta máquina.
 *
 * Não dá para confiar no nome: no Linux o fontconfig responde a qualquer
 * família (`fc-match "JetBrains Mono"` devolve a DejaVu Sans quando ela não
 * está instalada), e o WebKitGTK aceita o substituto — o terminal saía numa
 * fonte proporcional, com o `_` sumindo e a linha digitada embaralhada,
 * porque o xterm mede uma largura de célula e desenha outra. Uma fonte
 * monoespaçada tem "iiiiiiiiii" e "WWWWWWWWWW" da mesma largura.
 */
function fonteMonoespacada(): string {
  const candidatas = [
    '"JetBrains Mono"',
    '"Cascadia Mono"',
    '"SF Mono"',
    "Menlo",
    "Consolas",
    '"Adwaita Mono"',
    '"Noto Sans Mono"',
    '"DejaVu Sans Mono"',
    '"Liberation Mono"',
  ];
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return "monospace";
  const mono = (familia: string) => {
    ctx.font = `16px ${familia}`;
    return (
      Math.abs(ctx.measureText("iiiiiiiiii").width - ctx.measureText("WWWWWWWWWW").width) < 0.5
    );
  };
  const escolhida = candidatas.find(mono);
  return escolhida ? `${escolhida}, monospace` : "monospace";
}

let fonte: string | null = null;

function criarXterm(id: number): Vivo {
  fonte ??= fonteMonoespacada();
  const term = new Terminal({
    allowProposedApi: true,
    cursorBlink: true,
    fontFamily: fonte,
    fontSize: 13,
    lineHeight: 1.15,
    scrollback: 5000,
    theme: temaDoApp(),
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.loadAddon(new WebLinksAddon((_e, url) => void openUrl(url)));
  term.loadAddon(new Unicode11Addon());
  term.unicode.activeVersion = "11";

  const el = document.createElement("div");
  el.className = "h-full w-full";
  el.dataset.terminal = String(id);

  // Ctrl+Shift+C / Ctrl+Shift+V (e Cmd+C / Cmd+V no macOS): o Ctrl+C e o
  // Ctrl+V sozinhos são do programa (interromper, inserção literal no vim).
  const mac = navigator.platform.toLowerCase().includes("mac");
  term.attachCustomKeyEventHandler((ev) => {
    if (ev.type !== "keydown") return true;
    const tecla = ev.key.toLowerCase();
    const copiar = mac ? ev.metaKey && tecla === "c" : ev.ctrlKey && ev.shiftKey && tecla === "c";
    const colar = mac ? ev.metaKey && tecla === "v" : ev.ctrlKey && ev.shiftKey && tecla === "v";
    // `false` só tira a tecla do xterm; sem o preventDefault o WebKitGTK
    // também cola sozinho (Ctrl+Shift+V é colar nativo no GTK) e o texto
    // entrava duas vezes.
    if (copiar && term.hasSelection()) {
      ev.preventDefault();
      void copiarSelecao(id);
      return false;
    }
    if (colar) {
      ev.preventDefault();
      void colarNo(id);
      return false;
    }
    return true;
  });

  // OSC 52: o programa pede para copiar (tmux, vim, ssh). Só escrita — pedido
  // de LEITURA ("?") é ignorado, senão qualquer saída leria a área de
  // transferência de quem usa.
  term.parser.registerOscHandler(52, (dados) => {
    const b64 = dados.slice(dados.indexOf(";") + 1);
    if (!b64 || b64 === "?") return true;
    try {
      const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      void copiarTexto(new TextDecoder().decode(bytes)).catch(() => {});
    } catch {
      // base64 inválido: nada a copiar.
    }
    return true;
  });

  term.onData((dados) => void backend.escrever(id, dados).catch(() => {}));
  term.onBinary((dados) => void backend.escrever(id, dados).catch(() => {}));
  term.onResize(({ cols, rows }) => void backend.redimensionar(id, cols, rows).catch(() => {}));

  const vivo: Vivo = {
    term,
    fit,
    el,
    aberto: false,
    fim: 0,
    confirmado: 0,
    timerConfirmacao: undefined,
  };
  vivos.set(id, vivo);
  return vivo;
}

function confirmarDepois(id: number, v: Vivo) {
  if (v.fim - v.confirmado >= LOTE_DE_CONFIRMACAO) {
    v.confirmado = v.fim;
    window.clearTimeout(v.timerConfirmacao);
    v.timerConfirmacao = undefined;
    void backend.confirmar(id, v.fim).catch(() => {});
    return;
  }
  if (v.timerConfirmacao === undefined) {
    v.timerConfirmacao = window.setTimeout(() => {
      v.timerConfirmacao = undefined;
      if (v.fim > v.confirmado) {
        v.confirmado = v.fim;
        void backend.confirmar(id, v.fim).catch(() => {});
      }
    }, 40);
  }
}

/** Uma mensagem do canal: `[offset u64 LE][truncado u8][dados]`. */
function receber(id: number, v: Vivo, msg: ArrayBuffer) {
  const visao = new DataView(msg);
  const offset = Number(visao.getBigUint64(0, true));
  const truncado = visao.getUint8(8) === 1;
  const dados = new Uint8Array(msg, 9);
  if (truncado) {
    v.term.write(`\x1b[2m[${i18n.t("owcli.truncated")}]\x1b[0m\r\n`);
  }
  const fimDoBloco = offset + dados.length;
  if (fimDoBloco <= v.fim) return;
  const pedaco = offset < v.fim ? dados.subarray(v.fim - offset) : dados;
  v.fim = fimDoBloco;
  v.term.write(pedaco, () => confirmarDepois(id, v));
}

async function anexar(id: number, v: Vivo) {
  const ok = await backend.anexar(id, v.fim === 0 ? null : v.fim, (msg) => receber(id, v, msg));
  if (!ok) mudarSessao(id, { viva: false });
}

// ------------------------------------------------------------- ações ---

let iniciado: Promise<void> | null = null;

/** Liga o store ao backend uma vez: avisos e sessões que já existiam. */
export function iniciar(): Promise<void> {
  iniciado ??= (async () => {
    await backend.aoAvisar(aplicarAviso);
    await backend.aoInstalar(aplicarInstalacao);
    await atualizarAgente();
    try {
      const existentes = await backend.listar();
      for (const s of existentes) {
        const v = criarXterm(s.id);
        await anexar(s.id, v);
      }
      // Webview recarregada: as sessões mais recentes voltam aos painéis.
      const layout = layoutGuardado();
      const paineis: (number | null)[] = [null, null, null, null];
      existentes.slice(-layout).forEach((s, i) => (paineis[i] = s.id));
      const foco = Math.max(0, Math.min(layout, existentes.length) - 1);
      mudar({ sessoes: existentes, layout, pronto: true });
      mudarPaineis(paineis, foco, true);
    } catch (e) {
      mudar({ erro: String(e), pronto: true });
    }
    // Uma conversa excluída com o app fechando antes do fim do Desfazer
    // ficou arquivada e pendente: termina de apagar agora, sem segurar a tela.
    void concluirExclusoesPendentes();
  })();
  return iniciado;
}

async function concluirExclusoesPendentes() {
  try {
    const feitas = await backend.concluirExclusoesPendentes();
    if (feitas.length === 0) return;
    // Aqui ninguém foi perguntado: a pasta avulsa com arquivos fica, e a
    // pessoa fica sabendo.
    const ficaram = feitas.filter((x) => x.pastaComArquivos).length;
    if (ficaram > 0) {
      toast({ message: i18n.t("owcli.pendingFoldersKept", { count: ficaram }), duration: 8000 });
    }
    void carregarHistorico();
  } catch (e) {
    console.warn("exclusões pendentes do OwCLI:", e);
  }
}

/** Relê o runtime do agente (depois de instalar, ou ao abrir a tela). */
export async function atualizarAgente(): Promise<EstadoDoAgente | null> {
  const agente = await backend.statusDoAgente().catch(() => null);
  if (agente) mudar({ agente });
  return agente;
}

function aplicarInstalacao(ev: EventoDoRuntime) {
  const atual = estado.instalacao ?? { fase: "download", recebidos: 0, total: 0, erro: null };
  switch (ev.kind) {
    case "phase":
      mudar({ instalacao: { ...atual, fase: ev.phase, erro: null } });
      break;
    case "progress":
      mudar({
        instalacao: { ...atual, fase: "download", recebidos: ev.receivedBytes, total: ev.totalBytes },
      });
      break;
    case "failed":
      mudar({ instalacao: { ...atual, fase: "failed", erro: ev.message } });
      break;
  }
}

/**
 * Instala o agente (a tela já mostrou o tamanho e a pessoa aceitou). O
 * progresso chega pelo evento; aqui fica o resultado. `true` quando o agente
 * abre em seguida.
 */
export async function instalarAgente(): Promise<boolean> {
  mudar({ instalacao: { fase: "download", recebidos: 0, total: 0, erro: null } });
  try {
    const agente = await backend.instalarAgente();
    mudar({ agente, instalacao: { ...estado.instalacao!, fase: "installed", erro: null } });
    void carregarHistorico();
    return agente.installed;
  } catch (e) {
    mudar({ instalacao: { ...estado.instalacao!, fase: "failed", erro: String(e) } });
    void atualizarAgente();
    return false;
  }
}

/** Pede à tela do OwCLI o caminho do agente (abrir, ou instalar antes). */
export function pedirAgente() {
  mudar({ pedidoDeAgente: estado.pedidoDeAgente + 1 });
}

function aplicarAviso(id: number, aviso: Aviso) {
  switch (aviso.kind) {
    case "titulo":
      mudarSessao(id, { titulo: aviso.titulo });
      break;
    case "pasta":
      mudarSessao(id, { pasta: aviso.pasta });
      break;
    case "atencao":
      // Na sessão que a pessoa está olhando, o pedido já foi visto.
      if (visivel(id) && telaVisivel && document.hasFocus()) {
        void backend.visto(id).catch(() => {});
      } else {
        mudarSessao(id, { atencao: true });
        avisarNoSistema(id, aviso.texto);
      }
      break;
    case "saiu": {
      mudarSessao(id, { viva: false, codigoSaida: aviso.codigo });
      const v = vivos.get(id);
      v?.term.write(
        `\r\n\x1b[2m[${i18n.t("owcli.exited", { code: aviso.codigo ?? "?" })}]\x1b[0m\r\n`,
      );
      if (lancadas.has(id)) void talvezReparar(id);
      // A conversa que acabou já está gravada: entra no histórico.
      if (estado.sessoes.find((s) => s.id === id)?.tipo.kind === "owCli") {
        void carregarHistorico();
      }
      break;
    }
  }
}

/** A tela do OwCLI está montada? (ela avisa ao montar e ao desmontar) */
let telaVisivel = false;

export function marcarTelaVisivel(visivel: boolean) {
  telaVisivel = visivel;
}

const ultimoAviso = new Map<number, number>();
/** Um agente que pede aprovação a cada passo não pode virar uma rajada. */
const INTERVALO_ENTRE_AVISOS_MS = 15_000;

/** Aviso do sistema quando a pessoa não está olhando a sessão que chamou. */
function avisarNoSistema(id: number, texto: string) {
  if (document.hasFocus() && telaVisivel && visivel(id)) return;
  const agora = Date.now();
  if (agora - (ultimoAviso.get(id) ?? 0) < INTERVALO_ENTRE_AVISOS_MS) return;
  ultimoAviso.set(id, agora);
  const sessao = estado.sessoes.find((s) => s.id === id);
  const titulo = sessao?.titulo || i18n.t("nav.owcli");
  const corpo = texto || i18n.t("owcli.needsYou");
  void (async () => {
    if (!isTauri) return;
    const n = await import("@tauri-apps/plugin-notification");
    let permitido = await n.isPermissionGranted();
    if (!permitido) permitido = (await n.requestPermission()) === "granted";
    if (permitido) n.sendNotification({ title: titulo, body: corpo });
  })().catch(() => {});
}

export async function copiarSelecao(id: number) {
  const v = vivos.get(id);
  const texto = v?.term.getSelection();
  if (texto) await copiarTexto(texto).catch(() => {});
}

export async function colarNo(id: number) {
  const v = vivos.get(id);
  if (!v) return;
  const texto = await lerTexto().catch(() => "");
  // `paste` aplica o bracketed paste quando o programa pediu: um texto de
  // várias linhas não vira vários comandos executados.
  if (texto) v.term.paste(texto);
}

export function temSelecao(id: number): boolean {
  return vivos.get(id)?.term.hasSelection() ?? false;
}

export function limpar(id: number) {
  vivos.get(id)?.term.clear();
}

export function novoShell(pasta: string | null = null): Promise<number | null> {
  return abrirSessao(() => backend.abrirShell(pasta, 80, 24));
}

/**
 * O agente OwCLI, com os modelos do OpenWeights, na pasta do projeto (ou numa
 * pasta avulsa nova). A lista de conversas é relida logo: a que se continua
 * sobe para o topo sem esperar a sessão acabar.
 */
export async function novoOwcli(
  opcoes: OpcoesOwcli,
  reaberta = false,
): Promise<number | null> {
  const id = await abrirSessao(() => backend.abrirOwcli(opcoes, 100, 30));
  if (id != null) {
    lancadas.set(id, { opcoes, em: Date.now(), reaberta });
    void carregarHistorico();
  }
  return id;
}

/** Como cada aba do agente foi aberta, para reabri-la igual. */
const lancadas = new Map<number, { opcoes: OpcoesOwcli; em: number; reaberta: boolean }>();

/** Uma saída depois disto já não é "falhou ao abrir". */
const JANELA_DA_ABERTURA_MS = 30_000;

/**
 * A aba do agente que morre na abertura com "local database appears to be
 * damaged": o backend confere os bancos da casa (põe em quarentena só o que
 * está danificado de verdade) e a aba é reaberta igual, uma vez só — se
 * falhar de novo, fica a mensagem do OwCLI na tela, e o aviso diz o que foi
 * feito.
 */
async function talvezReparar(id: number) {
  const lancada = lancadas.get(id);
  lancadas.delete(id);
  if (!lancada || lancada.reaberta || Date.now() - lancada.em > JANELA_DA_ABERTURA_MS) return;
  const reparo = await backend.reparar(id).catch(() => null);
  if (!reparo) return;
  const nova = await novoOwcli(lancada.opcoes, true);
  if (nova == null) return;
  // A aba morta sai: a nova ocupa o lugar dela.
  void fechar(id);
  const mensagem =
    reparo.quarentena.length > 0
      ? i18n.t("owcli.repair.quarantined", {
          count: reparo.quarentena.length,
          files: reparo.quarentena.join(", "),
        })
      : i18n.t("owcli.repair.reopened");
  toast({ message: mensagem, duration: 10000 });
}

/** Continua uma conversa gravada, na pasta dela, com o modo recomendado. */
export function retomarOwcli(conversa: SessaoPassada, modelo: string): Promise<number | null> {
  return novoOwcli({
    pasta: conversa.pasta || null,
    aprovacao: "on-request",
    sandbox: "workspace-write",
    retomar: conversa.id,
    modelo,
  });
}

/** Os modelos com que o OwCLI pode abrir agora, e o estado de cada fonte. */
export function modelosDoOwcli(): Promise<ModelosDoOwcli> {
  return backend.modelos();
}

const CHAVE_MODELO = "ow.owcli.modelo";

/**
 * O modelo para abrir: o `desejado` (o de uma conversa gravada), senão o
 * último escolhido no diálogo, senão o primeiro do catálogo (os locais vêm
 * antes). Só vale o que está no catálogo agora.
 */
export function modeloPreferido(
  modelos: ModeloDoOwcli[],
  desejado?: string | null,
): string | null {
  let lembrado: string | null = null;
  try {
    lembrado = localStorage.getItem(CHAVE_MODELO);
  } catch {
    // sem armazenamento: fica o primeiro
  }
  const existe = (id: string | null | undefined) => !!id && modelos.some((m) => m.id === id);
  if (existe(desejado)) return desejado!;
  if (existe(lembrado)) return lembrado;
  return modelos[0]?.id ?? null;
}

export function lembrarModelo(id: string) {
  try {
    localStorage.setItem(CHAVE_MODELO, id);
  } catch {
    // sem armazenamento: a escolha vale só agora
  }
}

/** Relê as conversas gravadas. Falhar aqui não é erro da tela. */
export async function carregarHistorico(): Promise<void> {
  try {
    mudar({ historico: await backend.historico() });
  } catch (e) {
    console.warn("histórico do OwCLI:", e);
  }
}

export async function renomearConversa(id: string, nome: string): Promise<void> {
  await backend.renomear(id, nome);
  await carregarHistorico();
}

/**
 * Excluir, primeiro passo: arquiva e tira da lista. O apagar de verdade
 * (`excluirConversa`) vem quando o Desfazer expira; se o app fechar antes, o
 * próximo arranque termina. Rejeita com o erro do backend (aba aberta,
 * conversa que já não existe).
 */
export async function arquivarConversa(id: string): Promise<void> {
  await backend.arquivar(id);
  mudar({ historico: estado.historico.filter((c) => c.id !== id) });
}

/** O Desfazer: a conversa volta para a lista, no lugar dela. */
export async function desfazerExclusao(id: string): Promise<void> {
  const volta = await backend.desarquivar(id);
  if (!volta) {
    // Não havia arquivada com esse id: a lista do backend é a que vale.
    await carregarHistorico();
    return;
  }
  const outras = estado.historico.filter((c) => c.id !== id);
  mudar({ historico: [...outras, volta].sort((a, b) => b.atualizadaEm - a.atualizadaEm) });
}

/**
 * Apaga de vez a conversa arquivada. A pasta avulsa vazia vai junto; com
 * arquivos, só com `apagarPasta`. Pasta de projeto, ou em uso, nunca.
 */
export function excluirConversa(id: string, apagarPasta: boolean): Promise<Exclusao> {
  return backend.excluir(id, apagarPasta);
}

/** Quantos arquivos há na pasta, para perguntar com números. */
export function resumoDaPasta(caminho: string): Promise<ResumoDaPasta> {
  return backend.resumoDaPasta(caminho);
}

/** Relê os projetos. Falhar aqui não é erro da tela. */
export async function carregarProjetos(): Promise<void> {
  try {
    mudar({ projetos: await backend.projetos() });
  } catch (e) {
    console.warn("projetos do OwCLI:", e);
  }
}

/** Sem `pasta`, o backend cria `~/OwCLI/projetos/<nome>`. Rejeita com o motivo. */
export async function criarProjeto(nome: string, pasta: string | null): Promise<ProjetoOwcli> {
  const projeto = await backend.criarProjeto(nome, pasta);
  await carregarProjetos();
  return projeto;
}

export async function renomearProjeto(id: string, nome: string): Promise<void> {
  await backend.renomearProjeto(id, nome);
  await carregarProjetos();
}

/** Só tira da lista: a pasta e as conversas ficam (elas passam às soltas). */
export async function removerProjeto(id: string): Promise<void> {
  await backend.removerProjeto(id);
  await carregarProjetos();
}

/** Tira o aviso de erro da tela (quem o mostrou de outro jeito). */
export function limparErro() {
  mudar({ erro: null });
}

async function abrirSessao(abrir: () => Promise<number>): Promise<number | null> {
  await iniciar();
  try {
    const id = await abrir();
    const v = criarXterm(id);
    const novas = await backend.listar();
    const paineis = [...estado.paineis];
    paineis[estado.foco] = id;
    mudar({ sessoes: novas, erro: null });
    mudarPaineis(paineis, estado.foco, true);
    await anexar(id, v);
    return id;
  } catch (e) {
    mudar({ erro: String(e) });
    return null;
  }
}

/**
 * Mostra a sessão: se ela já está num painel à vista, o foco vai até lá;
 * senão ela entra no painel com foco (saindo de um painel escondido, se
 * estava num).
 */
/**
 * Uma sessão aberta por outro caminho (um harness lançado da tela do
 * Servidor) passa a ser deste store e entra no painel com foco.
 */
export async function adotar(id: number) {
  await iniciar();
  if (!vivos.has(id)) {
    const v = criarXterm(id);
    mudar({ sessoes: await backend.listar() });
    await anexar(id, v);
  }
  ativar(id);
}

export function ativar(id: number, focar = true) {
  const paineis = [...estado.paineis];
  const j = paineis.indexOf(id);
  let foco = estado.foco;
  if (j >= 0 && j < estado.layout) {
    foco = j;
  } else {
    if (j >= 0) paineis[j] = null;
    paineis[foco] = id;
  }
  mudarPaineis(paineis, foco, focar);
  mudarSessao(id, { atencao: false });
  void backend.visto(id).catch(() => {});
}

/** O painel `i` passa a ter o foco (clique dentro dele). */
export function focarPainel(i: number) {
  if (i === estado.foco) return;
  mudarPaineis(estado.paineis, i, false);
  const id = estado.paineis[i];
  if (id != null) {
    mudarSessao(id, { atencao: false });
    void backend.visto(id).catch(() => {});
  }
}

export function definirLayout(layout: Layout) {
  try {
    localStorage.setItem(CHAVE_LAYOUT, String(layout));
  } catch {
    // sem armazenamento: vale até fechar o app
  }
  const foco = estado.foco < layout ? estado.foco : 0;
  mudar({ layout });
  mudarPaineis(estado.paineis, foco, false);
}

export async function fechar(id: number) {
  await backend.fechar(id).catch(() => {});
  const v = vivos.get(id);
  if (v) {
    window.clearTimeout(v.timerConfirmacao);
    v.term.dispose();
    v.el.remove();
    vivos.delete(id);
  }
  const restantes = estado.sessoes.filter((s) => s.id !== id);
  const paineis = estado.paineis.map((p) => (p === id ? null : p));
  // O painel com foco que ficou vazio recebe a sessão mais recente que não
  // está à vista — com um painel só, fechar a aba mostra a anterior.
  if (paineis[estado.foco] == null) {
    const vistas = new Set(paineis.slice(0, estado.layout));
    const proxima = restantes.filter((s) => !vistas.has(s.id)).at(-1)?.id ?? null;
    const j = proxima == null ? -1 : paineis.indexOf(proxima);
    if (j >= 0) paineis[j] = null;
    paineis[estado.foco] = proxima;
  }
  mudar({ sessoes: restantes });
  mudarPaineis(paineis, estado.foco, true);
}

/**
 * Pendura o terminal da sessão no painel. O xterm só é aberto na primeira
 * vez (ele mede a fonte no DOM); depois o elemento só muda de lugar.
 */
export function montar(id: number, painel: HTMLElement, focar = true) {
  const v = vivos.get(id);
  if (!v) return;
  if (v.el.parentElement !== painel) painel.appendChild(v.el);
  if (!v.aberto) {
    v.term.open(v.el);
    v.aberto = true;
  }
  ajustar(id);
  if (focar) v.term.focus();
}

/** Solta o elemento do painel; a sessão e o xterm continuam vivos. */
export function desmontar(id: number) {
  vivos.get(id)?.el.remove();
}

/** Recalcula colunas e linhas pelo tamanho do painel (e avisa o backend). */
export function ajustar(id: number) {
  const v = vivos.get(id);
  // Solto do DOM, o fit mediria zero e encolheria o terminal para 1×1.
  if (!v || !v.aberto || !v.el.isConnected || v.el.clientWidth === 0) return;
  try {
    v.fit.fit();
  } catch {
    // Fonte ainda não medida: o próximo ajuste resolve.
  }
}

// ----------------------------------------------------------- backends ---

const backendTauri: Backend = {
  listar: () => invoke<SessaoTerminal[]>("terminal_listar"),
  abrirShell: (pasta, colunas, linhas) =>
    invoke<number>("terminal_abrir_shell", { pedido: { pasta, colunas, linhas } }),
  abrirOwcli: (opcoes, colunas, linhas) =>
    invoke<number>("terminal_abrir_owcli", { pedido: { ...opcoes, colunas, linhas } }),
  historico: () => invoke<SessaoPassada[]>("owcli_historico"),
  reparar: (sessao) => invoke<ReparoDoOwcli | null>("owcli_reparar", { sessao }),
  statusDoAgente: () => invoke<EstadoDoAgente>("owcli_status"),
  instalarAgente: () => invoke<EstadoDoAgente>("owcli_instalar"),
  aoInstalar: (f) => listen<EventoDoRuntime>("owcli-runtime", f),
  modelos: () => invoke<ModelosDoOwcli>("owcli_modelos"),
  renomear: (id, nome) => invoke<void>("owcli_renomear", { id, nome }),
  projetos: () => invoke<ProjetoOwcli[]>("owcli_projetos"),
  criarProjeto: (nome, pasta) => invoke<ProjetoOwcli>("owcli_projeto_criar", { nome, pasta }),
  renomearProjeto: (id, nome) => invoke<void>("owcli_projeto_renomear", { id, nome }),
  removerProjeto: (id) => invoke<void>("owcli_projeto_remover", { id }),
  arquivar: (id) => invoke<void>("owcli_arquivar", { id }),
  desarquivar: (id) => invoke<SessaoPassada | null>("owcli_desarquivar", { id }),
  excluir: (id, apagarPasta) => invoke<Exclusao>("owcli_excluir", { id, apagarPasta }),
  resumoDaPasta: (caminho) => invoke<ResumoDaPasta>("owcli_pasta_resumo", { caminho }),
  concluirExclusoesPendentes: () => invoke<Exclusao[]>("owcli_concluir_exclusoes_pendentes"),
  async anexar(id, desde, onBloco) {
    const { Channel } = await import("@tauri-apps/api/core");
    const canal = new Channel<ArrayBuffer>();
    canal.onmessage = onBloco;
    return invoke<boolean>("terminal_anexar", { id, desde, canal });
  },
  escrever: (id, dados) => invoke("terminal_escrever", { id, dados }),
  redimensionar: (id, colunas, linhas) => invoke("terminal_redimensionar", { id, colunas, linhas }),
  confirmar: (id, ate) => invoke("terminal_confirmar", { id, ate }),
  fechar: (id) => invoke("terminal_fechar", { id }),
  visto: (id) => invoke("terminal_visto", { id }),
  aoAvisar: (f) =>
    listen<{ id: number; aviso: Aviso }>("terminal", ({ id, aviso }) => f(id, aviso)),
};

/** Shell de mentira para o navegador: ecoa, apaga e responde a `echo`. */
function backendSimulado(): Backend {
  interface Simulada {
    resumo: SessaoTerminal;
    saida: Uint8Array[];
    fim: number;
    linha: string;
    destino: ((b: ArrayBuffer) => void) | null;
    /** A conversa do agente: a retomada, ou a que nasce na primeira mensagem. */
    conversa: string | null;
    modelo: string | null;
  }
  const sessoes = new Map<number, Simulada>();
  let proximo = 1;
  let instalando: ((ev: EventoDoRuntime) => void) | null = null;
  function agenteSimulado(): EstadoDoAgente {
    const g = globalThis as { __owcliSemSuporte?: boolean; __owcliNaoInstalado?: boolean };
    const supported = !g.__owcliSemSuporte;
    return {
      supported,
      installed: supported && !g.__owcliNaoInstalado,
      dev: false,
      installing: false,
      downloadBytes: supported ? 98_000_000 : null,
      tag: "owcli-runtime-34d992ac-v1",
      lastError: null,
    };
  }
  let aviso: ((id: number, a: Aviso) => void) | null = null;
  const cod = new TextEncoder();
  const agora = Math.floor(Date.now() / 1000);
  const conversas: SessaoPassada[] = [
    {
      id: "01a0e747-cde3-79e1-bd44-168d74d9976c",
      titulo: "Conserte o teste que falha no parser",
      renomeada: false,
      pasta: "/home/voce/projetos/api",
      modelo: "local:Qwen3-Coder-30B",
      atualizadaEm: agora - 2 * 3600,
      arquivada: false,
    },
    {
      id: "01a0e5f2-7b1c-7aa0-9e4d-2f7c1d0b8a31",
      titulo: "Migração do banco",
      renomeada: true,
      pasta: "/home/voce/projetos/web",
      modelo: "openrouter:qwen/qwen3-coder",
      atualizadaEm: agora - 3 * 86400,
      arquivada: false,
    },
  ];

  // Projetos, pastas e exclusões, só em memória. A pasta pessoal simulada é
  // `/home/voce`; as avulsas nascem em `~/OwCLI/<id>`. Os testes ligam antes
  // de a página carregar: `__owcliPastasSumidas` (caminhos que não existem
  // mais) e `__pastaEscolhida` (o que o "Escolher pasta" devolve, em api.ts).
  const PESSOAL = "/home/voce";
  const RAIZ = `${PESSOAL}/OwCLI`;
  const projetos: ProjetoOwcli[] = [];
  const arquivadas = new Map<string, SessaoPassada>();
  const pendentes = new Set<string>();
  /** Arquivos e bytes das pastas que a simulação criou ou "escreveu". */
  const pastas = new Map<string, { arquivos: number; bytes: number }>();
  // Só leitura, para o Playwright conferir que pasta o excluir levou e qual ficou.
  (globalThis as { __owcliPastas?: () => string[] }).__owcliPastas = () => [...pastas.keys()];
  const sumidas = () =>
    new Set(
      ((globalThis as { __owcliPastasSumidas?: string[] }).__owcliPastasSumidas ?? []).map(
        chaveDaPasta,
      ),
    );
  const existe = (pasta: string) => !sumidas().has(chaveDaPasta(pasta));
  const doisDigitos = (n: number) => String(n).padStart(2, "0");
  function idAvulso(): string {
    const d = new Date();
    const hex = Math.floor(Math.random() * 0x10000).toString(16).padStart(4, "0");
    return (
      `${d.getUTCFullYear()}${doisDigitos(d.getUTCMonth() + 1)}${doisDigitos(d.getUTCDate())}-` +
      `${doisDigitos(d.getUTCHours())}${doisDigitos(d.getUTCMinutes())}${doisDigitos(d.getUTCSeconds())}-${hex}`
    );
  }
  function nomeDoProjeto(nome: string): string {
    const n = nome.trim();
    if (!n) throw "owcli-projeto-nome/vazio: dê um nome ao projeto.";
    if ([...n].length > 80 || /[\r\n]/.test(n)) {
      throw "owcli-projeto-nome/longo: use um nome de até 80 caracteres, numa linha só.";
    }
    return n;
  }
  const porNome = (a: ProjetoOwcli, b: ProjetoOwcli) =>
    a.nome.localeCompare(b.nome, undefined, { sensitivity: "base" });
  /** Alguma aba viva do agente está nesta conversa (ou na pasta avulsa dela)? */
  function aberta(c: SessaoPassada): boolean {
    return [...sessoes.values()].some(
      (s) =>
        s.resumo.viva &&
        s.resumo.tipo.kind === "owCli" &&
        (s.conversa === c.id ||
          (pareceAvulsa(c.pasta) && chaveDaPasta(s.resumo.pasta) === chaveDaPasta(c.pasta))),
    );
  }
  function excluirJa(id: string, apagarPasta: boolean): Exclusao {
    const c = arquivadas.get(id) ?? conversas.find((x) => x.id === id);
    pendentes.delete(id);
    if (!c) return { id, pasta: null, pastaApagada: false, pastaComArquivos: false };
    arquivadas.delete(id);
    const i = conversas.indexOf(c);
    if (i >= 0) conversas.splice(i, 1);
    const chave = chaveDaPasta(c.pasta);
    const emUso =
      [...conversas, ...arquivadas.values()].some((x) => chaveDaPasta(x.pasta) === chave) ||
      [...sessoes.values()].some((s) => s.resumo.viva && chaveDaPasta(s.resumo.pasta) === chave);
    const conteudo = pastas.get(c.pasta);
    if (!pareceAvulsa(c.pasta) || emUso || !conteudo) {
      return { id, pasta: c.pasta, pastaApagada: false, pastaComArquivos: false };
    }
    if (conteudo.arquivos > 0 && !apagarPasta) {
      return { id, pasta: c.pasta, pastaApagada: false, pastaComArquivos: true };
    }
    pastas.delete(c.pasta);
    return { id, pasta: c.pasta, pastaApagada: true, pastaComArquivos: false };
  }

  function emitir(s: Simulada, texto: string) {
    const dados = cod.encode(texto);
    const msg = new Uint8Array(9 + dados.length);
    new DataView(msg.buffer).setBigUint64(0, BigInt(s.fim), true);
    msg.set(dados, 9);
    s.saida.push(dados);
    s.fim += dados.length;
    s.resumo.fim = s.fim;
    s.destino?.(msg.buffer);
  }
  const prompt = (s: Simulada) => emitir(s, "\x1b[32mvoce@navegador\x1b[0m:~$ ");

  /**
   * Uma mensagem para o agente simulado. A primeira grava a conversa (como o
   * OwCLI, que só a lista depois dela); "escreva …" põe 12 arquivos na pasta,
   * para o excluir ter o que perguntar.
   */
  function responderComoAgente(s: Simulada, texto: string) {
    let c = conversas.find((x) => x.id === s.conversa);
    if (!c) {
      c = {
        id: crypto.randomUUID(),
        titulo: texto,
        renomeada: false,
        pasta: s.resumo.pasta,
        modelo: s.modelo,
        atualizadaEm: Math.floor(Date.now() / 1000),
        arquivada: false,
      };
      conversas.push(c);
      s.conversa = c.id;
    }
    c.atualizadaEm = Math.floor(Date.now() / 1000);
    if (/^escreva\b/i.test(texto)) {
      const atual = pastas.get(s.resumo.pasta) ?? { arquivos: 0, bytes: 0 };
      pastas.set(s.resumo.pasta, { arquivos: atual.arquivos + 12, bytes: atual.bytes + 3_565_158 });
      emitir(s, "• escrevi 12 arquivos.\r\n");
    } else {
      emitir(s, "• entendido.\r\n");
    }
  }

  function nova(titulo: string, tipo: TipoSessao, pasta: string): Simulada {
    const id = proximo++;
    const s: Simulada = {
      resumo: {
        id,
        tipo,
        titulo,
        pasta,
        atencao: false,
        viva: true,
        codigoSaida: null,
        pid: null,
        criadaEmMs: Date.now(),
        fim: 0,
      },
      saida: [],
      fim: 0,
      linha: "",
      destino: null,
      conversa: null,
      modelo: null,
    };
    sessoes.set(id, s);
    return s;
  }

  return {
    listar: async () => [...sessoes.values()].map((s) => ({ ...s.resumo })),
    async abrirOwcli(opcoes) {
      // Como o backend: sem pasta, uma avulsa nova; ao retomar, a avulsa que
      // sumiu é recriada e qualquer outra é erro.
      let pasta = opcoes.pasta?.trim() || null;
      if (pasta && !existe(pasta)) {
        if (!opcoes.retomar || !pareceAvulsa(pasta)) {
          throw opcoes.retomar
            ? `owcli-pasta-sumiu: a pasta ${pasta} não existe mais; recrie-a ou exclua a conversa.`
            : `a pasta ${pasta} não existe`;
        }
      }
      if (!pasta) pasta = `${RAIZ}/${idAvulso()}`;
      if (pareceAvulsa(pasta) && !pastas.has(pasta)) pastas.set(pasta, { arquivos: 0, bytes: 0 });
      const s = nova("OwCLI", { kind: "owCli" }, pasta);
      s.conversa = opcoes.retomar ?? null;
      s.modelo = opcoes.modelo ?? null;
      // `__owcliBancoOcupado`: a próxima aba morre na abertura como o OwCLI
      // quando outro processo segura os bancos da casa.
      const g = globalThis as { __owcliBancoOcupado?: boolean };
      if (g.__owcliBancoOcupado) {
        g.__owcliBancoOcupado = false;
        emitir(s, "Codex couldn't start because its local database appears to be damaged.\r\n");
        const id = s.resumo.id;
        window.setTimeout(() => {
          s.resumo.viva = false;
          s.resumo.codigoSaida = 1;
          aviso?.(id, { kind: "saiu", codigo: 1 });
        }, 100);
        return id;
      }
      emitir(s, "\x1b[2m>_\x1b[0m \x1b[1mOwCLI\x1b[0m \x1b[2m(v0.157.1)\x1b[0m\r\n\r\n");
      if (opcoes.retomar) emitir(s, `retomando ${opcoes.retomar}\r\n`);
      emitir(s, `modelo: ${opcoes.modelo ?? "padrão"}\r\n`);
      emitir(s, `aprovação: ${opcoes.aprovacao} · sandbox: ${opcoes.sandbox}\r\n\r\n› `);
      return s.resumo.id;
    },
    async reparar(id) {
      const s = sessoes.get(id);
      if (!s || !s.saida.some((b) => new TextDecoder().decode(b).includes("local database"))) {
        return null;
      }
      return { integros: ["state_5.sqlite", "memories_1.sqlite"], quarentena: [], falhas: [] };
    },
    historico: async () =>
      [...conversas].sort((a, b) => b.atualizadaEm - a.atualizadaEm).map((c) => ({ ...c })),
    projetos: async () =>
      [...projetos].sort(porNome).map((p) => ({ ...p, pastaExiste: existe(p.pasta) })),
    async criarProjeto(nome, pasta) {
      const n = nomeDoProjeto(nome);
      let caminho = pasta?.trim() || null;
      if (caminho) {
        if (!existe(caminho)) throw `owcli-projeto-pasta/inexistente: a pasta ${caminho} não existe.`;
        const chave = chaveDaPasta(caminho);
        if (chave === PESSOAL || PESSOAL.startsWith(`${chave}/`) || chave === "/") {
          throw "owcli-projeto-pasta/pessoal: a pasta pessoal (ou uma que a contém) não pode ser a pasta de um projeto.";
        }
        if (chave === RAIZ || (chave.startsWith(`${RAIZ}/`) && !chave.startsWith(`${RAIZ}/projetos/`))) {
          throw `owcli-projeto-pasta/avulsas: dentro de ${RAIZ} só as pastas de projetos/ podem ser de projeto; as outras são das conversas avulsas.`;
        }
        const dono = projetos.find((p) => chaveDaPasta(p.pasta) === chave);
        if (dono) throw `owcli-projeto-pasta/de-outro: a pasta ${caminho} já é do projeto "${dono.nome}".`;
      } else {
        const base = `${RAIZ}/projetos/${slugDoProjeto(n)}`;
        let k = 1;
        const ocupada = (c: string) => pastas.has(c) || projetos.some((p) => p.pasta === c);
        while (ocupada(k === 1 ? base : `${base}-${k}`)) k++;
        caminho = k === 1 ? base : `${base}-${k}`;
        pastas.set(caminho, { arquivos: 0, bytes: 0 });
      }
      const p: ProjetoOwcli = {
        id: Math.random().toString(16).slice(2, 18).padEnd(16, "0"),
        nome: n,
        pasta: caminho,
        criadoEm: Math.floor(Date.now() / 1000),
        pastaExiste: true,
      };
      projetos.push(p);
      return { ...p };
    },
    async renomearProjeto(id, nome) {
      const p = projetos.find((x) => x.id === id);
      if (!p) throw "owcli-projeto-inexistente: este projeto não existe mais.";
      p.nome = nomeDoProjeto(nome);
    },
    async removerProjeto(id) {
      const i = projetos.findIndex((x) => x.id === id);
      if (i >= 0) projetos.splice(i, 1);
    },
    async arquivar(id) {
      const c = conversas.find((x) => x.id === id);
      if (!c) throw "owcli-conversa-inexistente: esta conversa não existe mais.";
      if (aberta(c)) {
        throw "owcli-aba-aberta: esta conversa está aberta numa aba; feche a aba antes de excluí-la.";
      }
      conversas.splice(conversas.indexOf(c), 1);
      arquivadas.set(id, { ...c, arquivada: true });
      pendentes.add(id);
    },
    async desarquivar(id) {
      // Como o backend: sai das pendentes antes de pedir a volta. O teste liga
      // `__owcliFalhaAoDesfazer` para a volta falhar.
      const c = arquivadas.get(id);
      pendentes.delete(id);
      if ((globalThis as { __owcliFalhaAoDesfazer?: boolean }).__owcliFalhaAoDesfazer) {
        throw "o OwCLI não respondeu a tempo";
      }
      if (!c) return null;
      arquivadas.delete(id);
      const volta = { ...c, arquivada: false };
      conversas.push(volta);
      return { ...volta };
    },
    async excluir(id, apagarPasta) {
      const c = arquivadas.get(id) ?? conversas.find((x) => x.id === id);
      if (c && aberta(c)) {
        throw "owcli-aba-aberta: esta conversa está aberta numa aba; feche a aba antes de excluí-la.";
      }
      return excluirJa(id, apagarPasta);
    },
    async resumoDaPasta(caminho) {
      // Como o backend: só a avulsa é contada.
      const conteudo = existe(caminho) ? pastas.get(caminho) : undefined;
      if (!conteudo || !pareceAvulsa(caminho)) return { arquivos: 0, bytes: 0, avulsa: false };
      return { ...conteudo, avulsa: true };
    },
    concluirExclusoesPendentes: async () => [...pendentes].map((id) => excluirJa(id, false)),
    // Os testes do agente ligam estes antes de a página carregar:
    // `__owcliSemSuporte` (sem pacote para a máquina), `__owcliNaoInstalado`
    // (pede a instalação) e `__owcliFalhaAoInstalar` (a instalação falha).
    statusDoAgente: async () => agenteSimulado(),
    async instalarAgente() {
      const g = globalThis as { __owcliNaoInstalado?: boolean; __owcliFalhaAoInstalar?: boolean };
      const total = 98_000_000;
      const passo = (ev: EventoDoRuntime) => instalando?.(ev);
      passo({ kind: "phase", phase: "download" });
      for (const parte of [0.25, 0.6, 1]) {
        await new Promise((r) => setTimeout(r, 150));
        passo({ kind: "progress", receivedBytes: Math.round(total * parte), totalBytes: total });
      }
      if (g.__owcliFalhaAoInstalar) {
        const message = "verificação do OwCLI falhou: sha256 não confere";
        passo({ kind: "failed", message });
        throw message;
      }
      for (const phase of ["verifying", "extracting", "checking"] as const) {
        await new Promise((r) => setTimeout(r, 100));
        passo({ kind: "phase", phase });
      }
      g.__owcliNaoInstalado = false;
      passo({ kind: "phase", phase: "installed" });
      return agenteSimulado();
    },
    async aoInstalar(f) {
      instalando = f;
      return () => (instalando = null);
    },
    async modelos() {
      // O teste do "escolha o cérebro" liga isto antes de a página carregar.
      const semModelos = (window as { __owcliSemModelos?: boolean }).__owcliSemModelos;
      return {
        modelos: semModelos
          ? []
          : [
              { id: "local:Qwen3-Coder-30B", nome: "Qwen3-Coder-30B", fonte: "OpenWeights (local)" },
              { id: "local:Qwen3-8B", nome: "Qwen3-8B", fonte: "OpenWeights (local)" },
              { id: "openrouter:qwen/qwen3-coder", nome: "qwen/qwen3-coder", fonte: "OpenRouter" },
            ],
        fontes: {
          localModels: 2,
          serverRunning: !semModelos,
          openrouterKey: !semModelos,
          openrouterFavorites: semModelos ? 0 : 1,
          ninerouterInstalled: false,
          ninerouterRunning: false,
        },
      };
    },
    async renomear(id, nome) {
      const c = conversas.find((x) => x.id === id);
      if (c) Object.assign(c, { titulo: nome.trim(), renomeada: true });
    },
    async abrirShell() {
      const s = nova("bash", { kind: "shell" }, "~");
      prompt(s);
      return s.resumo.id;
    },
    async anexar(id, desde, onBloco) {
      const s = sessoes.get(id);
      if (!s) return false;
      s.destino = onBloco;
      const tudo = new Uint8Array(s.saida.reduce((n, p) => n + p.length, 0));
      let pos = 0;
      for (const p of s.saida) {
        tudo.set(p, pos);
        pos += p.length;
      }
      const de = Math.min(desde ?? 0, tudo.length);
      const msg = new Uint8Array(9 + tudo.length - de);
      new DataView(msg.buffer).setBigUint64(0, BigInt(de), true);
      msg.set(tudo.subarray(de), 9);
      onBloco(msg.buffer);
      return true;
    },
    async escrever(id, dados) {
      const s = sessoes.get(id);
      if (!s) return;
      for (const c of dados) {
        if (c === "\r") {
          emitir(s, "\r\n");
          const [cmd, ...resto] = s.linha.trim().split(/\s+/);
          if (cmd === "echo") emitir(s, `${resto.join(" ")}\r\n`);
          else if (cmd === "avisar") {
            // Como o agente pedindo aprovação (OSC 9), um pouco depois.
            window.setTimeout(() => aviso?.(id, { kind: "atencao", texto: resto.join(" ") }), 300);
          }
          else if (cmd === "exit") {
            s.resumo.viva = false;
            aviso?.(id, { kind: "saiu", codigo: 0 });
            return;
          } else if (cmd && s.resumo.tipo.kind === "owCli") {
            responderComoAgente(s, s.linha.trim());
          } else if (cmd) emitir(s, `${cmd}: comando não simulado no navegador\r\n`);
          s.linha = "";
          if (s.resumo.tipo.kind === "owCli") emitir(s, "› ");
          else prompt(s);
        } else if (c === "\x7f") {
          if (s.linha) {
            s.linha = s.linha.slice(0, -1);
            emitir(s, "\b \b");
          }
        } else if (c >= " ") {
          s.linha += c;
          emitir(s, c);
        }
      }
    },
    async redimensionar() {},
    async confirmar() {},
    async fechar(id) {
      sessoes.delete(id);
    },
    async visto(id) {
      const s = sessoes.get(id);
      if (s) s.resumo.atencao = false;
    },
    async aoAvisar(f) {
      aviso = f;
      return () => {
        aviso = null;
      };
    },
  };
}

const backend: Backend = isTauri ? backendTauri : backendSimulado();
