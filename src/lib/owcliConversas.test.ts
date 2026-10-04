import { beforeAll, describe, expect, it, vi } from "vitest";
import type { ProjetoOwcli, SessaoPassada } from "./terminals";

// O i18n de verdade lê o localStorage e o <html> ao carregar; aqui ele responde pt-BR.
vi.stubGlobal("localStorage", { getItem: () => "pt-BR", setItem: () => {} });
vi.stubGlobal("document", { documentElement: {} });

let m: typeof import("./owcliConversas");
beforeAll(async () => {
  m = await import("./owcliConversas");
});
const agruparConversas: typeof m.agruparConversas = (...a) => m.agruparConversas(...a);
const chaveDaPasta: typeof m.chaveDaPasta = (...a) => m.chaveDaPasta(...a);
const codigoDoErro: typeof m.codigoDoErro = (...a) => m.codigoDoErro(...a);
const motivoDoOwcli: typeof m.motivoDoOwcli = (...a) => m.motivoDoOwcli(...a);
const pareceAvulsa: typeof m.pareceAvulsa = (...a) => m.pareceAvulsa(...a);
const projetoDaPasta: typeof m.projetoDaPasta = (...a) => m.projetoDaPasta(...a);
const slugDoProjeto: typeof m.slugDoProjeto = (...a) => m.slugDoProjeto(...a);

const conversa = (id: string, pasta: string): SessaoPassada => ({
  id,
  titulo: id,
  renomeada: false,
  pasta,
  modelo: null,
  atualizadaEm: 0,
  arquivada: false,
});

const projeto = (id: string, pasta: string): ProjetoOwcli => ({
  id,
  nome: id,
  pasta,
  criadoEm: 0,
  pastaExiste: true,
});

describe("chaveDaPasta", () => {
  it("iguala as escritas da mesma pasta no Windows", () => {
    const chave = chaveDaPasta("C:\\Users\\Pedro\\OwCLI\\projetos\\api");
    expect(chaveDaPasta("c:/users/pedro/owcli/projetos/api/")).toBe(chave);
    expect(chaveDaPasta("\\\\?\\C:\\Users\\Pedro\\OwCLI\\projetos\\api")).toBe(chave);
    expect(chaveDaPasta("C:\\Users\\Pedro\\\\OwCLI\\projetos\\api\\")).toBe(chave);
  });

  it("no Linux e no macOS a caixa conta", () => {
    expect(chaveDaPasta("/home/voce/Api")).not.toBe(chaveDaPasta("/home/voce/api"));
    expect(chaveDaPasta("/home/voce/api/")).toBe("/home/voce/api");
    expect(chaveDaPasta("/")).toBe("/");
  });

  it("a raiz do disco do Windows guarda a barra", () => {
    expect(chaveDaPasta("C:\\")).toBe("c:/");
  });
});

describe("agruparConversas", () => {
  it("cada conversa vai para o projeto cuja pasta é o cwd dela", () => {
    const projetos = [projeto("api", "C:\\code\\api"), projeto("web", "C:\\code\\web")];
    const historico = [
      conversa("a", "c:/Code/API"),
      conversa("b", "C:\\Users\\Pedro\\OwCLI\\20261004-101010-a1b2"),
      conversa("c", "C:\\code\\api"),
      conversa("d", "C:\\code\\api\\sub"),
      conversa("e", "C:\\Users\\Pedro"),
    ];
    const g = agruparConversas(historico, projetos);
    expect(g.porProjeto.get("api")!.map((c) => c.id)).toEqual(["a", "c"]);
    expect(g.porProjeto.get("web")).toEqual([]);
    // Subpasta não é a pasta do projeto: o agente do projeto roda na raiz dela.
    expect(g.soltas.map((c) => c.id)).toEqual(["b", "d", "e"]);
  });

  it("acha o projeto da pasta de uma sessão aberta", () => {
    const projetos = [projeto("api", "/home/voce/api")];
    expect(projetoDaPasta("/home/voce/api/", projetos)?.id).toBe("api");
    expect(projetoDaPasta("/home/voce", projetos)).toBeUndefined();
  });
});

describe("pareceAvulsa", () => {
  it("só a filha de OwCLI com o nome no formato do id", () => {
    expect(pareceAvulsa("C:\\Users\\Pedro\\OwCLI\\20261004-101010-a1b2")).toBe(true);
    expect(pareceAvulsa("/home/voce/OwCLI/20261004-101010-a1b2")).toBe(true);
    expect(pareceAvulsa("/home/voce/OwCLI/projetos/api")).toBe(false);
    expect(pareceAvulsa("/home/voce/outra/20261004-101010-a1b2")).toBe(false);
    expect(pareceAvulsa("/home/voce/OwCLI/20261004-101010")).toBe(false);
  });
});

describe("slugDoProjeto", () => {
  it("segue o slug do backend", () => {
    expect(slugDoProjeto("Meu Site (v2)")).toBe("meu-site-v2");
    expect(slugDoProjeto("Migração do Banco")).toBe("migracao-do-banco");
    expect(slugDoProjeto("  ")).toBe("projeto");
    expect(slugDoProjeto("CON")).toBe("projeto-con");
    expect(slugDoProjeto("a".repeat(60))).toHaveLength(40);
  });

  it("tira o acento das mesmas letras que o backend, fora do português também", () => {
    // Os mesmos casos de `owcli_projetos::tests::o_slug_do_nome`.
    expect(slugDoProjeto("Šárka Žižek")).toBe("sarka-zizek");
    expect(slugDoProjeto("İstanbul")).toBe("istanbul");
    expect(slugDoProjeto("Straße Łódź")).toBe("strasse-lodz");
    expect(slugDoProjeto("cafe\u0301")).toBe("cafe");
    expect(slugDoProjeto("日本")).toBe("projeto");
  });
});

describe("erros do backend", () => {
  it("lê o código do prefixo", () => {
    expect(codigoDoErro("owcli-aba-aberta: feche a aba")).toBe("owcli-aba-aberta");
    expect(codigoDoErro("owcli-projeto-pasta/pessoal: a pasta pessoal…")).toBe(
      "owcli-projeto-pasta",
    );
    expect(codigoDoErro("conversa inválida")).toBeNull();
    expect(codigoDoErro(null)).toBeNull();
  });

  it("põe em palavras o que é sempre igual e mostra o motivo do resto", () => {
    expect(motivoDoOwcli("owcli-aba-aberta: esta conversa está aberta numa aba")).not.toMatch(
      /owcli-/,
    );
    // Um caso que a tela não conhece vai com a frase do backend.
    expect(motivoDoOwcli("owcli-projeto-pasta: a pasta /x não existe.")).toBe(
      "A pasta /x não existe.",
    );
    expect(motivoDoOwcli("owcli-projeto-pasta/novo-caso: algo novo.")).toBe("Algo novo.");
    expect(motivoDoOwcli("algo inesperado")).toContain("algo inesperado");
  });

  it("traduz os casos conhecidos em vez de repetir o português do backend", async () => {
    const i18n = (await import("../i18n")).default;
    await i18n.changeLanguage("en");
    try {
      expect(
        motivoDoOwcli(
          "owcli-projeto-pasta/pessoal: a pasta pessoal (ou uma que a contém) não pode ser a pasta de um projeto.",
        ),
      ).toBe("Your home folder (or one that contains it) cannot be a project folder.");
      expect(motivoDoOwcli("owcli-projeto-pasta/inexistente: a pasta /x não existe.")).toBe(
        "This folder does not exist.",
      );
      expect(motivoDoOwcli("owcli-projeto-nome/longo: use um nome…")).toMatch(/^Use a name/);
      expect(motivoDoOwcli("owcli-pasta-sumiu: a pasta /p não existe mais…")).toMatch(
        /^This conversation's folder no longer exists/,
      );
      expect(motivoDoOwcli("owcli-pasta-ficou: acesso negado")).toBe(
        "The conversation was deleted, but its folder stayed: acesso negado",
      );
      for (const caso of [
        "inexistente",
        "caminho",
        "raiz-do-disco",
        "pessoal",
        "avulsas",
        "contem-owcli",
        "de-outro",
        "demais",
      ]) {
        expect(motivoDoOwcli(`owcli-projeto-pasta/${caso}: frase`)).not.toMatch(/frase|owcli\./);
      }
    } finally {
      await i18n.changeLanguage("pt-BR");
    }
  });
});
