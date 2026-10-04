import { describe, expect, it } from "vitest";
import {
  conteudoCardEnergia,
  erroP2,
  estadoP2Texto,
  gpuP2Set,
  gpuP2Status,
  p2Mantido,
  type GpuP2App,
  type GpuP2Feito,
  type GpuP2Status,
  type GpuPower,
} from "./power";

describe("erroP2", () => {
  it("separa o tipo traduzível do detalhe do driver", () => {
    expect(erroP2("p2:driver|DRS_SaveSettings: NVAPI_ERROR (-1)")).toEqual({
      tipo: "driver",
      detalhe: "DRS_SaveSettings: NVAPI_ERROR (-1)",
    });
    expect(erroP2(new Error("p2:cancelado|"))).toEqual({ tipo: "cancelado", detalhe: "" });
    expect(erroP2("p2:nao-confirmado|o driver aceitou")).toMatchObject({
      tipo: "nao-confirmado",
    });
  });

  it("um erro que não é do P2 passa inteiro", () => {
    expect(erroP2("engine-busy:agent")).toEqual({ tipo: null, detalhe: "engine-busy:agent" });
    expect(erroP2("p2:inventado|x")).toEqual({ tipo: null, detalhe: "p2:inventado|x" });
  });
});

describe("P2 fora do Tauri", () => {
  it("o exemplo alterna como o driver de verdade", async () => {
    expect((await gpuP2Status()).p2Desligado).toBe(false);
    const feito = await gpuP2Set(true);
    expect(feito.comando).toContain("--ow-drs-p2 off");
    const st = await gpuP2Status();
    expect(st.p2Desligado && st.perfilProprio).toBe(true);
    expect(st.apps.map((a) => a.nome)).toEqual(["llama-server.exe", "llama-bench.exe"]);
    await gpuP2Set(false);
    expect((await gpuP2Status()).p2Desligado).toBe(false);
  });
});

function app(p: Partial<GpuP2App>): GpuP2App {
  return {
    nome: "llama-server.exe",
    perfil: null,
    perfilProprio: false,
    p2: null,
    definidoNoPerfil: false,
    ...p,
  };
}

describe("estadoP2Texto", () => {
  it("diz o que o driver diz, inclusive quando é o global que desliga", () => {
    const nosso = app({ perfil: "OpenWeights (llama.cpp)", p2: 0, definidoNoPerfil: true });
    expect(estadoP2Texto({ p2Desligado: true, apps: [nosso, nosso] })).toBe("stateOff");
    // Sem perfil, vale o global: 0 lá não é "o padrão (P2 ligado)".
    const peloGlobal = app({ p2: 0 });
    expect(estadoP2Texto({ p2Desligado: false, apps: [peloGlobal, peloGlobal] })).toBe(
      "stateGlobalOff",
    );
    expect(estadoP2Texto({ p2Desligado: false, apps: [nosso, app({})] })).toBe("statePartial");
    expect(estadoP2Texto({ p2Desligado: false, apps: [app({}), app({ p2: 1 })] })).toBe(
      "stateDefault",
    );
  });
});

describe("conteudoCardEnergia", () => {
  const gpu: GpuPower = {
    index: 0,
    name: "RTX",
    limitW: 370,
    defaultW: 370,
    minW: 100,
    maxW: 390,
    usageW: 200,
  };
  const p2 = { suportado: true } as GpuP2Status;

  it("a opção de P2 não depende de o NVML ler o limite", () => {
    expect(conteudoCardEnergia([], p2)).toEqual({ energia: false, p2: true });
    expect(conteudoCardEnergia([gpu], p2)).toEqual({ energia: true, p2: true });
    expect(conteudoCardEnergia([gpu], null)).toEqual({ energia: true, p2: false });
  });

  it("sem nada para mostrar, ou ainda lendo, o card não aparece", () => {
    expect(conteudoCardEnergia([], null)).toBeNull();
    expect(conteudoCardEnergia([], { suportado: false } as GpuP2Status)).toBeNull();
    expect(conteudoCardEnergia(null, p2)).toBeNull();
  });
});

describe("p2Mantido", () => {
  const base: GpuP2Feito = {
    desligado: false,
    perfil: "OpenWeights (llama.cpp)",
    apps: [],
    alheios: [],
    mantidoPor: [],
    mantidoPeloGlobal: false,
    mudou: true,
    elevado: false,
    comando: null,
  };
  it("restaurar com o 0 num perfil de outro não é 'restaurado'", () => {
    expect(p2Mantido(base)).toBe(false);
    expect(p2Mantido({ ...base, mantidoPor: ["Meu llama"] })).toBe(true);
    expect(p2Mantido({ ...base, mantidoPeloGlobal: true })).toBe(true);
    expect(p2Mantido({ ...base, desligado: true, mantidoPor: ["x"] })).toBe(false);
  });
});
