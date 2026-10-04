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
 * O nome da pasta que nasce do nome do projeto, como o backend faz
 * (`owcli_projetos::slug`): minúsculas, sem acento, só letras, números e `-`.
 * Serve para mostrar o caminho antes de criar; o backend acrescenta `-2`, `-3`
 * se ele já existir.
 */
export function slugDoProjeto(nome: string): string {
  let s = "";
  for (const c of nome.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "")) {
    if (/[a-z0-9]/.test(c)) s += c;
    else if (s && !s.endsWith("-")) s += "-";
  }
  s = s.slice(0, 40).replace(/-+$/, "");
  if (!s) return "projeto";
  if (/^(con|prn|aux|nul|com\d|lpt\d)$/.test(s)) return `projeto-${s}`;
  return s;
}

/** O código de um erro do backend (`owcli-aba-aberta: …` → `owcli-aba-aberta`). */
export function codigoDoErro(erro: unknown): string | null {
  const m = /^(owcli-[a-z-]+):/.exec(String(erro ?? ""));
  return m ? m[1] : null;
}

/** O que vem depois do código: o motivo que o backend escreveu, como frase. */
export function detalheDoErro(erro: unknown): string {
  const texto = semCodigo(erro);
  return texto.charAt(0).toUpperCase() + texto.slice(1);
}

function semCodigo(erro: unknown): string {
  return String(erro ?? "").replace(/^owcli-[a-z-]+:\s*/, "").trim();
}

/**
 * Um erro dos comandos de conversa e projeto, em palavras. O que o backend
 * explica caso a caso (por que a pasta não pode ser de projeto) vai como ele
 * escreveu; o que é sempre igual tem texto próprio.
 */
export function motivoDoOwcli(erro: unknown): string {
  switch (codigoDoErro(erro)) {
    case "owcli-aba-aberta":
      return i18n.t("owcli.errOpenTab");
    case "owcli-conversa-inexistente":
      return i18n.t("owcli.errConversationGone");
    case "owcli-projeto-inexistente":
      return i18n.t("owcli.errProjectGone");
    case "owcli-not-installed":
      return i18n.t("owcli.errNotInstalled");
    case "owcli-projeto-nome":
    case "owcli-projeto-pasta":
    case "owcli-pasta-sumiu":
      return detalheDoErro(erro);
    default:
      return i18n.t("owcli.errFailed", { error: semCodigo(erro) });
  }
}
