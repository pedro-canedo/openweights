import { describe, expect, it } from "vitest";
import catalogoReal from "../../src-tauri/crates/strata/tests/fixtures/strata-models.json";
import { joinModelRef, splitModelRef } from "./providers";
import { cabe, duracao, isStrataError, ordenarCatalogo, tamanhoSugerido, type Catalogo } from "./strata";

// O catálogo que o `strata_models` devolveu de verdade (RTX 3090), o mesmo
// que os testes do crate `lr_strata` leem.
const real = catalogoReal as unknown as Catalogo;

describe("cabe", () => {
  it("lê os dois vereditos do Strata e a falta dele", () => {
    expect(cabe({ on_this_pc: "fits" })).toBe("cabe");
    expect(cabe({ on_this_pc: "may run slower" })).toBe("maisLento");
    expect(cabe({ on_this_pc: null })).toBe("semDado");
  });

  it("todo veredito do catálogo real tem selo", () => {
    for (const f of real.families) for (const s of f.sizes) expect(cabe(s)).not.toBe("semDado");
  });
});

describe("ordenarCatalogo", () => {
  it("põe primeiro as famílias com algo que cabe e, dentro delas, o menor download", () => {
    const ordenadas = ordenarCatalogo(real);
    expect(ordenadas).toHaveLength(real.families.length);
    const primeira = ordenadas[0];
    expect(primeira.sizes.some((s) => cabe(s) === "cabe")).toBe(true);
    for (const f of ordenadas) {
      for (let i = 1; i < f.sizes.length; i++) {
        const [a, b] = [f.sizes[i - 1], f.sizes[i]];
        if (cabe(a) === cabe(b)) expect(a.download_gb ?? 0).toBeLessThanOrEqual(b.download_gb ?? 0);
      }
    }
  });

  it("não muda o catálogo recebido", () => {
    const antes = JSON.stringify(real);
    ordenarCatalogo(real);
    expect(JSON.stringify(real)).toBe(antes);
  });
});

describe("tamanhoSugerido", () => {
  const tam = (model: string, download_gb: number, on_this_pc: string | null) => ({
    model, id: model, about: "", download_gb, ram_needed_gb: null, experimental: false, images: false, on_this_pc, installed: false,
  });
  const fam = (sizes: ReturnType<typeof tam>[]) => ({ family: "f", title: "F", about: "", experimental: false, images: false, sizes });

  it("o maior que cabe", () => {
    expect(tamanhoSugerido(fam([tam("a", 10, "fits"), tam("b", 20, "fits"), tam("c", 40, "may run slower")]))?.model).toBe("b");
  });

  it("sem nada que cabe, o menor", () => {
    expect(tamanhoSugerido(fam([tam("c", 40, "may run slower"), tam("d", 30, "may run slower")]))?.model).toBe("d");
  });
});

describe("referência de modelo", () => {
  it("strata: vai e volta", () => {
    expect(splitModelRef("strata:inkling-2-mini-sq-10")).toEqual({ provider: "strata", model: "inkling-2-mini-sq-10" });
    expect(joinModelRef("strata", "iq3_s")).toBe("strata:iq3_s");
  });
});

describe("isStrataError", () => {
  it("reconhece as mensagens do backend sobre o Strata", () => {
    expect(isStrataError("O Strata não carregou o modelo: porta ocupada")).toBe(true);
    expect(isStrataError(new Error("o Strata não está no ar"))).toBe(true);
    expect(isStrataError("HTTP 500 do llama-server")).toBe(false);
    expect(isStrataError("Stratagem")).toBe(false);
  });
});

describe("duracao", () => {
  it("segundos e minutos", () => {
    expect(duracao(42)).toBe("42 s");
    expect(duracao(65)).toBe("1 min 05 s");
  });
});
