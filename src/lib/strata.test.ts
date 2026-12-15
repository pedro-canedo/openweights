import { describe, expect, it } from "vitest";
import catalogoReal from "../../src-tauri/crates/strata/tests/fixtures/strata-models.json";
import { joinModelRef, splitModelRef } from "./providers";
import {
  avaliarRitmo,
  cabe,
  duracao,
  isStrataError,
  ordenarCatalogo,
  PRAZO_SEM_AVANCO_MS,
  recomendacao,
  tamanhoSugerido,
  type Catalogo,
} from "./strata";
import { ordenarPorMotor } from "./motor";
import { medeORitmo, erroDoStrata, type Andamento } from "./strata";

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

describe("recomendação do Strata", () => {
  const qwen4 = real.families.find((f) => f.family === "qwen4-35b-a3b")!;
  const tamanho = (m: string) => qwen4.sizes.find((s) => s.model === m)!;

  it("o tamanho que a regra de memória escolhe leva Recomendado", () => {
    expect(cabe(tamanho("Balanced"))).toBe("recomendado");
  });

  it("um aviso do Strata vale mais que o \"fits\"", () => {
    const ultra = tamanho("Ultra");
    expect(ultra.on_this_pc).toBe("fits");
    expect(recomendacao(ultra)?.avisos[0]).toMatch(/bigger than this PC's memory suits/);
    expect(cabe(ultra)).toBe("maisLento");
  });

  it("a sugestão da família é o recomendado, não o maior que cabe", () => {
    expect(tamanhoSugerido(qwen4)?.model).toBe("Balanced");
  });

  it("sem o objeto da família, fica o on_this_pc", () => {
    expect(recomendacao({ on_this_pc: "fits" })).toBeNull();
  });
});

describe("ritmo do download", () => {
  it("mede a velocidade entre dois avanços", () => {
    const a = avaliarRitmo(null, 1, 0);
    const b = avaliarRitmo(a, 1.08, 1000);
    expect(b.mbps).toBeCloseTo(80);
    expect(b.semAvanco).toBe(false);
  });

  it("parado até o prazo não é aviso; depois dele, é", () => {
    const a = avaliarRitmo(null, 0.07, 0);
    expect(avaliarRitmo(a, 0.07, PRAZO_SEM_AVANCO_MS - 1).semAvanco).toBe(false);
    const parado = avaliarRitmo(a, 0.07, PRAZO_SEM_AVANCO_MS);
    expect(parado.semAvanco).toBe(true);
    expect(avaliarRitmo(parado, 0.2, PRAZO_SEM_AVANCO_MS + 2000).semAvanco).toBe(false);
  });

  it("o número voltar atrás (outro arquivo) recomeça a conta", () => {
    const a = avaliarRitmo(avaliarRitmo(null, 5, 0), 6, 1000);
    expect(avaliarRitmo(a, 0.1, 2000)).toEqual({ gb: 0.1, em: 2000, mbps: null, semAvanco: false });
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

describe("motor padrão no seletor do chat", () => {
  it("o motor escolhido vem primeiro, cada grupo na sua ordem", () => {
    expect(ordenarPorMotor(["a.gguf", "b.gguf"], ["strata:x"], "llama")).toEqual(["a.gguf", "b.gguf", "strata:x"]);
    expect(ordenarPorMotor(["a.gguf", "b.gguf"], ["strata:x"], "strata")).toEqual(["strata:x", "a.gguf", "b.gguf"]);
  });
});

describe("ritmo só na fase de download", () => {
  const base: Andamento = {
    running: true, family: "inkling-2-mini", model: "SQ-10", step: "5/7", label: "",
    phase: "download", result: "running", download: { done_gb: 5, total_gb: 10.47, percent: 48 },
    last_lines: [], percentual: 48,
  };
  it("mede no download", () => expect(medeORitmo(base)).toBe(true));
  it("não mede na conferência do SHA-256, que pode passar de 3 minutos", () =>
    expect(medeORitmo({ ...base, phase: "verify" })).toBe(false));
  it("não mede sem contagem", () => expect(medeORitmo({ ...base, download: null })).toBe(false));
});

describe("erro de conversa com o Strata", () => {
  it("um Failed to fetch do Strata vai para o cartão dele, não para o do llama.cpp", () => {
    const e = erroDoStrata("Failed to fetch", "strata");
    expect(isStrataError(e)).toBe(true);
  });
  it("não mexe no erro de outros provedores nem no que já cita o Strata", () => {
    expect(erroDoStrata("Failed to fetch", "local")).toBe("Failed to fetch");
    expect(erroDoStrata("O Strata não carregou o modelo: x", "strata")).toBe("O Strata não carregou o modelo: x");
  });
});
