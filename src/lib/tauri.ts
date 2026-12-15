// Ponte com o backend Tauri, com fallback simulado quando aberto
// num navegador comum (npm run dev sem Tauri) para desenvolver a UI.

import type { HardwareProfile, Telemetry } from "./types";
import { ouvirMock } from "./mocks";
import { ouvirStrata, strataMockInvoke } from "./strataMock";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function invoke<T>(
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (isTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  return mockInvoke(cmd, args) as Promise<T>;
}

export async function listen<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  if (isTauri) {
    const { listen } = await import("@tauri-apps/api/event");
    const un = await listen<T>(event, (e) => handler(e.payload));
    return un;
  }
  return mockListen(event, handler as (payload: unknown) => void);
}

// ---------------------------------------------------------------- mocks ---

const mockProfile: HardwareProfile = {
  os: "browser",
  arch: "x64",
  cpuName: "CPU simulada (modo navegador)",
  cpuCores: 8,
  avx2: true,
  avx512: false,
  ramTotalBytes: 32 * 2 ** 30,
  ramSpeedMts: 3200,
  ramChannels: 2,
  ramBandwidthBytesS: 51_200_000_000,
  gpus: [
    {
      name: "GPU simulada 16 GB",
      vendor: "nvidia",
      vramTotalBytes: 16 * 2 ** 30,
      isIntegrated: false,
      driverVersion: "580.00",
      cudaCompute: [12, 0],
      bandwidthBytesS: 448_000_000_000,
    },
  ],
};

// Estado simulado do AgenticOw: começa não instalado para que a tela
// exercite o caminho completo (preparar → abrir). No navegador não há webview
// nativa: o palco fica vazio, e mostrar/esconder são no-ops.
let agenticowMock = {
  supported: true,
  installed: false,
  running: false,
  ready: false,
  port: null as number | null,
  tag: "agenticow-runtime-dev-v1",
  revision: "0".repeat(40),
  upstreamTag: null as string | null,
  lastError: null as string | null,
  downloadBytes: 78 * 2 ** 20,
  nodeInstalled: false,
  models: null as number | null,
  sources: {
    localModels: 2,
    serverRunning: false,
    openrouterKey: false,
    openrouterFavorites: 0,
    ninerouterInstalled: false,
    ninerouterRunning: false,
  },
};

let nineMock = {
  nodeInstalled: false, installed: false, running: false, port: 20128,
  dashboardUrl: null as string | null, password: "", version: "",
};
const nineLatestMock = "0.5.75";

async function mockInvoke(cmd: string, _args?: Record<string, unknown>) {
  if (cmd.startsWith("strata_")) return strataMockInvoke(cmd, _args);
  switch (cmd) {
    case "hardware_profile":
      return mockProfile;
    case "app_version":
      return "0.1.0-dev";
    case "ninerouter_status":
      return { ...nineMock };
    case "ninerouter_install":
      nineMock = { ...nineMock, nodeInstalled: true, installed: true, version: "0.5.55", password: "demo-password" };
      return { ...nineMock };
    case "ninerouter_check":
      return { version: nineMock.version, latestVersion: nineLatestMock, updateAvailable: nineMock.version !== nineLatestMock };
    case "ninerouter_update":
      await new Promise(resolve => setTimeout(resolve, 400));
      nineMock = { ...nineMock, version: nineLatestMock };
      return { ...nineMock };
    case "ninerouter_start":
      nineMock = { ...nineMock, running: true, dashboardUrl: "http://127.0.0.1:20128/dashboard" };
      return { ...nineMock };
    case "ninerouter_stop":
      nineMock = { ...nineMock, running: false, dashboardUrl: null };
      return { ...nineMock };
    case "ninerouter_uninstall":
      nineMock = { ...nineMock, installed: false, running: false, dashboardUrl: null, version: "", password: _args?.removeData ? "" : nineMock.password };
      return { ...nineMock };
    case "agenticow_status":
      return { ...agenticowMock };
    case "agenticow_start":
      await new Promise((resolve) => setTimeout(resolve, 600));
      agenticowMock = { ...agenticowMock, installed: true, running: true, ready: true, port: 11730, upstreamTag: "dsh-v0.1.5-rc.3", downloadBytes: 0, nodeInstalled: true };
      return { ...agenticowMock };
    case "agenticow_stop":
      agenticowMock = { ...agenticowMock, running: false, ready: false, port: null };
      return { ...agenticowMock };
    case "agenticow_uninstall":
      agenticowMock = { ...agenticowMock, installed: false, running: false, ready: false, port: null, downloadBytes: 42 * 2 ** 20 };
      return { ...agenticowMock };
    case "agenticow_set_locale":
    case "agenticow_refresh_catalog":
    case "agenticow_show":
    case "agenticow_hide":
    case "agenticow_set_bounds":
      return undefined;
    case "provider_endpoint":
      if (String(_args?.modelRef ?? "").startsWith("strata:")) {
        return { provider: "strata", baseUrl: "http://127.0.0.1:11780", apiKey: "ow-strata-mock", headers: [] };
      }
      // Endpoint local simulado, sem chave — defesa em profundidade para
      // qualquer chamador que chegue aqui fora do Tauri.
      return {
        provider: "local",
        baseUrl: "http://127.0.0.1:11711",
        apiKey: null,
        headers: [],
      };
    default:
      throw new Error(`comando não simulado no navegador: ${cmd}`);
  }
}

function mockListen(event: string, handler: (payload: unknown) => void) {
  if (event === "download" || event === "log-line") return ouvirMock(event, handler);
  if (event.startsWith("strata://")) return ouvirStrata(event, handler);
  if (event !== "telemetry") return () => {};
  let t = 0;
  const timer = setInterval(() => {
    t += 1;
    const wave = (base: number, amp: number, speed: number) =>
      base + amp * (0.5 + 0.5 * Math.sin(t * speed));
    const telemetry: Telemetry = {
      cpuPercent: wave(18, 30, 0.23),
      ramUsedBytes: wave(11, 4, 0.11) * 2 ** 30,
      ramTotalBytes: mockProfile.ramTotalBytes,
      gpus: [
        {
          utilPercent: wave(10, 60, 0.31),
          vramUsedBytes: wave(4, 6, 0.17) * 2 ** 30,
          vramTotalBytes: 16 * 2 ** 30,
          powerW: Math.round(wave(90, 220, 0.2)),
          powerLimitW: 370,
        },
      ],
      gpuTempC: wave(45, 25, 0.1),
      tsMs: Date.now(),
    };
    handler(telemetry);
  }, 1000);
  return () => clearInterval(timer);
}
