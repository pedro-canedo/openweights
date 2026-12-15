// Tela Descobrir: busca de modelos GGUF no Hub, em duas colunas.
//
// A lista escolhe, o painel decide. Antes eram cards largos empilhados: cada
// modelo custava um terço da tela, comparar dois exigia rolar, e a única
// forma de ver as quantizações era abrir uma gaveta que cobria tudo — com o
// resultado de que, ao fechar, o lugar na lista se perdia. Com a lista
// estreita à esquerda e o detalhe fixo à direita, trocar de modelo é um
// clique e nada some do caminho.
//
// A primeira linha do resultado já vem selecionada: uma tela que abre com
// metade vazia esperando um clique desperdiça o que ela já sabe mostrar.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { ModelSummary } from "../lib/types";
import { searchModels, type SearchSort } from "../lib/api";
import { errorMessage } from "../lib/serverSession";
import { getMotor, subscribeMotor } from "../lib/motor";
import ModelListItem from "../components/discover/ModelListItem";
import ModelDetail from "../components/discover/ModelDetail";
import { Split } from "../components/ui/Split";
import Termo from "../components/ui/Termo";
import StrataDiscover from "../components/strata/StrataDiscover";

type Fonte = "hf" | "strata";

/** Hugging Face (GGUF, llama.cpp) ou Strata (MoEs grandes). Lembrado. */
function Alternador({ fonte, onChange }: { fonte: Fonte; onChange: (f: Fonte) => void }) {
  const { t } = useTranslation();
  const opcoes: { id: Fonte; rotulo: string }[] = [
    { id: "hf", rotulo: t("strata.sourceHf") },
    { id: "strata", rotulo: t("strata.sourceStrata") },
  ];
  return (
    <div role="radiogroup" aria-label={t("strata.sourceLabel")} className="flex rounded-xl border border-edge bg-panel p-0.5">
      {opcoes.map((o) => (
        <button
          key={o.id}
          type="button"
          role="radio"
          aria-checked={fonte === o.id}
          onClick={() => onChange(o.id)}
          className={`flex-1 rounded-lg px-3 py-1.5 text-[12px] font-medium transition-colors ${
            fonte === o.id ? "bg-panel2 text-ink" : "text-dim hover:text-ink"
          }`}
        >
          {o.rotulo}
        </button>
      ))}
    </div>
  );
}

const SORTS: SearchSort[] = ["trending", "downloads", "likes", "updated"];

const SORT_KEYS: Record<SearchSort, string> = {
  trending: "discover.sortTrending",
  downloads: "discover.sortDownloads",
  likes: "discover.sortLikes",
  updated: "discover.sortUpdated",
};

/** Tira o nome do formato da busca, deixando só o nome do modelo. */
function semFormato(q: string): string {
  return q
    .replace(/\b(mlx|ollama|safetensors|gptq|awq)\b/gi, "")
    .replace(/\s{2,}/g, " ")
    .trim();
}

export default function Discover() {
  const [fonte, setFonteState] = useState<Fonte>(() =>
    localStorage.getItem("ow.discover.fonte") === "strata" ? "strata" : "hf",
  );
  // Trocar o motor padrão (barra lateral) troca o catálogo aberto.
  useEffect(() => subscribeMotor(() => setFonteState(getMotor() === "strata" ? "strata" : "hf")), []);
  const setFonte = (f: Fonte) => {
    setFonteState(f);
    localStorage.setItem("ow.discover.fonte", f);
  };
  const alternador = <Alternador fonte={fonte} onChange={setFonte} />;
  if (fonte === "strata") return <StrataDiscover alternador={alternador} />;
  return <DiscoverHf alternador={alternador} />;
}

function DiscoverHf({ alternador }: { alternador: ReactNode }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  // O app roda arquivos GGUF pelo llama.cpp: MLX é o formato da Apple e não
  // roda aqui, e "tag" é vocabulário do Ollama.
  const outroFormato = /\b(mlx|ollama|safetensors|gptq|awq)\b/i.test(query);
  const [debounced, setDebounced] = useState("");
  const [sort, setSort] = useState<SearchSort>("trending");
  const [results, setResults] = useState<ModelSummary[] | null>(null);
  const [failed, setFailed] = useState("");
  const [reload, setReload] = useState(0);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const seq = useRef(0);

  // Debounce de 400 ms na digitação.
  useEffect(() => {
    const id = setTimeout(() => setDebounced(query), 400);
    return () => clearTimeout(id);
  }, [query]);

  // Busca (vazia = "em alta"); guarda contra respostas fora de ordem.
  useEffect(() => {
    const my = ++seq.current;
    setResults(null);
    setFailed("");
    searchModels(debounced, sort)
      .then((r) => {
        if (seq.current !== my) return;
        setResults(r);
        // O selecionado só muda quando sai do resultado: quem trocou a
        // ordenação continua olhando o mesmo modelo, se ele ainda está aí.
        setSelectedId((atual) =>
          atual && r.some((m) => m.id === atual) ? atual : (r[0]?.id ?? null),
        );
      })
      .catch((err) => {
        console.error(err);
        if (seq.current !== my) return;
        // O motivo fica guardado: um "algo deu errado" sem o que deu errado
        // não chega a quem poderia consertar, e foi assim que uma busca
        // quebrada virou um cartão mudo na tela.
        setFailed(errorMessage(err) || String(err) || "erro desconhecido");
        setResults([]);
        setSelectedId(null);
      });
  }, [debounced, sort, reload]);

  const selected = results?.find((m) => m.id === selectedId) ?? null;

  const lista = (
    <div className="flex h-full min-h-0 flex-col">
      <div className="shrink-0 px-4 pt-5 pb-3">
        {alternador}
        <h1 className="mt-3 text-base font-semibold">{t("discover.title")}</h1>
        <p className="mt-0.5 text-[12px] leading-relaxed text-dim">
          {t("discover.subtitle")} <Termo id="gguf" />
        </p>

        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("discover.searchPlaceholder")}
          aria-label={t("discover.searchPlaceholder")}
          className="mt-3 w-full rounded-xl border border-edge bg-panel px-3 py-2 text-[13px] outline-none placeholder:text-dim focus:border-accent"
        />

        <div className="mt-2 flex items-center gap-2">
          <span className="text-[11px] text-dim">{t("discover.sortBy")}</span>
          <select
            value={sort}
            onChange={(e) => setSort(e.target.value as SearchSort)}
            aria-label={t("discover.sortBy")}
            className="min-w-0 flex-1 rounded-lg border border-edge bg-panel px-2 py-1.5 text-[12px] text-ink outline-none focus:border-accent"
          >
            {SORTS.map((s) => (
              <option key={s} value={s}>
                {t(SORT_KEYS[s])}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        {failed ? (
          <div className="mx-2 rounded-xl border border-dashed border-edge p-6 text-center">
            <p className="text-[13px] text-dim">{t("common.error")}</p>
            <details className="mt-2 text-left text-[11px] text-dim">
              <summary className="cursor-pointer text-center">
                {t("comparison.details")}
              </summary>
              <p className="mt-1 break-words">{failed}</p>
            </details>
            <button
              onClick={() => setReload((n) => n + 1)}
              className="mt-3 rounded-lg border border-edge bg-panel px-3 py-1.5 text-[12px] font-medium text-ink transition-colors hover:border-accent"
            >
              {t("common.retry")}
            </button>
          </div>
        ) : results == null ? (
          <div className="flex flex-col gap-1">
            {Array.from({ length: 8 }).map((_, i) => (
              <div
                key={i}
                className="flex animate-pulse items-center gap-3 rounded-xl px-3 py-2.5"
              >
                <div className="h-[34px] w-[34px] shrink-0 rounded-lg bg-panel2" />
                <div className="min-w-0 flex-1">
                  <div className="h-3 w-3/5 rounded bg-panel2" />
                  <div className="mt-2 h-2.5 w-2/5 rounded bg-panel2" />
                </div>
              </div>
            ))}
          </div>
        ) : results.length === 0 ? (
          <div className="mx-2 rounded-xl border border-dashed border-edge p-6 text-center text-[13px] text-dim">
            {/* Procurar por "mlx" ou "ollama" não é erro de digitação: é
                alguém trazendo o vocabulário de outra ferramenta. Um beco
                sem saída aqui vira uma explicação e um caminho. */}
            {outroFormato ? (
              <div className="flex flex-col items-center gap-2">
                <p className="leading-relaxed">{t("discover.otherFormat")}</p>
                <button
                  type="button"
                  onClick={() => setQuery(semFormato(query))}
                  className="rounded-lg bg-accent-fill px-3 py-1.5 text-xs font-medium text-white transition-opacity hover:opacity-90"
                >
                  {t("discover.findGguf")}
                </button>
              </div>
            ) : (
              t("discover.empty")
            )}
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {results.map((m) => (
              <ModelListItem
                key={m.id}
                model={m}
                selected={m.id === selectedId}
                onSelect={() => setSelectedId(m.id)}
              />
            ))}
          </div>
        )}
      </div>
    </div>

  );

  const detalhe = (
    <div className="h-full min-w-0">
      {selected ? (
        <ModelDetail key={selected.id} model={selected} />
      ) : (
        <div className="flex h-full items-center justify-center px-6">
          <p className="max-w-xs text-center text-[13px] leading-relaxed text-dim">
            {t("discover.pickOne")}
          </p>
        </div>
      )}
    </div>
  );

  // A lista tem largura ajustável (arrastando ou pelas setas, com o foco no
  // divisor), lembrada entre visitas: nomes longos de repositório pedem mais
  // espaço, e uma tela grande dá espaço para o detalhe.
  return (
    <Split
      label={t("discover.splitWidth")}
      defaultSize={380}
      min={300}
      minSecond={420}
      storageKey="ow.discover.split"
      first={lista}
      second={detalhe}
      className="h-full"
    />
  );
}
