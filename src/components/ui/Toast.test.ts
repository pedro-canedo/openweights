import { beforeEach, describe, expect, it } from "vitest";
import { _avisos, dismissToast, toast, type MotivoDoFim } from "./Toast";

describe("a fila cheia de avisos", () => {
  beforeEach(() => {
    _avisos().forEach((a) => dismissToast(a.id, "acao"));
  });

  it("despeja primeiro o aviso sem ação: o Desfazer fica até o prazo dele", () => {
    const fins: MotivoDoFim[] = [];
    const desfazer = toast({
      message: "Conversa excluída.",
      action: { label: "Desfazer", run: () => {} },
      onClose: (m) => fins.push(m),
    });
    const comuns = [1, 2, 3, 4].map((n) => toast({ message: `aviso ${n}` }));
    expect(_avisos().map((a) => a.id)).toEqual([desfazer, ...comuns.slice(1)]);
    expect(fins).toEqual([]);
  });

  it("com todos de ação, sai o mais antigo, e quem esperava o fim fica sabendo", () => {
    const fins: number[] = [];
    const ids = [1, 2, 3, 4, 5].map((n) =>
      toast({
        message: `excluída ${n}`,
        action: { label: "Desfazer", run: () => {} },
        onClose: (m) => m === "fechado" && fins.push(n),
      }),
    );
    expect(_avisos().map((a) => a.id)).toEqual(ids.slice(1));
    expect(fins).toEqual([1]);
  });
});
