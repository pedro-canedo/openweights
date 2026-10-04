"""Relatório de sincronização do OwCLI (fork pedro-canedo/owcli) com o upstream
(openai/codex). Só leitura: o único efeito no fork é buscar as tags rust-v* do
upstream — nada de merge, branch, commit ou push.

Dois subcomandos, os que a skill owcli-atualizar-upstream chama:

  status      busca as tags `rust-v*` do upstream, descobre a base do fork (a
              tag estável mais nova que é ancestral de HEAD) e, para a tag
              alvo (padrão: a estável mais nova), levanta o que trava a
              sincronização: commits que ela traz, os arquivos da tabela
              "Como reaplicar" do FORK.md que mudaram, os conflitos previstos
              (`git merge-tree`, sem tocar no working tree), o registro de
              features (flags novas que podem falar com a internet e precisam
              entrar no `--disable` do ow-launch), workflows/dependabot/
              CODEOWNERS novos, o model-provider, o formato do pedido
              Responses que o lr_owgw::reescritas assume, os métodos thread/*
              do app-server que o histórico do app usa (e as origens do
              ThreadSourceKind contra o TODAS_AS_ORIGENS do app) e os arquivos
              que o fork mudou fora da tabela do FORK.md. Sai 0 se o fork já
              está na estável mais nova, 10 se há atualização, outro em erro.
  marcadores  conta os comentários `OwCLI (fork)` (por arquivo), para conferir
              depois do merge que nenhum ponto editado se perdeu. Sem --rev,
              conta no working tree (o que o merge em andamento deixou).

Uso:
  python scripts/owcli-upstream.py status [--fork ../owcli] [--alvo rust-vX.Y.Z] [--sem-fetch]
  python scripts/owcli-upstream.py marcadores [--fork ../owcli] [--rev HEAD]

Tags estáveis são só `rust-vX.Y.Z`: -alpha, -beta e afins ficam de fora, como
o FORK.md manda. O relatório sai em markdown.
"""
import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

# A pasta irmã do app, como o Pedro clona: …/ai/LammaRunner e …/ai/owcli.
FORK_PADRAO = Path(__file__).resolve().parents[1].parent / "owcli"
REMOTO_PADRAO = "upstream"
MARCADOR = "OwCLI (fork)"

# Código de saída quando há tag estável mais nova que a base.
HA_ATUALIZACAO = 10

TAG_ESTAVEL = re.compile(r"^rust-v(\d+)\.(\d+)\.(\d+)$")

# Onde mora o que o OwCLI assume do upstream.
REGISTRO_DE_FEATURES = "codex-rs/features/src/lib.rs"
LISTA_DE_DESLIGADOS = "codex-rs/ow-launch/src/lib.rs"
MODEL_PROVIDER = "codex-rs/model-provider/"
METODOS_DO_APP_SERVER = "codex-rs/app-server-protocol/src/protocol/common.rs"
PROTOCOLO_DO_APP_SERVER = "codex-rs/app-server-protocol/src/"
# O pedido Responses que o gateway do app reescreve (unificar_sistema move as
# mensagens `developer` para `instructions`; reparar_chamadas conserta o
# `arguments` truncado das chamadas de função).
FORMATO_RESPONSES = [
    "codex-rs/codex-api/src/common.rs",
    "codex-rs/codex-api/src/requests/",
    "codex-rs/protocol/src/models.rs",
]
TERMOS_RESPONSES = [
    '"developer"',
    "instructions",
    "summary",
    "FunctionCall",
    "CustomToolCall",
    "arguments",
    "reasoning",
]

# O que o histórico do app (src-tauri/src/owcli_historico.rs) pede ao app-server.
METODOS_DO_APP = [
    "initialize",
    "thread/list",
    "thread/read",
    "thread/name/set",
    "thread/archive",
    "thread/unarchive",
    "thread/delete",
]
TIPOS_DO_APP = [
    "ThreadListParams",
    "ThreadListResponse",
    "ThreadReadParams",
    "ThreadReadResponse",
    "ThreadArchiveParams",
    "ThreadUnarchiveParams",
    "ThreadDeleteParams",
    "ThreadSetNameParams",
    "ThreadSourceKind",
    "ThreadSortKey",
    "Thread",
]
# As origens de conversa: o `thread/list` da varredura do excluir pede todas
# pelo nome (TODAS_AS_ORIGENS, no app). Uma variante nova que o app não pede
# fica fora da varredura; uma renomeada derruba o pedido.
ENUM_DAS_ORIGENS = "ThreadSourceKind"
ARQUIVO_DAS_ORIGENS = "codex-rs/app-server-protocol/src/protocol/v2/thread.rs"
HISTORICO_DO_APP = Path(__file__).resolve().parents[1] / "src-tauri" / "src" / "owcli_historico.rs"
# O que o fork mudou de propósito fora da tabela do FORK.md: os crates dele,
# o próprio FORK.md, o lock (regenerado) e os arquivos que ele apagou.
FORA_DA_TABELA_ESPERADO = re.compile(r"^(codex-rs/ow-[^/]+/|FORK\.md$|.*Cargo\.lock$)")
APAGADOS_DE_PROPOSITO = re.compile(r"(^|/)(CODEOWNERS|dependabot\.ya?ml)$")


# ── git ───────────────────────────────────────────────────────────────────


def git(fork, *args, ok=(0,)):
    """Roda o git no fork; devolve (código, saída). Erro fora de `ok` encerra."""
    r = subprocess.run(
        ["git", "-C", str(fork), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if r.returncode not in ok:
        raise SystemExit(f"git {' '.join(args)} falhou ({r.returncode}):\n{r.stderr.strip()}")
    return r.returncode, r.stdout


def saida(fork, *args):
    return git(fork, *args)[1]


def mostrar(fork, rev, caminho):
    """O arquivo naquela revisão, ou None se ele não existe lá. No clone
    blobless, o git busca o blob no upstream sob demanda."""
    codigo, texto = git(fork, "show", f"{rev}:{caminho}", ok=(0, 128))
    return texto if codigo == 0 else None


def versao(tag):
    return tuple(int(x) for x in TAG_ESTAVEL.match(tag).groups())


def tags_estaveis(fork):
    tags = [t for t in saida(fork, "tag", "-l", "rust-v*").split() if TAG_ESTAVEL.match(t)]
    return sorted(tags, key=versao, reverse=True)


def e_ancestral(fork, rev, de="HEAD"):
    return git(fork, "merge-base", "--is-ancestor", rev, de, ok=(0, 1))[0] == 0


def nome_status(fork, base, alvo):
    """[(status, caminho)] de base..alvo. Sem detecção de renomeação, a
    comparação é só de árvores: o clone blobless não precisa baixar blob."""
    linhas = saida(fork, "diff", "--name-status", "--no-renames", base, alvo).splitlines()
    return [tuple(l.split("\t", 1)) for l in linhas if "\t" in l]


# ── FORK.md ───────────────────────────────────────────────────────────────


def tabela_do_fork(texto):
    """As linhas da tabela "Arquivos do upstream editados" do FORK.md, como
    [(arquivo, como reaplicar)]. A tabela é achada pelo cabeçalho que tem a
    coluna "Como reaplicar", então mudar a ordem das colunas não a quebra."""
    linhas = texto.splitlines()
    for i, linha in enumerate(linhas):
        celulas = [c.strip() for c in linha.strip().strip("|").split("|")]
        if "Como reaplicar" not in celulas or "Arquivo" not in celulas:
            continue
        col_arquivo, col_reaplicar = celulas.index("Arquivo"), celulas.index("Como reaplicar")
        itens = []
        for l in linhas[i + 2 :]:
            if not l.strip().startswith("|"):
                break
            c = [x.strip() for x in l.strip().strip("|").split("|")]
            caminho = re.search(r"`([^`]+)`", c[col_arquivo]) if len(c) > col_arquivo else None
            if caminho:
                itens.append((caminho.group(1), c[col_reaplicar] if len(c) > col_reaplicar else ""))
        return itens
    raise SystemExit('a tabela com a coluna "Como reaplicar" não foi achada no FORK.md')


# ── registro de features ──────────────────────────────────────────────────


def features(texto):
    """{chave: (estágio, default_enabled)} do `FEATURES` do codex-features."""
    if texto is None:
        return None
    inicio = texto.find("pub const FEATURES")
    if inicio < 0:
        return None
    out = {}
    for bloco in re.finditer(r"FeatureSpec\s*\{(.*?)\n\s{4}\},", texto[inicio:], re.S):
        corpo = bloco.group(1)
        chave = re.search(r'key:\s*"([^"]+)"', corpo)
        if not chave:
            continue
        estagio = re.search(r"stage:\s*Stage::(\w+)", corpo)
        padrao = re.search(r"default_enabled:\s*([^,\n]+)", corpo)
        out[chave.group(1)] = (
            estagio.group(1) if estagio else "?",
            padrao.group(1).strip() if padrao else "?",
        )
    return out


def desligados(texto):
    """A lista DESLIGADOS do ow-launch (as features que o lançador desliga)."""
    m = re.search(r"const DESLIGADOS:[^=]*=\s*&\[(.*?)\];", texto or "", re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else []


# ── app-server ────────────────────────────────────────────────────────────


def metodos(texto):
    return dict(re.findall(r'^\s*(\w+)\s*=>\s*"([^"]+)"\s*\{', texto or "", re.M))


def variantes_do_enum(texto, nome):
    """Os nomes no fio das variantes de `pub enum <nome>` (o `rename_all` do
    enum e os `#[serde(rename = "…")]` aplicados), ou None se ele não está."""
    m = re.search(rf"((?:#\[[^\n]*\]\s*)*)pub enum {nome}\s*\{{(.*?)\n\}}", texto or "", re.S)
    if not m:
        return None
    caixa = re.search(r'rename_all\s*=\s*"(\w+)"', m.group(1))
    caixa = caixa.group(1) if caixa else None
    variantes, renomeada = [], None
    for linha in m.group(2).splitlines():
        ren = re.search(r'#\[serde\(rename\s*=\s*"([^"]+)"', linha)
        if ren:
            renomeada = ren.group(1)
            continue
        v = re.match(r"\s*([A-Z]\w*)\s*(?:[,({]|$)", linha)
        if not v:
            continue
        nome_v = v.group(1)
        if renomeada:
            variantes.append(renomeada)
        elif caixa == "camelCase":
            variantes.append(nome_v[0].lower() + nome_v[1:])
        elif caixa == "snake_case":
            variantes.append(re.sub(r"(?<!^)([A-Z])", r"_\1", nome_v).lower())
        else:
            variantes.append(nome_v)
        renomeada = None
    return variantes


def origens_do_app(texto):
    """A lista TODAS_AS_ORIGENS do histórico do app."""
    m = re.search(r"const TODAS_AS_ORIGENS:[^=]*=\s*&\[(.*?)\];", texto or "", re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else None


def fora_da_tabela(fork, base, tabela):
    """[(status, caminho)] do que o fork mudou desde a base sem registrar na
    tabela do FORK.md. Um conflito num deles NÃO se resolve com --theirs."""
    da_tabela = {c for c, _ in tabela}
    return [
        (st, c)
        for st, c in nome_status(fork, base, "HEAD")
        if c not in da_tabela
        and not FORA_DA_TABELA_ESPERADO.match(c)
        and not (st == "D" and APAGADOS_DE_PROPOSITO.search(c))
    ]


def tipos_tocados(fork, base, alvo, caminhos):
    """Os tipos do app que aparecem nas linhas mudadas ou no cabeçalho do
    trecho (o `pub struct X {` que envolve um campo mudado)."""
    diff = saida(fork, "diff", "-U0", base, alvo, "--", *caminhos)
    tocados = set()
    for linha in diff.splitlines():
        if linha.startswith("@@"):
            alvo_da_linha = linha.split("@@", 2)[-1]
        elif linha.startswith(("+", "-")) and not linha.startswith(("+++", "---")):
            alvo_da_linha = linha
        else:
            continue
        for t in TIPOS_DO_APP:
            if re.search(rf"\b{t}\b", alvo_da_linha):
                tocados.add(t)
    return [t for t in TIPOS_DO_APP if t in tocados]


# ── marcadores ────────────────────────────────────────────────────────────


def contar_marcadores(fork, rev=None):
    """{arquivo: ocorrências} do comentário `OwCLI (fork)`, sem o FORK.md
    (que cita o marcador no texto). Sem rev, conta no working tree."""
    args = ["grep", "-c", "-F", MARCADOR]
    if rev:
        args.append(rev)
    args += ["--", ".", ":(exclude)FORK.md"]
    codigo, texto = git(fork, *args, ok=(0, 1))
    out = {}
    for linha in texto.splitlines():
        caminho, _, n = linha.rpartition(":")
        if rev and caminho.startswith(f"{rev}:"):
            caminho = caminho[len(rev) + 1 :]
        out[caminho] = int(n)
    return out


def bloco_de_marcadores(contagem, titulo):
    total = sum(contagem.values())
    linhas = [f"## {titulo}", "", f"**{total}** em {len(contagem)} arquivos.", ""]
    linhas += [f"- `{c}`: {n}" for c, n in sorted(contagem.items())]
    return linhas


# ── status ────────────────────────────────────────────────────────────────


def conflitos_previstos(fork, alvo):
    """(conflitos, aviso). Git 2.38+ prevê de verdade (merge-tree
    --write-tree); no git antigo, o modo de três árvores só lista o que mudou
    dos dois lados, que é candidato a conflito."""
    r = subprocess.run(
        ["git", "-C", str(fork), "merge-tree", "--write-tree", "--name-only", "--no-messages", "HEAD", alvo],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if r.returncode in (0, 1):
        # A primeira linha é a árvore resultante; o resto, os arquivos em conflito.
        arquivos = [l for l in r.stdout.splitlines()[1:] if l.strip()]
        return sorted(set(arquivos)), None
    if "write-tree" not in r.stderr and "usage" not in r.stderr.lower():
        raise SystemExit(f"git merge-tree falhou ({r.returncode}):\n{r.stderr.strip()}")
    base = saida(fork, "merge-base", "HEAD", alvo).strip()
    antigo = saida(fork, "merge-tree", base, "HEAD", alvo)
    candidatos, dos_dois = set(), False
    for linha in antigo.splitlines():
        if linha.startswith("changed in both"):
            dos_dois = True
        elif dos_dois and linha.startswith("  our "):
            candidatos.add(linha.split(None, 3)[-1])
            dos_dois = False
    return sorted(candidatos), (
        "git sem `merge-tree --write-tree` (precisa do 2.38+): a lista abaixo é de arquivos "
        "mudados dos dois lados, não de conflitos confirmados."
    )


def lista_ou_nada(itens, vazio="nenhum"):
    return [f"- {i}" for i in itens] if itens else [f"- {vazio}"]


def status(args):
    fork = args.fork.resolve()
    if git(fork, "rev-parse", "--git-dir", ok=(0, 128))[0] != 0:
        raise SystemExit(f"{fork} não é um repositório git (passe --fork)")
    remotos = saida(fork, "remote").split()
    if args.remoto not in remotos:
        raise SystemExit(f"o fork não tem o remoto `{args.remoto}` (tem: {', '.join(remotos) or 'nenhum'})")

    if not args.sem_fetch:
        # Só as tags rust-v*, sem as dos outros pacotes do upstream. Sem `+`:
        # tag do upstream não se move, e se mover é melhor parar e olhar.
        print(f"buscando as tags rust-v* de {args.remoto}…", file=sys.stderr, flush=True)
        git(fork, "fetch", "--no-tags", args.remoto, "refs/tags/rust-v*:refs/tags/rust-v*")

    estaveis = tags_estaveis(fork)
    if not estaveis:
        raise SystemExit("nenhuma tag rust-vX.Y.Z no fork (rode sem --sem-fetch)")
    base = next((t for t in estaveis if e_ancestral(fork, t)), None)
    if base is None:
        raise SystemExit("nenhuma tag estável é ancestral de HEAD: o fork não parece vir do upstream")
    mais_nova = estaveis[0]
    novas = [t for t in estaveis if versao(t) > versao(base)]

    alvo = args.alvo or mais_nova
    if not TAG_ESTAVEL.match(alvo):
        raise SystemExit(f"{alvo} não é tag estável rust-vX.Y.Z (o FORK.md só sincroniza por tag estável)")
    if alvo not in estaveis:
        raise SystemExit(f"a tag {alvo} não existe no fork (rode sem --sem-fetch)")

    ramo = saida(fork, "rev-parse", "--abbrev-ref", "HEAD").strip()
    cabeca = saida(fork, "rev-parse", "HEAD").strip()
    sujo = bool(saida(fork, "status", "--porcelain", "--untracked-files=no").strip())
    nossos = int(saida(fork, "rev-list", "--count", f"{base}..HEAD").strip())
    marcadores = contar_marcadores(fork, "HEAD")

    r = ["# OwCLI × upstream (openai/codex)", ""]
    r += [
        f"- **Fork:** `{fork}` — ramo `{ramo}`, HEAD `{cabeca[:10]}`"
        + (" (working tree com mudanças)" if sujo else ""),
        f"- **Base:** `{base}` + {nossos} commits nossos",
        f"- **Estável mais nova:** `{mais_nova}`",
        "- **Estáveis mais novas que a base:** "
        + (", ".join(f"`{t}`" for t in novas[:10]) + (f" (+{len(novas) - 10})" if len(novas) > 10 else "")
           if novas else "nenhuma"),
    ]

    if versao(alvo) <= versao(base):
        r += ["", f"O fork já está em `{base}`" + (f" (o alvo `{alvo}` não é mais novo)." if alvo != base else ".")]
        r += [""] + bloco_de_marcadores(marcadores, f'Marcadores "{MARCADOR}" em HEAD')
        print("\n".join(r))
        return 0 if not novas else HA_ATUALIZACAO

    trazidos = int(saida(fork, "rev-list", "--count", f"HEAD..{alvo}").strip())
    mudancas = nome_status(fork, base, alvo)
    mudados = {c for _, c in mudancas}
    r += [f"- **Alvo:** `{alvo}` — {trazidos} commits do upstream, {len(mudancas)} arquivos mudados desde `{base}`"]
    # As tags de release do upstream moram em ramos próprios: o ancestral
    # comum do merge não é a base, e as correções que eles copiaram para os
    # dois ramos aparecem como conflito mesmo sem nada nosso no arquivo.
    comum = saida(fork, "merge-base", "HEAD", alvo).strip()
    if comum != saida(fork, "rev-parse", f"{base}^{{commit}}").strip():
        r.append(f"- **Ancestral comum do merge:** `{comum[:10]}` (não é `{base}`: a tag vive num ramo de release)")

    # Arquivos de risco: os da tabela "Como reaplicar" do FORK.md de HEAD.
    tabela = tabela_do_fork(mostrar(fork, "HEAD", "FORK.md") or "")
    caminhos = [c for c, _ in tabela]
    numstat = {}
    if caminhos:
        for linha in saida(fork, "diff", "--numstat", base, alvo, "--", *caminhos).splitlines():
            mais, menos, caminho = linha.split("\t", 2)
            numstat[caminho] = (mais, menos)
    r += ["", '## Arquivos de risco (tabela "Como reaplicar" do FORK.md)', ""]
    r += [f"{len(numstat)} de {len(tabela)} mudaram no upstream entre `{base}` e `{alvo}`.", ""]
    r += ["| Arquivo | Upstream | Como reaplicar |", "|---|---|---|"]
    for caminho, reaplicar in tabela:
        if caminho in numstat:
            mais, menos = numstat[caminho]
            mudou = f"+{mais} −{menos}"
        elif caminho in mudados:
            mudou = "mudou"
        else:
            mudou = "igual"
        r.append(f"| `{caminho}` | {mudou} | {reaplicar} |")

    # O que o fork mudou sem marcador nem linha na tabela (o parágrafo do
    # OwCLI no NOTICE, por exemplo): o `--theirs` da skill o apagaria.
    soltos = fora_da_tabela(fork, base, tabela)
    fora = {c for _, c in soltos}
    r += ["", "## Arquivos que o fork mudou fora da tabela do FORK.md", ""]
    r += ["Fora de `codex-rs/ow-*`, do FORK.md, do Cargo.lock e dos apagados de propósito. "
          "Num conflito, **nada de `--theirs`**: reaplicar à mão e pôr o arquivo na tabela.", ""]
    r += lista_ou_nada([f"{st} `{c}`" for st, c in soltos])

    # Conflitos previstos, sem tocar no working tree.
    print("prevendo conflitos (git merge-tree)…", file=sys.stderr, flush=True)
    conflitos, aviso = conflitos_previstos(fork, alvo)
    da_tabela = set(caminhos)
    r += ["", "## Conflitos previstos (git merge-tree HEAD " + alvo + ")", ""]
    if aviso:
        r += [f"> {aviso}", ""]
    if conflitos:
        r += [f"{len(conflitos)} arquivos:", ""]
        for c in conflitos:
            nota = []
            if c in da_tabela:
                nota.append("da tabela do FORK.md")
            if c in fora:
                nota.append("**mudança do fork fora da tabela: nada de --theirs**")
            if c.endswith("Cargo.lock"):
                nota.append("regenerar, não mesclar à mão")
            r.append(f"- `{c}`" + (f" — {'; '.join(nota)}" if nota else ""))
    else:
        r.append("- nenhum")

    # Registro de features: flag nova ligada por padrão pode falar com a
    # internet e precisa entrar no DESLIGADOS do ow-launch.
    antes, depois = features(mostrar(fork, base, REGISTRO_DE_FEATURES)), features(mostrar(fork, alvo, REGISTRO_DE_FEATURES))
    lista = desligados(mostrar(fork, "HEAD", LISTA_DE_DESLIGADOS))
    r += ["", f"## Registro de features (`{REGISTRO_DE_FEATURES}`)", ""]
    if antes is None or depois is None:
        r.append(
            f"- **o registro não foi achado** em `{base if antes is None else alvo}` — procure "
            "`pub const FEATURES: &[FeatureSpec]` no codex-rs e corrija REGISTRO_DE_FEATURES neste script"
        )
    else:
        novas_f = sorted(set(depois) - set(antes))
        removidas = sorted(set(antes) - set(depois))
        mudadas = sorted(k for k in set(antes) & set(depois) if antes[k] != depois[k])
        r.append(f"{len(antes)} → {len(depois)} features; o ow-launch desliga {len(lista)}.")
        r += ["", "**Novas** (as ligadas por padrão primeiro — decidir se entram no `DESLIGADOS`):", ""]
        novas_f.sort(key=lambda k: depois[k][1] == "false")
        r += lista_ou_nada([f"`{k}` — {depois[k][0]}, padrão `{depois[k][1]}`" for k in novas_f], "nenhuma")
        r += ["", "**Removidas:**", ""]
        r += lista_ou_nada(
            [
                f"`{k}`"
                + (" — **está no DESLIGADOS do ow-launch: o `-c features.%s=false` aponta para chave que não existe mais**" % k
                   if k in lista else "")
                for k in removidas
            ],
            "nenhuma",
        )
        r += ["", "**Estágio ou padrão mudou:**", ""]
        r += lista_ou_nada(
            [
                f"`{k}` — {antes[k][0]}/`{antes[k][1]}` → {depois[k][0]}/`{depois[k][1]}`"
                + (" (desligada pelo ow-launch)" if k in lista else "")
                for k in mudadas
            ],
            "nenhuma",
        )

    # Workflows, dependabot e CODEOWNERS: o fork desliga os workflows
    # (gh workflow disable) e apagou os outros dois.
    r += ["", "## Workflows, dependabot e CODEOWNERS", ""]
    wf_novos = [c for s, c in mudancas if s == "A" and c.startswith(".github/workflows/")]
    wf_saidos = [c for s, c in mudancas if s == "D" and c.startswith(".github/workflows/")]
    donos = [f"{s} `{c}`" for s, c in mudancas if re.search(r"(^|/)(CODEOWNERS|dependabot\.ya?ml)$", c)]
    r += ["**Workflows novos** (desligar com `gh workflow disable <nome> -R pedro-canedo/owcli` depois do push):", ""]
    r += lista_ou_nada([f"`{c}`" for c in wf_novos])
    if wf_saidos:
        r += ["", "**Workflows removidos:**", ""] + [f"- `{c}`" for c in wf_saidos]
    r += ["", "**dependabot / CODEOWNERS** (o fork os apagou; se o upstream mexeu, apagar de novo):", ""]
    r += lista_ou_nada(donos)

    # model-provider: o `if` do OWCLI em provider.rs depende de capabilities().
    r += ["", f"## `{MODEL_PROVIDER}`", ""]
    r += lista_ou_nada([f"{s} `{c}`" for s, c in mudancas if c.startswith(MODEL_PROVIDER)], "sem mudanças")

    # Formato do pedido Responses que o gateway do app reescreve.
    r += ["", "## Formato do pedido Responses (o que `lr_owgw::reescritas` assume)", ""]
    resp = [(s, c) for s, c in mudancas if any(c == p or (p.endswith("/") and c.startswith(p)) for p in FORMATO_RESPONSES)]
    if resp:
        r += [f"- {s} `{c}`" for s, c in resp]
        diff = saida(fork, "diff", "-U0", base, alvo, "--", *[c for _, c in resp])
        linhas = [l for l in diff.splitlines() if l.startswith(("+", "-")) and not l.startswith(("+++", "---"))]
        hits = [f"`{t}` ({n})" for t in TERMOS_RESPONSES if (n := sum(t in l for l in linhas))]
        r += ["", "Termos sensíveis nas linhas mudadas: " + (", ".join(hits) if hits else "nenhum") + "."]
        r.append("Conferir o papel `developer` (unificar_sistema), o `summary` do raciocínio e os tipos de tool call (reparar_chamadas).")
    else:
        r.append("- sem mudanças")

    # app-server: os métodos e os tipos que o histórico do app usa.
    r += ["", "## app-server (o histórico do app: thread/*)", ""]
    m_antes = metodos(mostrar(fork, base, METODOS_DO_APP_SERVER))
    m_depois = metodos(mostrar(fork, alvo, METODOS_DO_APP_SERVER))
    if not m_antes or not m_depois:
        r.append(f"- **os métodos não foram achados** em `{METODOS_DO_APP_SERVER}`: conferir à mão")
    else:
        v_antes, v_depois = set(m_antes.values()), set(m_depois.values())
        sumidos = [m for m in METODOS_DO_APP if m != "initialize" and m in v_antes and m not in v_depois]
        if sumidos:
            r.append("- **métodos que o app usa e sumiram:** " + ", ".join(f"`{m}`" for m in sumidos))
        novos_m = sorted(m for m in v_depois - v_antes if m.startswith("thread/"))
        saidos_m = sorted(m for m in v_antes - v_depois if m.startswith("thread/"))
        r.append("- thread/* novos: " + (", ".join(f"`{m}`" for m in novos_m) or "nenhum"))
        r.append("- thread/* removidos: " + (", ".join(f"`{m}`" for m in saidos_m) or "nenhum"))
    proto = [c for _, c in mudancas if c.startswith(PROTOCOLO_DO_APP_SERVER)]
    tocados = tipos_tocados(fork, base, alvo, proto) if proto else []
    r.append(f"- {len(proto)} arquivos mudados em `{PROTOCOLO_DO_APP_SERVER}`")
    r.append(
        "- tipos que o app lê e que mudaram: "
        + (", ".join(f"`{t}`" for t in tocados) + " — conferir `src-tauri/src/owcli_historico.rs`" if tocados else "nenhum")
    )
    o_antes = variantes_do_enum(mostrar(fork, base, ARQUIVO_DAS_ORIGENS), ENUM_DAS_ORIGENS)
    o_alvo = variantes_do_enum(mostrar(fork, alvo, ARQUIVO_DAS_ORIGENS), ENUM_DAS_ORIGENS)
    no_app = origens_do_app(HISTORICO_DO_APP.read_text(encoding="utf-8") if HISTORICO_DO_APP.is_file() else None)
    if o_alvo is None:
        r.append(f"- **`{ENUM_DAS_ORIGENS}` não foi achado** em `{ARQUIVO_DAS_ORIGENS}` no alvo: conferir à mão "
                 "(e corrigir ARQUIVO_DAS_ORIGENS neste script)")
    else:
        novas_o = [o for o in o_alvo if o not in (o_antes or [])]
        saidas_o = [o for o in (o_antes or []) if o not in o_alvo]
        r.append(f"- `{ENUM_DAS_ORIGENS}` (as origens que a varredura do excluir pede): "
                 + ", ".join(f"`{o}`" for o in o_alvo))
        if novas_o or saidas_o:
            r.append("  - mudou: " + ", ".join([f"+`{o}`" for o in novas_o] + [f"−`{o}`" for o in saidas_o]))
        if no_app is None:
            r.append("  - **`TODAS_AS_ORIGENS` não foi achada** em `src-tauri/src/owcli_historico.rs`")
        elif set(no_app) != set(o_alvo):
            r.append("  - **o `TODAS_AS_ORIGENS` do app difere do alvo** (faltam: "
                     + (", ".join(f"`{o}`" for o in o_alvo if o not in no_app) or "nenhuma")
                     + "; sobram: "
                     + (", ".join(f"`{o}`" for o in no_app if o not in o_alvo) or "nenhuma")
                     + ") — atualizar o app junto com o pin")
        else:
            r.append("  - o `TODAS_AS_ORIGENS` do app bate com o alvo")

    r += [""] + bloco_de_marcadores(marcadores, f'Marcadores "{MARCADOR}" em HEAD')
    r += ["", "Depois do merge: `python scripts/owcli-upstream.py marcadores` tem de dar o mesmo total."]
    print("\n".join(r))
    return HA_ATUALIZACAO


def marcadores(args):
    fork = args.fork.resolve()
    contagem = contar_marcadores(fork, args.rev)
    titulo = f'Marcadores "{MARCADOR}" em ' + (f"`{args.rev}`" if args.rev else "working tree")
    print("\n".join(bloco_de_marcadores(contagem, titulo)))
    return 0


def main(argv):
    # O console do Windows não é UTF-8 quando a saída vai para um pipe.
    for fluxo in (sys.stdout, sys.stderr):
        try:
            fluxo.reconfigure(encoding="utf-8")
        except (AttributeError, ValueError):
            pass
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="comando", required=True)

    def comum(s):
        s.add_argument("--fork", type=Path, default=Path(os.environ.get("OWCLI_FORK", FORK_PADRAO)),
                       help=f"o clone do fork (padrão: $OWCLI_FORK ou {FORK_PADRAO})")

    s = sub.add_parser("status", help="o que a tag alvo traz e o que trava a sincronização")
    comum(s)
    s.add_argument("--alvo", help="tag estável rust-vX.Y.Z (padrão: a mais nova)")
    s.add_argument("--remoto", default=REMOTO_PADRAO, help="o remoto do openai/codex (padrão: upstream)")
    s.add_argument("--sem-fetch", action="store_true", help="não busca as tags (usa as que o fork já tem)")
    m = sub.add_parser("marcadores", help=f'conta os comentários "{MARCADOR}"')
    comum(m)
    m.add_argument("--rev", help="conta nesta revisão em vez do working tree")
    args = p.parse_args(argv)
    return {"status": status, "marcadores": marcadores}[args.comando](args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
