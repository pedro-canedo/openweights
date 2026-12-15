// Os modelos do Strata fora do Descobrir: a seção em Meus Modelos
// (conversar, remover) e o cartão no Servidor Local (o que está no ar, o
// endereço para outros programas, parar e o log).

import { useEffect, useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../../lib/format";
import { navigate } from "../../lib/nav";
import { errorMessage } from "../../lib/serverSession";
import {
  getStrataSnapshot,
  parar,
  strataInstalados,
  strataLog,
  strataRemover,
  subscribeStrata,
  type ModeloInstalado,
} from "../../lib/strata";
import { Badge, Button } from "../ui/Button";
import { Card, StatusDot } from "../ui/Shell";
import { CopyValue } from "../ui/Copy";

/** Meus Modelos → Strata. Não aparece em quem nunca baixou um. */
export function StrataMeusModelos() {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const [modelos, setModelos] = useState<ModeloInstalado[]>([]);
  const [removendo, setRemovendo] = useState<{ id: string; gb: number | null } | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [falha, setFalha] = useState("");

  const carregar = () => void strataInstalados().then(setModelos).catch(() => setModelos([]));
  useEffect(carregar, [snap.download?.running]);

  if (modelos.length === 0) return null;

  const pedirRemocao = async (id: string) => {
    setFalha("");
    setOcupado(true);
    try {
      const r = await strataRemover(id, false);
      const plano = r.plan as { gb?: number } | undefined;
      setRemovendo({ id, gb: plano?.gb ?? null });
    } catch (e) {
      setFalha(errorMessage(e));
    } finally {
      setOcupado(false);
    }
  };

  const remover = async () => {
    if (!removendo) return;
    setOcupado(true);
    try {
      await strataRemover(removendo.id, true);
      setRemovendo(null);
      carregar();
    } catch (e) {
      setFalha(errorMessage(e));
    } finally {
      setOcupado(false);
    }
  };

  return (
    <section aria-labelledby="strata-meus-modelos" className="mt-8">
      <h2 id="strata-meus-modelos" className="text-sm font-semibold text-ink">
        {t("strata.myModels")}
      </h2>
      <p className="mt-0.5 text-[12px] text-dim">{t("strata.myModelsHint")}</p>
      {falha && <p role="alert" className="mt-2 text-[12px] break-words text-bad">{falha}</p>}
      <ul className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-2">
        {modelos.map((m) => (
          <li key={m.id} className="flex flex-col gap-2 rounded-xl border border-edge bg-panel p-4">
            <div className="flex items-center gap-2">
              <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-ink">{m.id}</span>
              <Badge tone="accent">Strata</Badge>
              {m.imagens && <Badge>{t("strata.readsPictures")}</Badge>}
            </div>
            {m.contexto != null && (
              <p className="text-[11px] tabular-nums text-dim">
                {t("strata.contextOf", { n: formatNumber(m.contexto) })}
              </p>
            )}
            {removendo?.id === m.id ? (
              <div className="flex flex-wrap items-center gap-2">
                <span className="flex-1 text-[12px]">
                  {removendo.gb != null
                    ? t("strata.removeConfirm", { gb: formatNumber(removendo.gb, 1) })
                    : t("strata.removeConfirmNoSize")}
                </span>
                <Button size="sm" variant="danger" busy={ocupado} onClick={() => void remover()}>
                  {t("strata.remove")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setRemovendo(null)}>
                  {t("common.cancel")}
                </Button>
              </div>
            ) : (
              <div className="flex gap-2">
                <Button size="sm" variant="primary" onClick={() => navigate("chat", { chatModel: `strata:${m.id}` })}>
                  {t("discover.chat")}
                </Button>
                <Button size="sm" variant="ghost" icon="trash" disabled={ocupado} onClick={() => void pedirRemocao(m.id)}>
                  {t("strata.remove")}
                </Button>
              </div>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Servidor Local → o Strata no ar, para usar de outros programas. */
export function StrataNoAr() {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const [log, setLog] = useState<string[] | null>(null);
  const s = snap.servidor;
  if (!s) return null;
  const pronto = s.estado.kind === "pronto";
  return (
    <Card
      title={
        <span className="flex items-center gap-2">
          <StatusDot tone={pronto ? "ok" : "busy"} pulse={!pronto} />
          Strata · {s.modelo}
        </span>
      }
      hint={t("strata.serverHint")}
      action={
        <Button size="sm" variant="ghost" onClick={() => void parar()}>
          {t("strata.stop")}
        </Button>
      }
    >
      <div className="flex flex-col gap-2 text-[13px]">
        <dl className="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2">
          <dt className="text-[12px] text-dim">{t("strata.address")}</dt>
          <dd className="min-w-0"><CopyValue value={s.url} /></dd>
          <dt className="text-[12px] text-dim">{t("strata.apiKey")}</dt>
          <dd className="min-w-0"><CopyValue value={s.chave} /></dd>
          <dt className="text-[12px] text-dim">{t("strata.modelName")}</dt>
          <dd className="min-w-0"><CopyValue value={s.modelo} /></dd>
        </dl>
        <p className="text-[12px] text-dim">{t("strata.serverKeyHint")}</p>
        <div>
          <Button
            size="sm"
            variant="ghost"
            aria-expanded={log != null}
            onClick={() => (log ? setLog(null) : void strataLog().then(setLog).catch(() => setLog([])))}
          >
            {t("strata.showLog")}
          </Button>
        </div>
        {log && (
          <pre className="max-h-56 overflow-auto rounded-lg bg-panel2 p-2 text-[11px] whitespace-pre-wrap text-dim">
            {log.length ? log.join("\n") : t("strata.noLog")}
          </pre>
        )}
      </div>
    </Card>
  );
}
