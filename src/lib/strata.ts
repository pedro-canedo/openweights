// O Strata: motor de modelos MoE grandes (Qwen3.8-Flash-Next, Qwen4-35B-A3B,
// Inkling 2, Hy4-Flash…) que reparte o modelo entre a placa, a RAM e o SSD.
//
// Store fora do React, como `prism.ts`: o download começa no Descobrir e o
// progresso aparece no chat, na biblioteca e nas Configurações. Uma única
// assinatura dos eventos `strata://*` alimenta todo mundo.
//
// A pessoa não vê "Control", "pack" nem "run config": vê "preparar o Strata"
// (uma vez), "baixar o modelo" e "carregar o modelo".

import i18next from "i18next";
import { invoke, listen } from "./tauri";

// ------------------------------------------------------------------ tipos ---

export type EstadoDoServidor =
  | { kind: "carregando"; segundos: number; etapa: string | null }
  | { kind: "pronto" }
  | { kind: "falhou"; motivo: string };

export interface ServidorView {
  modelo: string;
  url: string;
  porta: number;
  /** A chave do servidor, estável entre subidas: para ligar outro programa. */
  chave: string;
  estado: EstadoDoServidor;
}

export interface StrataEstado {
  suportado: boolean;
  plataforma: string | null;
  instalado: boolean;
  versao: string | null;
  motor: boolean;
  baixando: boolean;
  servidor: ServidorView | null;
  autoUpdate: boolean;
  pastaDeDados: string;
}

export interface Tamanho {
  /** O nome que o Strata dá ao tamanho (`SQ-10`): é o que se pede. */
  model: string;
  /** O id do modelo instalado (`inkling-2-mini-sq-10`). */
  id: string;
  about: string;
  download_gb: number | null;
  ram_needed_gb: number | null;
  experimental: boolean;
  images: boolean;
  /** `fits`, `may run slower` ou outra frase do Strata. */
  on_this_pc: string | null;
  installed: boolean;
  /**
   * O detalhe de cada família (`qwen4`, `inkling`, `hy4`, `ling32`…) vem
   * num objeto com o nome dela: é onde estão `recommended` e `warnings`.
   */
  [familia: string]: unknown;
}

/** O que o Strata decidiu para este tamanho nesta máquina, quando diz. */
export interface Recomendacao {
  recomendado: boolean;
  avisos: string[];
}

/** Lê `recommended`/`warnings` do objeto da família, seja qual for o nome. */
export function recomendacao(t: Record<string, unknown>): Recomendacao | null {
  for (const v of Object.values(t)) {
    if (v && typeof v === "object" && !Array.isArray(v) && "recommended" in v) {
      const d = v as { recommended?: unknown; warnings?: unknown };
      const avisos = Array.isArray(d.warnings) ? d.warnings.filter((w): w is string => typeof w === "string" && !!w) : [];
      return { recomendado: d.recommended === true, avisos };
    }
  }
  return null;
}

export interface Familia {
  family: string;
  title: string;
  about: string;
  experimental: boolean;
  images: boolean;
  sizes: Tamanho[];
}

export interface Catalogo {
  families: Familia[];
  contexts: number[];
}

export interface Pedido {
  familia: string;
  modelo: string;
  contexto?: number | null;
}

export interface Plano {
  summary?: string;
  plan?: {
    title: string;
    download_gb: number;
    download_left_gb?: number;
    disk_free_gb?: number;
    disk_needed_gb?: number;
    disk_short?: string | null;
    already_installed?: boolean;
    takes?: string;
    context?: number;
    images?: string;
    license?: string;
  };
}

export interface Andamento {
  running: boolean;
  family: string;
  model: string;
  step: string;
  label: string;
  phase: string;
  result: string;
  download: { done_gb: number; total_gb: number; percent: number } | null;
  last_lines: string[];
  percentual: number;
}

export interface ModeloInstalado {
  id: string;
  contexto: number | null;
  imagens: boolean;
}

export type EventoDePreparo =
  | { kind: "fase"; fase: string; mensagem: string }
  | { kind: "progresso"; rotulo: string; feitos: number; total: number };

export interface Verificacao {
  ok: boolean;
  engine: Record<string, unknown>;
  control: Record<string, unknown>;
  hardware: Record<string, unknown>;
}

// ---------------------------------------------------------------- chamadas ---

export const strataEstado = () => invoke<StrataEstado>("strata_estado");
export const strataPreparar = () => invoke<StrataEstado>("strata_preparar");
export const strataCatalogo = () => invoke<Catalogo>("strata_catalogo");
export const strataInstalados = () => invoke<ModeloInstalado[]>("strata_instalados");
export const strataPlano = (pedido: Pedido) => invoke<Plano>("strata_plano", { pedido });
export const strataBaixar = (pedido: Pedido) => invoke<unknown>("strata_baixar", { pedido });
export const strataAndamento = () => invoke<Andamento | null>("strata_andamento");
export const strataCancelar = () => invoke<void>("strata_cancelar");
export const strataServir = (modelo: string) => invoke<ServidorView>("strata_servir", { modelo });
export const strataParar = () => invoke<void>("strata_parar");
export const strataLog = () => invoke<string[]>("strata_log");
export const strataRemover = (modelo: string, confirmar: boolean) =>
  invoke<Record<string, unknown>>("strata_remover", { modelo, confirmar });
export const strataVerificarAtualizacao = () => invoke<Verificacao>("strata_verificar_atualizacao");
export const strataAtualizar = () => invoke<StrataEstado>("strata_atualizar");
export const strataAutoUpdate = (ligado: boolean) => invoke<void>("strata_auto_update", { ligado });
export const strataDesinstalar = (modelos: boolean) =>
  invoke<void>("strata_desinstalar", { modelos });

// ------------------------------------------------------------ vereditos ---

export type Cabe = "recomendado" | "cabe" | "maisLento" | "semDado";

/**
 * O veredito do Strata para esta máquina. O `on_this_pc` diz "fits" (cabe na
 * placa mais a RAM) ou "may run slower" (parte vem do SSD) — lendo do SSD
 * tudo roda, então ele nunca diz "não cabe". O objeto da família diz mais:
 * qual tamanho a regra de memória dele recomenda, e avisos como "Balanced is
 * bigger than this PC's memory suits". Aviso vale mais que o "fits": um
 * tamanho que cabe mas que o próprio Strata desaconselha não leva "Cabe".
 */
export function cabe(t: Pick<Tamanho, "on_this_pc"> & Record<string, unknown>): Cabe {
  const r = recomendacao(t);
  const f = (t.on_this_pc || "").toLowerCase();
  if (r && r.avisos.length > 0) return "maisLento";
  if (r?.recomendado) return "recomendado";
  if (f === "fits") return "cabe";
  if (f) return "maisLento";
  return "semDado";
}

/** Famílias com o que cabe primeiro; dentro delas, o menor download primeiro. */
export function ordenarCatalogo(c: Catalogo): Familia[] {
  const peso: Record<Cabe, number> = { recomendado: 0, cabe: 0, maisLento: 1, semDado: 2 };
  const melhor = (f: Familia) => Math.min(...f.sizes.map((s) => peso[cabe(s)]), 3);
  return [...c.families]
    .map((f) => ({
      ...f,
      sizes: [...f.sizes].sort(
        (a, b) => peso[cabe(a)] - peso[cabe(b)] || (a.download_gb ?? 1e9) - (b.download_gb ?? 1e9),
      ),
    }))
    .sort((a, b) => melhor(a) - melhor(b) || Number(a.experimental) - Number(b.experimental));
}

/**
 * O tamanho que o app sugere numa família: o que o Strata recomenda para
 * esta máquina; sem recomendação, o maior que cabe; senão, o menor.
 */
export function tamanhoSugerido(f: Familia): Tamanho | null {
  const indicado = f.sizes.find((s) => cabe(s) === "recomendado" && !s.experimental);
  if (indicado) return indicado;
  const cabem = f.sizes.filter((s) => cabe(s) === "cabe" && !s.experimental);
  if (cabem.length > 0) {
    return [...cabem].sort((a, b) => (b.download_gb ?? 0) - (a.download_gb ?? 0))[0];
  }
  return [...f.sizes].sort((a, b) => (a.download_gb ?? 1e9) - (b.download_gb ?? 1e9))[0] ?? null;
}

/** Segundos em "1 min 05 s" / "42 s". */
export function duracao(segundos: number): string {
  if (segundos < 60) return `${segundos} s`;
  const m = Math.floor(segundos / 60);
  const s = segundos % 60;
  return `${m} min ${String(s).padStart(2, "0")} s`;
}

// ---------------------------------------------------------------- store ---

export interface StrataSnapshot {
  estado: StrataEstado | null;
  /** Preparando o Strata (programa e motor): o último evento. */
  preparo: EventoDePreparo | null;
  preparando: boolean;
  download: Andamento | null;
  /** O que está sendo baixado (para a tela saber qual cartão anima). */
  baixando: Pedido | null;
  /** O id do modelo que "Baixar e conversar" pediu: o chat abre com ele. */
  alvo: { familia: string; modelo: string; id: string } | null;
  servidor: ServidorView | null;
  erro: string | null;
  /** Velocidade do download, em MB/s, quando dá para medir. */
  mbps: number | null;
  /** O download não anda há {@link PRAZO_SEM_AVANCO_MS}. */
  semAvanco: boolean;
}

/**
 * Quanto tempo sem um byte novo até a tela dizer que o download parou. O
 * próprio Strata só desiste depois de 5 minutos sem nada (`DL_ROUNDS`), e a
 * pessoa não deve ficar olhando um 0% esse tempo todo sem saber.
 */
export const PRAZO_SEM_AVANCO_MS = 3 * 60_000;

export interface Ritmo {
  gb: number;
  em: number;
  mbps: number | null;
  semAvanco: boolean;
}

/**
 * O ritmo do download a cada andamento: velocidade média desde o último
 * avanço (suavizada) e se ele está parado há tempo demais.
 */
export function avaliarRitmo(antes: Ritmo | null, gb: number, agora: number): Ritmo {
  if (!antes || gb < antes.gb) return { gb, em: agora, mbps: null, semAvanco: false };
  if (gb > antes.gb + 0.0005) {
    const segundos = Math.max((agora - antes.em) / 1000, 0.001);
    const medida = ((gb - antes.gb) * 1000) / segundos;
    const mbps = antes.mbps == null ? medida : antes.mbps * 0.6 + medida * 0.4;
    return { gb, em: agora, mbps, semAvanco: false };
  }
  return { ...antes, semAvanco: agora - antes.em >= PRAZO_SEM_AVANCO_MS };
}

/**
 * Só a fase de download tem ritmo. Na conferência (SHA-256, `verify`) o
 * Strata reusa a mesma contagem de GB para o que já foi lido, e um modelo
 * grande passa de 3 minutos nisso: não é download parado nem velocidade de
 * rede.
 */
export function medeORitmo(a: Andamento): boolean {
  return a.download != null && a.phase === "download";
}

let ritmo: Ritmo | null = null;

let snap: StrataSnapshot = {
  estado: null,
  preparo: null,
  preparando: false,
  download: null,
  baixando: null,
  alvo: null,
  servidor: null,
  erro: null,
  mbps: null,
  semAvanco: false,
};

/**
 * Um download do Strata terminou. `id` é o do modelo, quando se sabe;
 * `falha`, o motivo quando não terminou bem (cancelar não conta).
 */
export type FimDoDownload = { id: string | null; familia: string; modelo: string; falha?: string };
const aoTerminar = new Set<(f: FimDoDownload) => void>();

/**
 * Avisa quando um download do Strata termina bem, de qualquer tela — leva 10
 * a 90 minutos, e ninguém fica olhando o Descobrir esse tempo todo.
 */
export function aoConcluirStrata(f: (fim: FimDoDownload) => void): () => void {
  assinar();
  aoTerminar.add(f);
  return () => aoTerminar.delete(f);
}

function terminou(a: Andamento | null) {
  const alvo = snap.alvo;
  const avisar = (fim: FimDoDownload) => {
    for (const f of aoTerminar) f(fim);
  };
  if (!a) {
    // O acompanhamento parou sem o fim do job (ilegível ou sumiu), talvez
    // antes do primeiro evento: a barra não pode ficar presa em nenhum caso.
    const d = snap.download;
    if (d?.running) mudar({ download: { ...d, running: false, result: "lost" } });
    const falha = i18next.t("strata.downloadLost");
    mudar({ erro: falha });
    if (alvo || d) avisar({ id: null, familia: d?.family ?? alvo?.familia ?? "", modelo: d?.model ?? alvo?.modelo ?? "", falha });
  } else if (a.result === "installed") {
    const id = alvo && alvo.familia === a.family && alvo.modelo === a.model ? alvo.id : null;
    avisar({ id, familia: a.family, modelo: a.model });
  } else if (a.result !== "stopped") {
    const detalhe = a.last_lines?.filter(Boolean).slice(-1)[0];
    const falha = i18next.t("strata.downloadFailed", { motivo: detalhe || a.result || a.step });
    mudar({ erro: falha });
    avisar({ id: null, familia: a.family, modelo: a.model, falha });
  }
  ritmo = null;
  mudar({ baixando: null, alvo: null, mbps: null, semAvanco: false });
  void atualizarEstado();
}
const ouvintes = new Set<() => void>();
let assinado = false;

function mudar(parcial: Partial<StrataSnapshot>) {
  snap = { ...snap, ...parcial };
  for (const f of ouvintes) f();
}

function assinar() {
  if (assinado) return;
  assinado = true;
  void listen<EventoDePreparo>("strata://preparo", (ev) => mudar({ preparo: ev }));
  void listen<Andamento | null>("strata://download", (a) => {
    if (a && medeORitmo(a) && a.download) {
      ritmo = avaliarRitmo(ritmo, a.download.done_gb, Date.now());
      mudar({ download: a, mbps: ritmo.mbps, semAvanco: ritmo.semAvanco });
    } else if (a) {
      ritmo = null;
      mudar({ download: a, mbps: null, semAvanco: false });
    }
    if (!a || !a.running) terminou(a);
  });
  void listen<ServidorView | null>("strata://servidor", (s) => mudar({ servidor: s }));
}

export function subscribeStrata(f: () => void): () => void {
  assinar();
  ouvintes.add(f);
  if (!snap.estado) void atualizarEstado();
  return () => ouvintes.delete(f);
}

export const getStrataSnapshot = () => snap;

export async function atualizarEstado(): Promise<StrataEstado | null> {
  try {
    const estado = await strataEstado();
    mudar({ estado, servidor: estado.servidor });
    return estado;
  } catch {
    return null;
  }
}

function mensagem(e: unknown): string {
  return e instanceof Error ? e.message : typeof e === "string" ? e : String(e);
}

/** Prepara o Strata (programa e motor da placa), uma vez só. */
export async function preparar(): Promise<boolean> {
  if (snap.preparando) return false;
  mudar({ preparando: true, erro: null, preparo: null });
  try {
    const estado = await strataPreparar();
    mudar({ estado, preparando: false, preparo: null });
    return true;
  } catch (e) {
    mudar({ preparando: false, erro: mensagem(e) });
    return false;
  }
}

/** "Baixar e conversar": prepara se preciso e começa o download. */
export async function baixar(pedido: Pedido, id?: string): Promise<boolean> {
  mudar({
    baixando: pedido,
    alvo: id ? { ...pedido, id } : null,
    erro: null,
    download: null,
    preparando: true,
  });
  try {
    await strataBaixar(pedido);
    mudar({ preparando: false });
    await atualizarEstado();
    return true;
  } catch (e) {
    mudar({ baixando: null, alvo: null, preparando: false, erro: mensagem(e) });
    return false;
  }
}

/**
 * O que está baixando agora: o pedido desta sessão ou, depois de reabrir o
 * app no meio de um download, o que o andamento do Strata diz.
 */
export function emAndamento(s: StrataSnapshot): Pedido | null {
  if (s.baixando) return s.baixando;
  if (s.download?.running) return { familia: s.download.family, modelo: s.download.model };
  return null;
}

export async function cancelar(): Promise<void> {
  try {
    await strataCancelar();
  } finally {
    ritmo = null;
    mudar({ baixando: null, alvo: null, mbps: null, semAvanco: false });
    await atualizarEstado();
  }
}

/**
 * Download parado: para o job e começa de novo. O Strata continua do que já
 * chegou (os pedaços prontos ficam no `.part.chunks`).
 */
export async function tentarDeNovo(): Promise<boolean> {
  const pedido = emAndamento(snap);
  const id = snap.alvo?.id;
  if (!pedido) return false;
  await cancelar();
  return baixar(pedido, id);
}

/**
 * Sobe o modelo e espera carregar. Quem chama é o chat (`ensureEndpoint`):
 * os eventos `strata://servidor` mostram a carga enquanto isto espera.
 */
export async function servir(modelo: string): Promise<ServidorView> {
  const v = await strataServir(modelo);
  mudar({ servidor: v });
  return v;
}

export async function parar(): Promise<void> {
  await strataParar();
  mudar({ servidor: null });
  await atualizarEstado();
}

/**
 * Erros do chat que o cartão do Strata explica: todo erro do backend sobre
 * ele cita o nome ("O Strata não carregou o modelo: …", "o Strata não está no
 * ar").
 */
export function isStrataError(err: unknown): boolean {
  return /\bStrata\b/.test(mensagem(err));
}

/**
 * O erro de uma conversa com um modelo do Strata, marcado como dele. Um
 * "Failed to fetch" cru cairia no cartão do llama.cpp ("Abrir o Servidor
 * Local"), que não ajuda quem está no Strata; marcado, vai para o cartão do
 * Strata, com o log.
 */
export function erroDoStrata(texto: string, provedor: string): string {
  if (provedor !== "strata" || /\bStrata\b/.test(texto)) return texto;
  return `Strata: ${texto}`;
}
