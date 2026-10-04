// O que a barra lateral do OwCLI decide sem falar com o backend: de que
// projeto é cada conversa, se uma pasta é avulsa e como dizer os erros.
//
// O agrupamento é pelo `cwd`: a conversa de um projeto abre com `--cd` na
// pasta dele, então o `cwd` gravado é a própria pasta. Só a escrita pode
// variar (barra, caixa no Windows, o `\\?\` do caminho canônico), e é isso
// que `chaveDaPasta` iguala.

import i18n from "../i18n";
import type { ProjetoOwcli, SessaoPassada } from "./terminals";

/**
 * A pasta escrita de um jeito só, para comparar: barras normais, sem barra no
 * fim, sem o `\\?\` e, num caminho do Windows, sem caixa (lá `C:\Code` e
 * `c:\code` são a mesma pasta).
 */
export function chaveDaPasta(pasta: string): string {
  let p = pasta.trim();
  const windows = /^(\\\\\?\\)?[a-z]:[\\/]/i.test(p) || p.includes("\\");
  p = p.replace(/^\\\\\?\\(?!UNC\\)/i, "").replace(/\\/g, "/");
  p = p.replace(/\/{2,}/g, "/");
  if (p.length > 1 && !/^[a-z]:\/$/i.test(p)) p = p.replace(/\/+$/, "");
  return windows ? p.toLowerCase() : p;
}

export interface ConversasAgrupadas {
  /** As conversas de cada projeto, pelo id dele, na ordem do histórico. */
  porProjeto: Map<string, SessaoPassada[]>;
  /** As que não são de projeto nenhum: as avulsas e as antigas. */
  soltas: SessaoPassada[];
}

/** Cada conversa no projeto cuja pasta é o `cwd` dela; o resto fica solto. */
export function agruparConversas(
  historico: SessaoPassada[],
  projetos: ProjetoOwcli[],
): ConversasAgrupadas {
  const dono = new Map<string, string>();
  for (const p of projetos) dono.set(chaveDaPasta(p.pasta), p.id);
  const porProjeto = new Map<string, SessaoPassada[]>(projetos.map((p) => [p.id, []]));
  const soltas: SessaoPassada[] = [];
  for (const c of historico) {
    const id = c.pasta ? dono.get(chaveDaPasta(c.pasta)) : undefined;
    if (id) porProjeto.get(id)!.push(c);
    else soltas.push(c);
  }
  return { porProjeto, soltas };
}

/** O projeto que mora em `pasta`, se houver. */
export function projetoDaPasta(
  pasta: string,
  projetos: ProjetoOwcli[],
): ProjetoOwcli | undefined {
  const chave = chaveDaPasta(pasta);
  return projetos.find((p) => chaveDaPasta(p.pasta) === chave);
}

/**
 * Parece a pasta avulsa de uma conversa (`~/OwCLI/AAAAMMDD-HHMMSS-xxxx`)?
 * Só serve para a tela não repetir esse caminho em cada linha; quem decide
 * se uma pasta pode ser apagada é o backend.
 */
export function pareceAvulsa(pasta: string): boolean {
  const partes = chaveDaPasta(pasta).split("/");
  const nome = partes.at(-1) ?? "";
  const pai = partes.at(-2) ?? "";
  return /^\d{8}-\d{6}-[0-9a-f]{4}$/i.test(nome) && pai.toLowerCase() === "owcli";
}

/**
 * As letras latinas sem acento: a MESMA tabela de `owcli_projetos::sem_acento`
 * (Rust). Um `normalize("NFD")` daria, para as letras fora dela, outro
 * resultado que o do backend (que não decompõe), e a prévia mostraria um
 * caminho que não é o criado.
 */
const SEM_ACENTO = new Map<string, string>(
  Object.entries({
    a: "àáâãäåāăą",
    c: "çćĉċč",
    d: "ďđð",
    e: "èéêëēĕėęě",
    g: "ĝğġģ",
    h: "ĥħ",
    i: "ìíîïĩīĭįı",
    j: "ĵ",
    k: "ķ",
    l: "ĺļľŀł",
    n: "ñńņň",
    o: "òóôõöøōŏő",
    r: "ŕŗř",
    s: "śŝşš",
    t: "ţťŧ",
    u: "ùúûüũūŭůűų",
    w: "ŵ",
    y: "ýÿŷ",
    z: "źżž",
    ss: "ß",
    ae: "æ",
    oe: "œ",
    th: "þ",
  }).flatMap(([base, letras]) => [...letras].map((l): [string, string] => [l, base])),
);

/**
 * O nome da pasta que nasce do nome do projeto, como o backend faz
 * (`owcli_projetos::slug`): minúsculas, sem acento, só letras, números e `-`.
 * Serve para mostrar o caminho antes de criar; o backend acrescenta `-2`, `-3`
 * se ele já existir.
 */
export function slugDoProjeto(nome: string): string {
  let s = "";
  for (const letra of nome.toLowerCase()) {
    // O acento que vem separado da letra some (como o do "İ" em minúscula).
    if (/[\u0300-\u036f]/.test(letra)) continue;
    for (const c of SEM_ACENTO.get(letra) ?? letra) {
      if (/[a-z0-9]/.test(c)) s += c;
      else if (s && !s.endsWith("-")) s += "-";
    }
  }
  s = s.slice(0, 40).replace(/-+$/, "");
  if (!s) return "projeto";
  if (/^(con|prn|aux|nul|com\d|lpt\d)$/.test(s)) return `projeto-${s}`;
  return s;
}

/**
 * Os erros do backend vêm como `owcli-<código>[/<motivo>]: <frase>`: o código
 * diz a família (`owcli-projeto-pasta`), o motivo diz qual caso dela
 * (`pessoal`), e a frase, em português, fica para o log.
 */
const CODIGO = /^(owcli-[a-z-]+)(?:\/([a-z-]+))?:\s*/;

/** O código de um erro do backend (`owcli-aba-aberta: …` → `owcli-aba-aberta`). */
export function codigoDoErro(erro: unknown): string | null {
  return CODIGO.exec(String(erro ?? ""))?.[1] ?? null;
}

/** O caso dentro do código (`owcli-projeto-pasta/pessoal: …` → `pessoal`). */
function motivoDoCodigo(erro: unknown): string | null {
  return CODIGO.exec(String(erro ?? ""))?.[2] ?? null;
}

/** O que vem depois do código: o motivo que o backend escreveu, como frase. */
export function detalheDoErro(erro: unknown): string {
  const texto = semCodigo(erro);
  return texto.charAt(0).toUpperCase() + texto.slice(1);
}

function semCodigo(erro: unknown): string {
  return String(erro ?? "").replace(CODIGO, "").trim();
}

/** Cada caso de pasta recusada para projeto, com o texto dele. */
const PASTA_RECUSADA: Record<string, string> = {
  inexistente: "owcli.errProjectFolderMissing",
  caminho: "owcli.errProjectFolderPath",
  "raiz-do-disco": "owcli.errProjectFolderDiskRoot",
  pessoal: "owcli.errProjectFolderHome",
  avulsas: "owcli.errProjectFolderStandalone",
  "contem-owcli": "owcli.errProjectFolderContainsRoot",
  "de-outro": "owcli.errProjectFolderTaken",
  demais: "owcli.errProjectFolderTooMany",
};

/**
 * Um erro dos comandos de conversa e projeto, em palavras, no idioma da tela.
 * Um caso que a tela ainda não conhece vai com a frase do backend.
 */
export function motivoDoOwcli(erro: unknown): string {
  const motivo = motivoDoCodigo(erro);
  switch (codigoDoErro(erro)) {
    case "owcli-aba-aberta":
      return i18n.t("owcli.errOpenTab");
    case "owcli-conversa-inexistente":
      return i18n.t("owcli.errConversationGone");
    case "owcli-projeto-inexistente":
      return i18n.t("owcli.errProjectGone");
    case "owcli-not-installed":
      return i18n.t("owcli.errNotInstalled");
    case "owcli-pasta-sumiu":
      return i18n.t("owcli.errFolderGone");
    case "owcli-pasta-ficou":
      return i18n.t("owcli.errFolderLeft", { error: semCodigo(erro) });
    case "owcli-projeto-nome":
      if (motivo === "vazio") return i18n.t("owcli.errProjectNameEmpty");
      if (motivo === "longo") return i18n.t("owcli.errProjectNameTooLong");
      return detalheDoErro(erro);
    case "owcli-projeto-pasta": {
      const chave = motivo ? PASTA_RECUSADA[motivo] : undefined;
      return chave ? i18n.t(chave) : detalheDoErro(erro);
    }
    default:
      return i18n.t("owcli.errFailed", { error: semCodigo(erro) });
  }
}
