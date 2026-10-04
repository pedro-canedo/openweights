import { describe, expect, it } from "vitest";
import { erroP2, gpuP2Set, gpuP2Status } from "./power";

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
