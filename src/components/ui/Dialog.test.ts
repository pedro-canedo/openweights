import { describe, expect, it } from "vitest";
import { _perguntas, confirmar } from "./Dialog";

describe("confirmar", () => {
  it("faz fila: a pergunta que chega espera a vez e não recusa a da tela", async () => {
    const respostas: string[] = [];
    const a = confirmar({ title: "Apagar a pasta de A?", confirmLabel: "Apagar" }).then((s) =>
      respostas.push(`a:${s}`),
    );
    const b = confirmar({ title: "Apagar a pasta de B?", confirmLabel: "Apagar" }).then((s) =>
      respostas.push(`b:${s}`),
    );
    await Promise.resolve();
    expect(respostas).toEqual([]);
    expect(_perguntas().map((p) => p.title)).toEqual([
      "Apagar a pasta de A?",
      "Apagar a pasta de B?",
    ]);
    expect(_perguntas()[0].trocadaEm).toBe(0);

    // Só a da tela responde; a de B, fora da vez, não.
    _perguntas()[1].responder(true);
    _perguntas()[0].responder(false);
    await a;
    expect(respostas).toEqual(["a:false"]);
    // B entrou no lugar de A: os cliques esperam um instante (ConfirmHost).
    expect(_perguntas()[0].title).toBe("Apagar a pasta de B?");
    expect(_perguntas()[0].trocadaEm).toBeGreaterThan(0);
    _perguntas()[0].responder(true);
    await b;
    expect(respostas).toEqual(["a:false", "b:true"]);
    expect(_perguntas()).toEqual([]);
  });
});
