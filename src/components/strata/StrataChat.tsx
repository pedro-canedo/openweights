// O Strata no chat: a carga do modelo (que leva de segundos a minutos) e o
// cartão que explica uma falha, com o log ao alcance.
//
// Escolher um modelo `strata:` sobe o motor sob demanda; enquanto ele lê os
// pesos, a bolha diz isso — com o tempo e a etapa —, em vez de um "aguardando"
// que parece travado.

import { useState, useSyncExternalStore, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { duracao, getStrataSnapshot, strataLog, subscribeStrata } from "../../lib/strata";
import { navigate } from "../../lib/nav";
import { Button } from "../ui/Button";

/** "Carregando o modelo no Strata · 42 s"; sem carga, o `senao`. */
export function StrataCarga({ senao = null }: { senao?: ReactNode }) {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const e = snap.servidor?.estado;
  if (!e || e.kind !== "carregando") return <>{senao}</>;
  return (
    <span role="status" className="flex flex-col">
      <span>
        {t("strata.loadingModel")} · {duracao(e.segundos)}
      </span>
      <span className="text-[11px] text-dim">
        {e.etapa ?? t("strata.loadingHint")}
      </span>
    </span>
  );
}

/** A falha explicada: o que houve, tentar de novo e o log do Strata. */
export function StrataErroCard({ erro, onRetry }: { erro: string; onRetry?: () => void }) {
  const { t } = useTranslation();
  const [log, setLog] = useState<string[] | null>(null);
  return (
    <div role="alert" className="flex max-w-xl flex-col gap-2 rounded-xl border border-warn/40 bg-panel p-4 text-[13px]">
      <p className="font-medium text-ink">{t("strata.chatFailed")}</p>
      <p className="break-words text-dim">{erro.replace(/^Error:\s*/, "")}</p>
      <p className="text-[12px] text-dim">{t("strata.chatFailedHint")}</p>
      <div className="flex gap-2">
        {onRetry && (
          <Button size="sm" variant="primary" onClick={onRetry}>
            {t("common.retry")}
          </Button>
        )}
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
  );
}

/** O chip da barra de status: o Strata carregando ou no ar, e o modelo. */
export function StrataChip() {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const s = snap.servidor;
  if (!s) return null;
  const carregando = s.estado.kind === "carregando";
  return (
    <button
      type="button"
      onClick={() => navigate("server")}
      title={carregando ? t("strata.loadingModel") : t("strata.serverHint")}
      className="flex items-center gap-1.5 text-[11px] text-dim hover:text-ink"
    >
      <span className={`h-1.5 w-1.5 rounded-full ${carregando ? "animate-pulse bg-accent" : s.estado.kind === "pronto" ? "bg-ok" : "bg-bad"}`} />
      <span className="font-medium">Strata</span>
      <span className="max-w-40 truncate">{s.modelo}</span>
    </button>
  );
}
