// O Descobrir do Strata: modelos MoE grandes que rodam nesta máquina
// repartidos entre a placa, a RAM e o SSD.
//
// A mesma forma do Descobrir do Hugging Face — a lista escolhe, o painel
// decide —, com o veredito do próprio Strata para ESTA máquina em cada
// tamanho ("Cabe", "Mais lento", "Não cabe") e um botão só: "Baixar e
// conversar". Preparar o Strata (programa e motor da placa) acontece dentro
// dele, na primeira vez; ao terminar, o chat abre com o modelo.

import { Fragment, useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../../lib/format";
import { navigate } from "../../lib/nav";
import {
  baixar,
  cabe,
  cancelar,
  emAndamento,
  getStrataSnapshot,
  ordenarCatalogo,
  strataCatalogo,
  strataPlano,
  subscribeStrata,
  tamanhoSugerido,
  type Cabe,
  recomendacao,
  tentarDeNovo,
  type Familia,
  type Pedido,
  type Plano,
  type Tamanho,
} from "../../lib/strata";
import { errorMessage } from "../../lib/serverSession";
import { Badge, Button, type BadgeTone } from "../ui/Button";
import { Split } from "../ui/Split";

const TOM: Record<Exclude<Cabe, "semDado">, BadgeTone> = { recomendado: "accent", cabe: "ok", maisLento: "warn" };
const ROTULO: Record<Exclude<Cabe, "semDado">, string> = {
  recomendado: "strata.recommended",
  cabe: "strata.fits",
  maisLento: "strata.slower",
};
const DICA: Record<Exclude<Cabe, "semDado">, string> = {
  recomendado: "strata.recommendedHint",
  cabe: "strata.fitsHint",
  maisLento: "strata.slowerHint",
};

function gb(n: number | null | undefined): string {
  return n == null ? "—" : `${formatNumber(Math.round(n * 10) / 10, Number.isInteger(n) ? 0 : 1)} GB`;
}

function Selo({ t: tamanho }: { t: Tamanho }) {
  const { t } = useTranslation();
  const c = cabe(tamanho);
  if (c === "semDado") return null;
  // O aviso do próprio Strata (em inglês) explica melhor que o texto geral.
  const aviso = recomendacao(tamanho)?.avisos[0];
  return (
    <Badge tone={TOM[c]} title={c === "maisLento" && aviso ? aviso : t(DICA[c])}>
      {t(ROTULO[c])}
    </Badge>
  );
}

export default function StrataDiscover({ alternador }: { alternador: ReactNode }) {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const [familias, setFamilias] = useState<Familia[] | null>(null);
  const [carregando, setCarregando] = useState(false);
  const [falha, setFalha] = useState("");
  const [selecionada, setSelecionada] = useState<string | null>(null);
  const pediu = useRef(false);

  const carregar = () => {
    pediu.current = true;
    setCarregando(true);
    setFalha("");
    strataCatalogo()
      .then((c) => {
        const ordenadas = ordenarCatalogo(c);
        setFamilias(ordenadas);
        setSelecionada((atual) => atual ?? ordenadas[0]?.family ?? null);
      })
      .catch((e) => setFalha(errorMessage(e)))
      .finally(() => setCarregando(false));
  };

  // Com o Strata já preparado, o catálogo é local e rápido: abre direto.
  useEffect(() => {
    if (!pediu.current && snap.estado?.instalado) carregar();
  }, [snap.estado?.instalado]);

  // Um download terminou: o catálogo ganha o "instalado".
  const terminou = snap.download && !snap.download.running;
  useEffect(() => {
    if (terminou && familias) carregar();
  }, [terminou]);

  const suportado = snap.estado?.suportado ?? true;
  const familia = familias?.find((f) => f.family === selecionada) ?? null;

  const cabecalho = (
    <div className="shrink-0 px-4 pt-5 pb-3">
      {alternador}
      <h1 className="mt-3 text-base font-semibold">{t("strata.title")}</h1>
      <p className="mt-0.5 text-[12px] leading-relaxed text-dim">{t("strata.subtitle")}</p>
    </div>
  );

  if (!suportado) {
    return (
      <div className="flex h-full flex-col">
        {cabecalho}
        <div className="mx-4 rounded-xl border border-dashed border-edge p-6 text-[13px] leading-relaxed text-dim">
          {t("strata.unsupported")}
        </div>
      </div>
    );
  }

  if (!familias) {
    return (
      <div className="flex h-full flex-col">
        {cabecalho}
        <div className="mx-4 flex max-w-xl flex-col gap-3 rounded-xl border border-edge bg-panel p-5">
          <p className="text-[13px] leading-relaxed text-ink">{t("strata.intro")}</p>
          <p className="text-[12px] leading-relaxed text-dim">{t("strata.introPrivacy")}</p>
          {falha && (
            <p role="alert" className="text-[12px] break-words text-bad">
              {falha}
            </p>
          )}
          <div className="flex items-center gap-3">
            <Button variant="primary" icon="sparkles" busy={carregando} onClick={carregar}>
              {t("strata.showModels")}
            </Button>
            {carregando && <Preparo />}
          </div>
          {!snap.estado?.instalado && !carregando && (
            <p className="text-[11px] text-dim">{t("strata.showModelsHint")}</p>
          )}
        </div>
      </div>
    );
  }

  const lista = (
    <div className="flex h-full min-h-0 flex-col">
      {cabecalho}
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-4">
        <ul className="flex flex-col gap-1" aria-label={t("strata.families")}>
          {familias.map((f) => {
            const melhor = tamanhoSugerido(f);
            const instalados = f.sizes.filter((s) => s.installed).length;
            const ativa = f.family === selecionada;
            return (
              <li key={f.family}>
                <button
                  type="button"
                  aria-current={ativa || undefined}
                  onClick={() => setSelecionada(f.family)}
                  className={`flex w-full flex-col gap-1 rounded-xl px-3 py-2.5 text-left transition-colors ${
                    ativa ? "bg-panel2" : "hover:bg-panel2/60"
                  }`}
                >
                  <span className="flex items-center gap-2">
                    <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-ink">
                      {f.title}
                    </span>
                    {instalados > 0 && <Badge tone="accent">{t("strata.installed")}</Badge>}
                    {melhor && <Selo t={melhor} />}
                  </span>
                  <span className="line-clamp-2 text-[11px] leading-relaxed text-dim">{f.about}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );

  const detalhe = (
    <div className="h-full min-w-0 overflow-y-auto">
      {familia ? (
        <DetalheDaFamilia key={familia.family} familia={familia} />
      ) : (
        <div className="flex h-full items-center justify-center px-6">
          <p className="max-w-xs text-center text-[13px] text-dim">{t("discover.pickOne")}</p>
        </div>
      )}
    </div>
  );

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

/** A etapa de preparar o Strata (programa e motor), em uma linha. */
function Preparo() {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const ev = snap.preparo;
  if (!ev) return <span className="text-[12px] text-dim">{t("strata.preparing")}</span>;
  if (ev.kind === "progresso" && ev.total > 0) {
    const pct = Math.round((ev.feitos / ev.total) * 100);
    return (
      <span role="status" className="text-[12px] tabular-nums text-dim">
        {t("strata.preparingPct", { what: ev.rotulo, pct })}
      </span>
    );
  }
  return (
    <span role="status" className="text-[12px] text-dim">
      {t("strata.preparing")}
    </span>
  );
}

function DetalheDaFamilia({ familia }: { familia: Familia }) {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const [plano, setPlano] = useState<{ pedido: Pedido; plano: Plano } | null>(null);
  const [pensando, setPensando] = useState<string | null>(null);
  const [falha, setFalha] = useState("");

  const pedirPlano = async (s: Tamanho) => {
    const pedido: Pedido = { familia: familia.family, modelo: s.model };
    setPensando(s.model);
    setFalha("");
    try {
      setPlano({ pedido, plano: await strataPlano(pedido) });
    } catch (e) {
      setFalha(errorMessage(e));
    } finally {
      setPensando(null);
    }
  };

  const confirmar = async () => {
    if (!plano) return;
    // O fim (abrir o chat, ou avisar de outra tela) é do App: o download
    // leva muito mais do que alguém fica olhando esta tela.
    const s = familia.sizes.find((x) => x.model === plano.pedido.modelo);
    setPlano(null);
    await baixar(plano.pedido, s?.id);
  };

  const atual = emAndamento(snap);
  const baixandoAqui = (s: Tamanho) => atual?.familia === familia.family && atual?.modelo === s.model;
  const ocupado = atual != null || snap.estado?.baixando === true;

  return (
    <div className="flex flex-col gap-4 px-6 py-5">
      <div>
        <h2 className="text-lg font-semibold text-ink">{familia.title}</h2>
        <p className="mt-1 text-[13px] leading-relaxed text-dim">{familia.about}</p>
        <div className="mt-2 flex flex-wrap gap-1.5">
          {familia.images && <Badge>{t("strata.readsPictures")}</Badge>}
          {familia.experimental && <Badge tone="warn">{t("strata.experimental")}</Badge>}
        </div>
      </div>

      {(falha || snap.erro) && (
        <p role="alert" className="rounded-lg border border-bad/40 p-3 text-[12px] break-words text-bad">
          {falha || snap.erro}
        </p>
      )}

      <table className="w-full text-left text-[13px]">
        <caption className="sr-only">{t("strata.sizesOf", { name: familia.title })}</caption>
        <thead className="text-[11px] text-dim">
          <tr>
            <th scope="col" className="py-1.5 pr-3 font-medium">{t("strata.size")}</th>
            <th scope="col" className="py-1.5 pr-3 font-medium">{t("strata.download")}</th>
            <th scope="col" className="py-1.5 pr-3 font-medium">{t("strata.memory")}</th>
            <th scope="col" className="py-1.5 pr-3 font-medium">{t("strata.onThisPc")}</th>
            <th scope="col" className="py-1.5"><span className="sr-only">{t("strata.actions")}</span></th>
          </tr>
        </thead>
        <tbody>
          {familia.sizes.map((s) => (
            <Fragment key={s.model}>
              <tr className="border-t border-edge align-middle">
                <th scope="row" className="py-2.5 pr-3 font-medium text-ink">
                  {s.model}
                  {s.about && <span className="block text-[11px] font-normal text-dim">{s.about}</span>}
                </th>
                <td className="py-2.5 pr-3 tabular-nums">{gb(s.download_gb)}</td>
                <td className="py-2.5 pr-3 tabular-nums">{gb(s.ram_needed_gb)}</td>
                <td className="py-2.5 pr-3"><Selo t={s} /></td>
                <td className="py-2.5 text-right">
                  {s.installed ? (
                    <Button size="sm" variant="primary" onClick={() => navigate("chat", { chatModel: `strata:${s.id}` })}>
                      {t("discover.chat")}
                    </Button>
                  ) : baixandoAqui(s) ? (
                    <Progresso onCancel={() => void cancelar()} />
                  ) : (
                    <Button
                      size="sm"
                      variant="primary"
                      icon="download"
                      disabled={ocupado}
                      busy={pensando === s.model}
                      onClick={() => void pedirPlano(s)}
                    >
                      {t("strata.downloadAndChat")}
                    </Button>
                  )}
                </td>
              </tr>
              {/* Logo abaixo da linha que pediu: no fim da tabela, numa família
                  com 15 tamanhos, o plano abria fora da tela e o clique parecia
                  não fazer nada. */}
              {plano?.pedido.modelo === s.model && (
                <tr>
                  <td colSpan={5} className="pb-3">
                    <PlanoDoDownload
                      plano={plano.plano}
                      primeiraVez={!snap.estado?.motor}
                      onConfirm={() => void confirmar()}
                      onCancel={() => setPlano(null)}
                    />
                  </td>
                </tr>
              )}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function PlanoDoDownload({
  plano,
  primeiraVez,
  onConfirm,
  onCancel,
}: {
  plano: Plano;
  primeiraVez: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const p = plano.plan;
  const semEspaco = Boolean(p?.disk_short);
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.scrollIntoView({ block: "nearest" });
    // O foco vai para o Baixar (ou o Cancelar, sem espaço): o teclado segue de
    // onde o plano abriu.
    el.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus({ preventScroll: true });
  }, []);
  return (
    <section
      ref={ref}
      aria-label={t("strata.planTitle")}
      className="flex flex-col gap-2 rounded-xl border border-edge bg-panel p-4 text-[13px]"
    >
      <h3 className="font-semibold text-ink">{t("strata.planTitle")}</h3>
      {p && (
        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-[12px]">
          <dt className="text-dim">{t("strata.download")}</dt>
          <dd className="tabular-nums">{gb(p.download_left_gb ?? p.download_gb)}</dd>
          {p.disk_free_gb != null && (
            <>
              <dt className="text-dim">{t("strata.diskFree")}</dt>
              <dd className="tabular-nums">{gb(p.disk_free_gb)}</dd>
            </>
          )}
          {p.takes && (
            <>
              <dt className="text-dim">{t("strata.takes")}</dt>
              <dd>{p.takes}</dd>
            </>
          )}
          {p.license && (
            <>
              <dt className="text-dim">{t("strata.license")}</dt>
              <dd className="break-words">{p.license}</dd>
            </>
          )}
        </dl>
      )}
      {primeiraVez && <p className="text-[12px] text-dim">{t("strata.firstTimeNote")}</p>}
      {semEspaco && (
        <p role="alert" className="text-[12px] text-bad">
          {p?.disk_short}
        </p>
      )}
      <div className="mt-1 flex gap-2">
        <Button variant="primary" icon="download" disabled={semEspaco} onClick={onConfirm}>
          {t("strata.confirmDownload")}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {t("common.cancel")}
        </Button>
      </div>
    </section>
  );
}

/** A barra do download em andamento, com o passo do Strata. */
export function Progresso({ onCancel }: { onCancel?: () => void }) {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const d = snap.download;
  // Antes do modelo, na primeira vez, vem o motor da placa: a barra mostra ele.
  const p = snap.preparando && !d && snap.preparo?.kind === "progresso" ? snap.preparo : null;
  const pct = Math.round(p ? (p.total > 0 ? (p.feitos / p.total) * 100 : 0) : (d?.percentual ?? 0));
  const rotulo = p ? p.rotulo : snap.preparando && !d ? t("strata.preparing") : d?.label || t("strata.downloading");
  const [log, setLog] = useState(false);
  const volume = d?.download
    ? t("strata.downloadAmount", {
        feito: formatNumber(Math.round(d.download.done_gb * 10) / 10, 1),
        total: formatNumber(Math.round(d.download.total_gb * 10) / 10, 1),
      }) + (snap.mbps != null && !snap.semAvanco ? ` · ${formatNumber(Math.round(snap.mbps), 0)} MB/s` : "")
    : null;
  if (snap.semAvanco && d) {
    return (
      <div role="alert" className="flex min-w-48 max-w-72 flex-col items-end gap-1 text-right">
        <span className="text-[12px] font-medium text-warn">{t("strata.stalled")}</span>
        <span className="text-[11px] text-dim">{t("strata.stalledHint", { volume: volume ?? "" })}</span>
        <div className="flex items-center gap-3">
          <button type="button" onClick={() => void tentarDeNovo()} className="text-[11px] text-ink underline">
            {t("common.retry")}
          </button>
          <button type="button" aria-expanded={log} onClick={() => setLog(!log)} className="text-[11px] text-dim underline hover:text-ink">
            {t("strata.showLog")}
          </button>
          {onCancel && (
            <button type="button" onClick={onCancel} className="text-[11px] text-dim underline hover:text-ink">
              {t("common.cancel")}
            </button>
          )}
        </div>
        {log && (
          <pre className="mt-1 max-h-40 w-72 overflow-auto whitespace-pre-wrap rounded bg-panel2 p-2 text-left text-[10px] text-dim">
            {d.last_lines.filter(Boolean).join("\n") || t("strata.noLog")}
          </pre>
        )}
      </div>
    );
  }
  return (
    <div className="flex min-w-48 flex-col items-end gap-1">
      <div className="flex w-full items-center gap-2">
        <div
          role="progressbar"
          aria-label={rotulo}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
          className="h-1.5 flex-1 overflow-hidden rounded-full bg-panel2"
        >
          <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${pct}%` }} />
        </div>
        <span className="text-[11px] tabular-nums text-dim">{pct}%</span>
      </div>
      <div className="flex items-center gap-2">
        <span className="max-w-56 truncate text-[11px] text-dim">{volume ? `${rotulo} · ${volume}` : rotulo}</span>
        {/* Preparando o motor ainda não há job do Strata para cancelar. */}
        {onCancel && !p && !(snap.preparando && !d) && (
          <button type="button" onClick={onCancel} className="text-[11px] text-dim underline hover:text-ink">
            {t("common.cancel")}
          </button>
        )}
      </div>
    </div>
  );
}
