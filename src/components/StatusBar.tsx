import { useEffect, useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { useDismiss } from "./ui/camada";
import { genStats } from "../lib/llama";
import { formatBytes, formatCount, formatNumber } from "../lib/format";
import MonitorPopover from "./monitor/MonitorPopover";
import Icon, { type IconName } from "./ui/Icon";
import { telemetryStore } from "./monitor/telemetryStore";
import { ClusterChip } from "./server/ClusterPanel";
import { getServerLive, type ServerLive } from "../lib/api";
import ModelosDoServidor from "./ModelosDoServidor";
import { StrataChip } from "./strata/StrataChat";
import { painelDeLogs, usePainelDeLogs } from "../lib/logs";

function Meter({ percent }: { percent: number }) {
  const p = Math.max(0, Math.min(100, percent));
  const color = p > 90 ? "bg-bad" : p > 70 ? "bg-warn" : "bg-accent";
  return (
    <div className="h-1.5 w-16 overflow-hidden rounded-full bg-panel2">
      <div
        className={`h-full rounded-full ${color} transition-[width] duration-700`}
        style={{ width: `${p}%` }}
      />
    </div>
  );
}

/**
 * Um medidor da barra: pictograma, barra e número.
 *
 * O nome do medidor sai da tela e vira `title` do ícone. Escrito por extenso,
 * "ENERGIA" e "DISCO" custavam mais largura que o próprio número, e a barra
 * inteira quebrava em duas linhas em telas menores — que é onde ela mais
 * precisa caber. O ícone diz o suficiente de relance; o nome exato responde
 * ao ponteiro do mouse, para quem precisar dele.
 *
 * `whitespace-nowrap` no número não é enfeite: sem ele "26 GB / 64 GB" quebra
 * no meio e a barra ganha altura, empurrando o conteúdo da página.
 */
function Stat({
  icon,
  label,
  percent,
  detail,
}: {
  icon: IconName;
  label: string;
  percent: number;
  detail: string;
}) {
  return (
    <div className="flex shrink-0 items-center gap-1.5" title={label}>
      <Icon name={icon} className="h-3.5 w-3.5 text-dim" title={label} />
      <Meter percent={percent} />
      <span className="whitespace-nowrap text-[11px] tabular-nums text-dim">
        {detail}
      </span>
    </div>
  );
}

export default function StatusBar() {
  const { t } = useTranslation();
  // Assinatura única de telemetria, compartilhada com o popover de monitor.
  const tel = useSyncExternalStore(
    telemetryStore.subscribe,
    telemetryStore.get,
  );
  const gen = useSyncExternalStore(genStats.subscribe, genStats.get);
  const [monitorOpen, setMonitorOpen] = useState(false);
  const logsAbertos = usePainelDeLogs();
  // Esc e clique fora fecham; o foco volta ao botão do monitor.
  // Fixado, o monitor fica aberto enquanto a pessoa trabalha: nem o clique
  // fora nem o Esc o fecham, e ele atravessa a troca de tela.
  const [monitorFixo, setMonitorFixo] = useState(false);
  const fecharMonitor = () => {
    setMonitorOpen(false);
    setMonitorFixo(false);
  };
  const monitorRef = useDismiss(monitorOpen && !monitorFixo, fecharMonitor);
  // O que o servidor está fazendo agora. Uma consulta só responde as três
  // perguntas que antes moravam três telas adiante — e capta o tráfego de
  // QUALQUER cliente, inclusive o harness batendo direto na API.
  const [live, setLive] = useState<ServerLive | null>(null);

  useEffect(() => {
    let vivo = true;
    const olhar = () =>
      getServerLive()
        .then((l) => {
          telemetryStore.registrarTokens(l.running ? l.tokensPerSec : null);
          if (vivo) setLive(l);
        })
        .catch(() => {
          telemetryStore.registrarTokens(null);
          if (vivo) setLive(null);
        });
    void olhar();
    // 2 s: rápido o bastante para a velocidade parecer viva, devagar o
    // bastante para não virar carga no próprio servidor que se mede.
    const id = window.setInterval(olhar, 2000);
    return () => {
      vivo = false;
      window.clearInterval(id);
    };
  }, []);


  return (
    <footer className="flex h-9 shrink-0 items-center gap-4 overflow-x-clip border-t border-edge bg-panel px-4">
      {/* Os medidores encolhem e cortam; o grupo da direita (modelo, contexto,
          monitor) nunca. Numa janela estreita com energia na telemetria, a
          barra passava da largura e empurrava o monitor para fora da tela. */}
      <div className="flex min-w-0 flex-1 items-center gap-4 overflow-hidden">
      {tel ? (
        <>
          <Stat
            icon="cpu"
            label={t("status.cpu")}
            percent={tel.cpuPercent}
            detail={`${tel.cpuPercent.toFixed(0)}%${
              tel.cpuTempC != null ? ` ${tel.cpuTempC.toFixed(0)}°C` : ""
            }`}
          />
          <Stat
            icon="memory"
            label={t("status.ram")}
            percent={(tel.ramUsedBytes / tel.ramTotalBytes) * 100}
            detail={`${formatBytes(tel.ramUsedBytes)} / ${formatBytes(tel.ramTotalBytes)}`}
          />
          {tel.gpus.map((g, i) => (
            <div key={i} className="flex shrink-0 items-center gap-4">
              {g.utilPercent != null && (
                <Stat
                  icon="gpu"
                  label={t("status.gpu")}
                  percent={g.utilPercent}
                  detail={`${g.utilPercent.toFixed(0)}%${
                    i === 0 && tel.gpuTempC != null
                      ? ` ${tel.gpuTempC.toFixed(0)}°C`
                      : ""
                  }`}
                />
              )}
              {/* Watts ao lado da utilização: é o par que revela, na
                  própria máquina, que a placa gasta muito para render pouco
                  — esta carga é limitada por banda de memória. */}
              {g.powerW != null && (
                <Stat
                  icon="power"
                  label={t("status.power")}
                  percent={g.powerLimitW ? (g.powerW / g.powerLimitW) * 100 : 0}
                  detail={`${g.powerW} W${g.powerLimitW ? ` / ${g.powerLimitW} W` : ""}`}
                />
              )}
              {g.vramUsedBytes != null && (
                <Stat
                  icon="memory"
                  label={t("status.vram")}
                  percent={(g.vramUsedBytes / g.vramTotalBytes) * 100}
                  detail={`${formatBytes(g.vramUsedBytes)} / ${formatBytes(g.vramTotalBytes)}`}
                />
              )}
            </div>
          ))}
          {tel.diskUsedPct != null && (
            <Stat
              icon="disk"
              label={t("status.disk")}
              percent={tel.diskUsedPct}
              detail={`${tel.diskUsedPct.toFixed(0)}%${
                tel.diskFreeBytes != null
                  ? ` · ${formatBytes(tel.diskFreeBytes)} ${t("status.free")}`
                  : ""
              }`}
            />
          )}
          {tel.netRxBytesPerSec != null && tel.netTxBytesPerSec != null && (
            <div
              className="flex shrink-0 items-center gap-2 whitespace-nowrap text-[11px] tabular-nums text-dim"
              title={t("status.net")}
            >
              <span className="flex items-center gap-1">
                <Icon
                  name="download"
                  className="h-3.5 w-3.5"
                  title={t("status.netDown")}
                />
                {formatBytes(tel.netRxBytesPerSec)}/s
              </span>
              <span className="flex items-center gap-1">
                <Icon
                  name="upload"
                  className="h-3.5 w-3.5"
                  title={t("status.netUp")}
                />
                {formatBytes(tel.netTxBytesPerSec)}/s
              </span>
            </div>
          )}
        </>
      ) : (
        <span className="text-[11px] text-dim">…</span>
      )}

      </div>

      <div className="ml-auto flex shrink-0 items-center gap-3">
        {/* O modelo carregado; clicar abre os do Router, com carregar e
            descarregar ali mesmo. */}
        <ModelosDoServidor live={live} />
        <StrataChip />
        {/* Janela ocupada: a conta que decide quando a conversa vai começar a
            esquecer o começo. */}
        {live?.ctxTotal != null &&
          live.ctxUsed != null &&
          live.ctxTotal > 0 && (
            <span
              title={t("status.contextTitle")}
              className="flex items-center gap-2 text-[11px] tabular-nums text-dim"
            >
              <span className="font-medium">{t("status.context")}</span>
              <Meter percent={(live.ctxUsed / live.ctxTotal) * 100} />
              <span>
                {formatCount(live.ctxUsed)} / {formatCount(live.ctxTotal)}
              </span>
            </span>
          )}
        <ClusterChip />
        {/* A velocidade do SERVIDOR vem primeiro: ela conta o harness e
            qualquer app externo, não só o chat daqui. */}
        {(live?.generating || gen.generating) && (
          <span className="flex items-center gap-1.5 text-[11px] tabular-nums text-accent-ink">
            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-accent" />
            {(live?.tokensPerSec ?? gen.tokensPerSec) != null
              ? `${formatNumber((live?.tokensPerSec ?? gen.tokensPerSec)!, 1)} ${t("status.tokensPerSec")}`
              : t("chat.generating")}
          </span>
        )}

        <button
          type="button"
          onClick={() => painelDeLogs.alternar()}
          title={t("logs.title")}
          aria-label={t("logs.title")}
          aria-pressed={logsAbertos}
          className={`flex h-6 w-6 items-center justify-center rounded-md transition-colors ${
            logsAbertos ? "bg-panel2 text-ink" : "text-dim hover:bg-panel2 hover:text-ink"
          }`}
        >
          <svg
            className="h-3.5 w-3.5"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            viewBox="0 0 24 24"
            aria-hidden="true"
          >
            <path d="m5 8 4 4-4 4m7 0h7" />
            <rect x="2" y="3" width="20" height="18" rx="2" />
          </svg>
        </button>

        <div ref={monitorRef} className="relative">
          <button
            onClick={() => (monitorOpen ? fecharMonitor() : setMonitorOpen(true))}
            title={t("status.monitor")}
            aria-expanded={monitorOpen}
            aria-haspopup="dialog"
            className={`flex h-6 w-6 items-center justify-center rounded-md transition-colors ${
              monitorOpen
                ? "bg-panel2 text-ink"
                : "text-dim hover:bg-panel2 hover:text-ink"
            }`}
          >
            <svg
              className="h-3.5 w-3.5"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
              viewBox="0 0 24 24"
            >
              <path d="M3 20h18M4 20V9m5 11V4m5 16v-8m5 8V7" />
            </svg>
          </button>
          {monitorOpen && (
            <div
              role="dialog"
              aria-label={t("status.monitor")}
              data-overlay=""
              className="absolute right-0 bottom-full z-50 mb-2"
            >
              <MonitorPopover
                fixado={monitorFixo}
                aoFixar={() => setMonitorFixo((v) => !v)}
                aoFechar={fecharMonitor}
              />
            </div>
          )}
        </div>
      </div>
    </footer>
  );
}
