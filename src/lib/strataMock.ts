// O Strata simulado, para a UI no navegador e os testes e2e: preparar,
// baixar (com progresso), carregar e falhar, sem Python, placa nem rede.
//
// `globalThis.__owStrata` deixa um teste começar de outro ponto:
// `{ instalado: true, modelos: ["inkling-2-mini-sq-10"] }`, `{ suportado:
// false }`, `{ falhaAoCarregar: "sem VRAM" }`, `{ falhaNoDownload: "…" }`,
// `{ retomando: { familia, modelo } }` (o app reabriu no meio de um
// download), `{ passoMs: 600 }` (download mais lento) e `{ travarEm: 40 }`
// (o download para de andar nos 40% e só anda de novo depois de "Tentar de
// novo", como um download preso do Strata).

type Ouvinte = (payload: unknown) => void;

interface Config {
  suportado?: boolean;
  instalado?: boolean;
  modelos?: string[];
  falhaAoCarregar?: string;
  falhaNoDownload?: string;
  retomando?: { familia: string; modelo: string };
  passoMs?: number;
  travarEm?: number;
}

const cfg: Config = (globalThis as { __owStrata?: Config }).__owStrata ?? {};

const ouvintes = new Map<string, Set<Ouvinte>>();
const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

let instalado = cfg.instalado ?? false;
let motor = cfg.instalado ?? false;
let modelos = new Set<string>(cfg.modelos ?? []);
let servidor: { modelo: string; porta: number } | null = null;
let jaTravou = false;
let baixando = false;
let autoUpdate = true;

function emitir(evento: string, payload: unknown) {
  for (const f of ouvintes.get(evento) ?? []) f(payload);
}

export function ouvirStrata(evento: string, f: Ouvinte): () => void {
  if (!ouvintes.has(evento)) ouvintes.set(evento, new Set());
  ouvintes.get(evento)!.add(f);
  return () => ouvintes.get(evento)?.delete(f);
}

const catalogo = {
  contexts: [32768, 65536, 131072],
  families: [
    {
      family: "inkling-2-mini",
      title: "Inkling 2 Mini",
      about: "Thinking Machines' 2-trillion-parameter-class mixture of experts, distilled; reads pictures.",
      experimental: false,
      images: true,
      sizes: [
        { model: "SQ-10", id: "inkling-2-mini-sq-10", about: "the smallest build", download_gb: 11.7, ram_needed_gb: 14, experimental: false, images: true, on_this_pc: "fits", installed: false, inkling: { recommended: false } },
        { model: "SQ-15", id: "inkling-2-mini-sq-15", about: "balanced", download_gb: 15.5, ram_needed_gb: 18, experimental: false, images: true, on_this_pc: "fits", installed: false, inkling: { recommended: true } },
        { model: "SQ-20", id: "inkling-2-mini-sq-20", about: "closest to the full model", download_gb: 20.6, ram_needed_gb: 24, experimental: false, images: true, on_this_pc: "may run slower", installed: false, inkling: { recommended: false } },
      ],
    },
    {
      family: "qwen4-35b-a3b",
      title: "Qwen4-35B-A3B",
      about: "Alibaba's 35B mixture of experts with 3B active: fast on a mid-range card.",
      experimental: false,
      images: false,
      sizes: [
        { model: "Compact", id: "qwen4-35b-a3b-compact", about: "", download_gb: 38.3, ram_needed_gb: 40, experimental: false, images: false, on_this_pc: "fits", installed: false, qwen4: { recommended: true, warnings: [] } },
        { model: "Ultra", id: "qwen4-35b-a3b-ultra", about: "", download_gb: 50.7, ram_needed_gb: 56, experimental: false, images: false, on_this_pc: "fits", installed: false, qwen4: { recommended: false, warnings: ["Ultra is bigger than this PC's memory suits (the rule recommends Compact)."] } },
      ],
    },
    {
      family: "qwen",
      title: "Qwen3.8-Flash-Next",
      about: "The flagship: 400B parameters spread over the card, the RAM and the SSD.",
      experimental: false,
      images: false,
      sizes: [
        { model: "IQ3_S", id: "iq3_s", about: "", download_gb: 83.6, ram_needed_gb: 88, experimental: false, images: false, on_this_pc: "may run slower", installed: false },
      ],
    },
  ],
};

function estado() {
  return {
    suportado: cfg.suportado ?? true,
    plataforma: cfg.suportado === false ? null : "windows-x86_64",
    instalado,
    versao: instalado ? "0.1.80" : null,
    motor,
    baixando,
    servidor: servidor
      ? { modelo: servidor.modelo, url: `http://127.0.0.1:${servidor.porta}/v1`, porta: servidor.porta, chave: "ow-strata-mock", estado: { kind: "pronto" } }
      : null,
    autoUpdate,
    pastaDeDados: "C:/Users/voce/OpenWeights/models/Strata",
  };
}

function tamanho(pedido: { familia: string; modelo: string }) {
  const f = catalogo.families.find((x) => x.family === pedido.familia);
  return f?.sizes.find((s) => s.model === pedido.modelo) ?? null;
}

async function preparar(soOPrograma = false) {
  if (!instalado) {
    emitir("strata://preparo", { kind: "fase", fase: "feed", mensagem: "Reading the signed update feed" });
    for (let i = 1; i <= 4; i++) {
      await delay(120);
      emitir("strata://preparo", { kind: "progresso", rotulo: "Strata 0.1.80", feitos: i * 15_000_000, total: 60_000_000 });
    }
    instalado = true;
  }
  if (!motor && !soOPrograma) {
    for (let i = 1; i <= 4; i++) {
      await delay(120);
      emitir("strata://preparo", { kind: "progresso", rotulo: "engine 0.1.73 cuda13", feitos: i * 128_000_000, total: 513_000_000 });
    }
    motor = true;
  }
}

async function baixarModelo(pedido: { familia: string; modelo: string }) {
  const t = tamanho(pedido);
  if (!t) throw new Error(`model must be one of the family's sizes`);
  baixando = true;
  for (let p = 0; p <= 100; p += 20) {
    await delay(cfg.passoMs ?? 250);
    if (!baixando) {
      emitir("strata://download", { running: false, family: pedido.familia, model: pedido.modelo, step: "stopped", label: "", phase: "download", result: "stopped", download: null, last_lines: [], percentual: p });
      return;
    }
    if (cfg.travarEm != null && p === cfg.travarEm && !jaTravou) {
      jaTravou = true;
      // Preso: o andamento continua chegando, sempre com o mesmo número.
      while (baixando) {
        emitir("strata://download", {
          running: true, family: pedido.familia, model: pedido.modelo, step: `5/7: downloading ${pedido.modelo}`,
          label: "Downloading the model files", phase: "download", result: "running",
          download: { done_gb: ((t.download_gb ?? 0) * p) / 100, total_gb: t.download_gb ?? 0, percent: p },
          last_lines: ["Waiting for huggingface.co to answer (5 s so far) ..."], percentual: p,
        });
        await delay(2000);
      }
      emitir("strata://download", { running: false, family: pedido.familia, model: pedido.modelo, step: "stopped", label: "", phase: "download", result: "stopped", download: null, last_lines: [], percentual: p });
      return;
    }
    if (p === 100 && cfg.falhaNoDownload) {
      baixando = false;
      emitir("strata://download", {
        running: false, family: pedido.familia, model: pedido.modelo, step: "6/7: checking the files",
        label: "Checking the files", phase: "verify", result: "failed", download: null,
        last_lines: [cfg.falhaNoDownload], percentual: 100,
      });
      return;
    }
    if (p === 100) {
      // Como no Strata: o run config existe antes de o job dizer "installed".
      modelos.add(t.id);
      baixando = false;
    }
    emitir("strata://download", {
      running: p < 100,
      family: pedido.familia,
      model: pedido.modelo,
      step: p < 100 ? `5/7: downloading ${pedido.modelo}` : "done",
      label: p < 100 ? "Downloading the model files" : "All set",
      phase: p < 100 ? "download" : "done",
      result: p < 100 ? "running" : "installed",
      download: { done_gb: ((t.download_gb ?? 0) * p) / 100, total_gb: t.download_gb ?? 0, percent: p },
      last_lines: [],
      percentual: p,
    });
  }
}

// O app reabriu no meio de um download: o backend retoma o acompanhamento
// sozinho e os eventos voltam a chegar, sem ninguém ter clicado nada.
if (cfg.retomando) {
  instalado = true;
  motor = true;
  baixando = true;
  const r = cfg.retomando;
  setTimeout(() => void baixarModelo(r), 800);
}

export async function strataMockInvoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  const pedido = args?.pedido as { familia: string; modelo: string } | undefined;
  switch (cmd) {
    case "strata_estado":
      return estado();
    case "strata_preparar":
      await preparar();
      return estado();
    case "strata_catalogo":
      if (!instalado) await preparar(true);
      return {
        ...catalogo,
        families: catalogo.families.map((f) => ({
          ...f,
          sizes: f.sizes.map((s) => ({ ...s, installed: modelos.has(s.id) })),
        })),
      };
    case "strata_instalados":
      return [...modelos].map((id) => ({ id, contexto: 131072, imagens: id.startsWith("inkling") }));
    case "strata_plano": {
      const t = pedido ? tamanho(pedido) : null;
      return {
        summary: "Plan",
        plan: {
          title: t ? `${pedido!.familia} ${t.model}` : "",
          download_gb: t?.download_gb ?? 0,
          disk_free_gb: 420,
          disk_needed_gb: Math.ceil((t?.download_gb ?? 0) * 1.6),
          takes: "about 20-90 minutes, mostly the download; the PC stays usable",
          context: 131072,
          images: t?.images ? "yes" : "no",
          license: "the model's own license",
        },
      };
    }
    case "strata_baixar":
      if (!pedido) throw new Error("pedido");
      await preparar();
      void baixarModelo(pedido);
      return { summary: "started" };
    case "strata_andamento":
      return null;
    case "strata_cancelar":
      baixando = false;
      return undefined;
    case "strata_servir": {
      const modelo = String(args?.modelo ?? "");
      if (!modelos.has(modelo)) throw new Error(`O modelo ${modelo} não está instalado no Strata.`);
      const porta = 11780;
      for (let s = 0; s <= 2; s++) {
        emitir("strata://servidor", { modelo, url: `http://127.0.0.1:${porta}/v1`, porta, chave: "ow-strata-mock", estado: { kind: "carregando", segundos: s, etapa: "starting the engine: reading the model's weights" } });
        await delay(300);
      }
      if (cfg.falhaAoCarregar) {
        emitir("strata://servidor", null);
        throw new Error(`O Strata não carregou o modelo: ${cfg.falhaAoCarregar}`);
      }
      servidor = { modelo, porta };
      const v = { modelo, url: `http://127.0.0.1:${porta}/v1`, porta, chave: "ow-strata-mock", estado: { kind: "pronto" } };
      emitir("strata://servidor", v);
      return v;
    }
    case "strata_parar":
      servidor = null;
      emitir("strata://servidor", null);
      return undefined;
    case "strata_log":
      return ["loading the model (the first start takes a minute or two) ...", "ready: http://127.0.0.1:11780/v1"];
    case "strata_remover": {
      const modelo = String(args?.modelo ?? "");
      if (args?.confirmar) {
        modelos.delete(modelo);
        if (servidor?.modelo === modelo) servidor = null;
        return { summary: "removed" };
      }
      return { summary: `Plan: delete ${modelo} (11.1 GB). Nothing was done yet.`, plan: { model: modelo, gb: 11.1 } };
    }
    case "strata_verificar_atualizacao":
      return { ok: true, engine: { status: "current" }, control: { status: "current" }, hardware: { backend: "cuda" } };
    case "strata_atualizar":
      return estado();
    case "strata_auto_update":
      autoUpdate = Boolean(args?.ligado);
      return undefined;
    case "strata_desinstalar":
      instalado = false;
      motor = false;
      servidor = null;
      if (args?.modelos) modelos = new Set();
      return undefined;
    case "strata_status":
      return { summary: "", installed: { data_folder: "", models: [...modelos].map((model) => ({ model, config: `strata-${model}.json`, ready: true })) } };
    case "strata_examinar":
      return { summary: "no Strata model in this folder" };
    default:
      throw new Error(`comando não simulado no navegador: ${cmd}`);
  }
}
