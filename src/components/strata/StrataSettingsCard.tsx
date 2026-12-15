// O Strata nas Configurações: versão, atualização (sozinha por padrão), a
// pasta dos modelos, o modelo no ar e desinstalar.
//
// O que a pessoa precisa decidir é pouco — atualizar sozinho ou não, e se
// desinstalar leva os modelos junto. O resto é informação.

import { useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { formatBytes } from "../../lib/format";
import {
  atualizarEstado,
  getStrataSnapshot,
  parar,
  preparar,
  strataAtualizar,
  strataAutoUpdate,
  strataDesinstalar,
  strataVerificarAtualizacao,
  subscribeStrata,
  type Verificacao,
} from "../../lib/strata";
import { errorMessage } from "../../lib/serverSession";
import { Button } from "../ui/Button";
import { Card, Row, StatusDot } from "../ui/Shell";

function aBaixar(v: Verificacao): number {
  const num = (x: unknown) => (typeof x === "number" ? x : 0);
  const motor = v.engine.status === "current" ? 0 : num(v.engine.download_bytes);
  const control = v.control.status === "current" ? 0 : num(v.control.download_bytes);
  return motor + control;
}

export default function StrataSettingsCard() {
  const { t } = useTranslation();
  const snap = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  const e = snap.estado;
  const [verificacao, setVerificacao] = useState<Verificacao | null>(null);
  const [ocupado, setOcupado] = useState<null | "check" | "update" | "remove">(null);
  const [falha, setFalha] = useState("");
  const [confirmarRemocao, setConfirmarRemocao] = useState(false);
  const [levarModelos, setLevarModelos] = useState(false);

  const fazer = async (qual: "check" | "update" | "remove", f: () => Promise<void>) => {
    setOcupado(qual);
    setFalha("");
    try {
      await f();
    } catch (err) {
      setFalha(errorMessage(err));
    } finally {
      setOcupado(null);
    }
  };

  if (!e) return null;

  if (!e.suportado) {
    return (
      <Card title="Strata" hint={t("strata.settingsHint")}>
        <p className="text-[13px] text-dim">{t("strata.unsupported")}</p>
      </Card>
    );
  }

  if (!e.instalado) {
    return (
      <Card title="Strata" hint={t("strata.settingsHint")}>
        <div className="flex items-center gap-3">
          <StatusDot tone="off" />
          <p className="flex-1 text-[13px] text-dim">{t("strata.notPrepared")}</p>
          <Button size="sm" busy={snap.preparando} onClick={() => void preparar()}>
            {t("strata.prepareNow")}
          </Button>
        </div>
        {snap.erro && <p role="alert" className="mt-2 text-[12px] break-words text-bad">{snap.erro}</p>}
      </Card>
    );
  }

  const servidor = snap.servidor;
  const pendente = verificacao ? aBaixar(verificacao) : 0;

  return (
    <Card
      title="Strata"
      hint={t("strata.settingsHint")}
      action={
        <Button size="sm" busy={ocupado === "check"} onClick={() => void fazer("check", async () => setVerificacao(await strataVerificarAtualizacao()))}>
          {t("strata.checkUpdates")}
        </Button>
      }
    >
      <div className="flex flex-col gap-2 text-[13px]">
        <Row label={t("strata.version")}>
          <span className="tabular-nums">{e.versao}</span>
          {!e.motor && <span className="ml-2 text-[12px] text-warn">{t("strata.noEngine")}</span>}
        </Row>
        <Row label={t("strata.modelsFolder")}>
          <span className="break-all text-[12px] text-dim">{e.pastaDeDados}</span>
        </Row>
        <Row label={t("strata.running")}>
          {servidor ? (
            <span className="flex items-center gap-2">
              <StatusDot tone={servidor.estado.kind === "pronto" ? "ok" : "busy"} pulse={servidor.estado.kind !== "pronto"} />
              <span className="font-medium">{servidor.modelo}</span>
              <span className="text-[12px] text-dim">{servidor.url}</span>
              <Button size="sm" variant="ghost" onClick={() => void parar()}>
                {t("strata.stop")}
              </Button>
            </span>
          ) : (
            <span className="text-dim">{t("strata.nothingRunning")}</span>
          )}
        </Row>

        {verificacao && (
          <div className="flex items-center gap-3 rounded-lg border border-edge p-3">
            {pendente > 0 ? (
              <>
                <p className="flex-1">{t("strata.updateAvailable", { size: formatBytes(pendente) })}</p>
                <Button
                  size="sm"
                  variant="primary"
                  busy={ocupado === "update"}
                  onClick={() =>
                    void fazer("update", async () => {
                      await strataAtualizar();
                      setVerificacao(null);
                      await atualizarEstado();
                    })
                  }
                >
                  {t("strata.update")}
                </Button>
              </>
            ) : (
              <p className="flex-1 text-dim">{t("strata.upToDate")}</p>
            )}
          </div>
        )}

        <label className="mt-1 flex items-center gap-2">
          <input
            type="checkbox"
            checked={e.autoUpdate}
            onChange={(ev) => void strataAutoUpdate(ev.target.checked).then(atualizarEstado)}
          />
          <span>{t("strata.autoUpdate")}</span>
        </label>

        {falha && <p role="alert" className="text-[12px] break-words text-bad">{falha}</p>}

        <div className="mt-2 border-t border-edge pt-3">
          {confirmarRemocao ? (
            <div className="flex flex-col gap-2">
              <p>{t("strata.uninstallConfirm")}</p>
              <label className="flex items-center gap-2 text-[12px]">
                <input type="checkbox" checked={levarModelos} onChange={(ev) => setLevarModelos(ev.target.checked)} />
                {t("strata.uninstallModels")}
              </label>
              <div className="flex gap-2">
                <Button
                  size="sm"
                  variant="danger"
                  busy={ocupado === "remove"}
                  onClick={() =>
                    void fazer("remove", async () => {
                      await strataDesinstalar(levarModelos);
                      setConfirmarRemocao(false);
                      await atualizarEstado();
                    })
                  }
                >
                  {t("strata.uninstall")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setConfirmarRemocao(false)}>
                  {t("common.cancel")}
                </Button>
              </div>
            </div>
          ) : (
            <Button size="sm" variant="ghost" icon="trash" onClick={() => setConfirmarRemocao(true)}>
              {t("strata.uninstall")}
            </Button>
          )}
        </div>
        <p className="text-[11px] text-dim">{t("strata.credits")}</p>
      </div>
    </Card>
  );
}
