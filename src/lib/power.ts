// Energia da GPU: leitura pelo NVML, escrita com permissão do sistema.

import { invoke, isTauri } from "./tauri";

export interface GpuPower {
  /** Índice no NVML — o mesmo que o `nvidia-smi -i` espera. */
  index: number;
  name: string;
  /** Limite em vigor agora, em watts. */
  limitW: number;
  /** O que a placa traz de fábrica. */
  defaultW: number | null;
  minW: number | null;
  maxW: number | null;
  /** Consumo instantâneo. */
  usageW: number | null;
}

export function gpuPowerStatus(): Promise<GpuPower[]> {
  if (!isTauri) {
    // Sem Tauri, um exemplo com a forma real — inclusive a placa do vídeo.
    return Promise.resolve([
      {
        index: 0,
        name: "NVIDIA GeForce RTX 3090",
        limitW: 370,
        defaultW: 370,
        minW: 100,
        maxW: 390,
        usageW: 243,
      },
    ]);
  }
  return invoke<GpuPower[]>("gpu_power_status");
}

/**
 * Aplica um limite. O driver só aceita de um processo elevado, então o
 * sistema pede confirmação — e o comando executado volta aqui para a tela
 * poder mostrá-lo: quem autoriza tem direito de saber o que autorizou.
 */
export function gpuPowerSet(index: number, watts: number): Promise<string> {
  if (!isTauri) return Promise.resolve(`nvidia-smi -i ${index} -pl ${watts}`);
  return invoke<string>("gpu_power_set", { index, watts });
}

// ---------------------------------------------------------------------------
// "Desativar P2 em CUDA": um perfil de aplicativo do driver NVIDIA com
// "CUDA - Force P2 State" desligado para o llama-server e o llama-bench. O
// driver é a fonte da verdade; o app só lembra que a pessoa ligou a opção.

/** Um executável coberto e onde o driver o põe. */
export interface GpuP2App {
  nome: string;
  /** Perfil que o driver aplica a ele; `null` = nenhum (vale o padrão). */
  perfil: string | null;
  perfilProprio: boolean;
  /** Valor em vigor (0 = P2 forçado desligado); `null` = padrão do driver. */
  p2: number | null;
  definidoNoPerfil: boolean;
}

export interface GpuP2Status {
  /** Há NVAPI com perfis de aplicativo (Windows com placa NVIDIA). */
  suportado: boolean;
  /** Todos os executáveis cobertos estão com o P2 forçado desligado. */
  p2Desligado: boolean;
  /** Nome do perfil que o app cria no driver. */
  perfil: string;
  /** O perfil do app existe no driver. */
  perfilProprio: boolean;
  apps: GpuP2App[];
  /** Erro ao ler o driver. */
  erro: string | null;
  /** A pessoa ligou a opção. */
  desejado: boolean;
  /** Ligou, mas o driver não tem mais (uma atualização de driver zera). */
  perdido: boolean;
}

/** O que `gpuP2Set` fez. */
export interface GpuP2Feito {
  desligado: boolean;
  perfil: string;
  apps: string[];
  /** Perfis de outros em que o ajuste foi gravado (e de onde sai ao desfazer). */
  alheios: string[];
  /** Precisou de administrador. */
  elevado: boolean;
  /** O comando que rodou elevado. */
  comando: string | null;
}

const PERFIL_P2 = "OpenWeights (llama.cpp)";
const APPS_P2 = ["llama-server.exe", "llama-bench.exe"];

/** O estado de exemplo fora do Tauri: alterna como o de verdade. */
let p2Exemplo = false;

function p2DeExemplo(): GpuP2Status {
  return {
    suportado: true,
    p2Desligado: p2Exemplo,
    perfil: PERFIL_P2,
    perfilProprio: p2Exemplo,
    apps: APPS_P2.map((nome) => ({
      nome,
      perfil: p2Exemplo ? PERFIL_P2 : null,
      perfilProprio: p2Exemplo,
      p2: p2Exemplo ? 0 : null,
      definidoNoPerfil: p2Exemplo,
    })),
    erro: null,
    desejado: p2Exemplo,
    perdido: false,
  };
}

export function gpuP2Status(): Promise<GpuP2Status> {
  if (!isTauri) return Promise.resolve(p2DeExemplo());
  return invoke<GpuP2Status>("gpu_p2_status");
}

/**
 * Desliga (`true`) ou restaura (`false`) o P2 forçado no driver. Pode pedir
 * administrador. Vale a partir do próximo início do servidor: quem chama
 * oferece reiniciar — este comando não reinicia nada.
 */
export function gpuP2Set(desligar: boolean): Promise<GpuP2Feito> {
  if (!isTauri) {
    p2Exemplo = desligar;
    return Promise.resolve({
      desligado: desligar,
      perfil: PERFIL_P2,
      apps: APPS_P2,
      alheios: [],
      elevado: true,
      comando: `openweights.exe --ow-drs-p2 ${desligar ? "off" : "on"}`,
    });
  }
  return invoke<GpuP2Feito>("gpu_p2_set", { desligar });
}

/** Os tipos de erro que o backend manda como `p2:<tipo>|<detalhe>`. */
export const TIPOS_ERRO_P2 = [
  "cancelado",
  "admin",
  "nao-confirmado",
  "nao-suportado",
  "driver",
  "auxiliar",
] as const;
export type TipoErroP2 = (typeof TIPOS_ERRO_P2)[number];

/** Separa o tipo (para traduzir) do detalhe (para mostrar como veio). */
export function erroP2(e: unknown): { tipo: TipoErroP2 | null; detalhe: string } {
  const msg = e instanceof Error ? e.message : String(e ?? "");
  const m = msg.match(/^p2:([a-z-]+)\|?([\s\S]*)$/);
  if (m && (TIPOS_ERRO_P2 as readonly string[]).includes(m[1])) {
    return { tipo: m[1] as TipoErroP2, detalhe: m[2].trim() };
  }
  return { tipo: null, detalhe: msg };
}
