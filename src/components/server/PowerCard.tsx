// Energia da placa: quanto ela pode gastar, e quanto está gastando agora.
//
// Isto não é um controle de overclock disfarçado. Gerar tokens é limitado
// pela BANDA de memória da placa, e banda não sobe com watts — então, nesta
// carga específica, cortar o limite de energia costuma custar quase nada em
// velocidade e tirar bastante calor e consumo. "Costuma" é a palavra certa:
// o número que circula foi medido noutra pilha de software, então o card
// oferece medir aqui em vez de repetir a promessa.
//
// Duas honestidades que o card não esconde:
// - aplicar exige administrador (o driver não deixa de outro jeito), e o
//   sistema vai perguntar;
// - o limite NÃO sobrevive a reiniciar o computador. Quem diz isso é a
//   documentação do próprio NVML, e um app não tem como contornar.
//
// O mesmo card traz a opção de desligar o P2 forçado em CUDA (a VRAM no clock
// de fábrica). Essa é o contrário do limite em quase tudo: grava um perfil de
// aplicativo no driver, que PERSISTE, e só vale quando o servidor reinicia.

import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../ui/Icon";
import {
  conteudoCardEnergia,
  erroP2,
  estadoP2Texto,
  gpuP2Set,
  gpuP2Status,
  gpuPowerSet,
  gpuPowerStatus,
  p2Mantido,
  type GpuP2Feito,
  type GpuP2Status,
  type GpuPower,
} from "../../lib/power";
import { engineBusyReason, restartServer } from "../../lib/api";
import { errorMessage } from "../../lib/serverSession";
import { chipClass } from "../form/controls";

const botao =
  "rounded-lg border border-edge px-2.5 py-1.5 text-xs text-dim transition-colors hover:border-accent hover:text-ink disabled:opacity-40 aria-disabled:opacity-40";

/**
 * "Desativar P2 em CUDA": o interruptor mostra o que o DRIVER diz, não o que
 * foi clicado. Aplicar pode pedir administrador e vale do próximo início do
 * servidor em diante — o "Reiniciar agora" é oferecido, nunca automático.
 */
function P2Opcao({
  st,
  recarregar,
  running,
  sozinha,
}: {
  st: GpuP2Status;
  recarregar: () => void;
  running: boolean;
  /** O card não tem o limite de energia: a opção abre o corpo. */
  sozinha: boolean;
}) {
  const { t } = useTranslation();
  const [aplicando, setAplicando] = useState(false);
  const [feito, setFeito] = useState<GpuP2Feito | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [reiniciando, setReiniciando] = useState(false);
  const [reiniciado, setReiniciado] = useState(false);
  const [busyWith, setBusyWith] = useState<string[]>([]);
  const caixa = useRef<HTMLInputElement>(null);
  // O estado lido quando a aplicação começou: até chegar a releitura, o foco
  // que se perdeu (o UAC tira a janela de foco; "Reaplicar" some quando o
  // driver volta a ter o ajuste) volta para o interruptor.
  const focoPendente = useRef<GpuP2Status | null>(null);

  useEffect(() => {
    const desde = focoPendente.current;
    if (!desde || aplicando) return;
    const ativo = document.activeElement;
    if (!ativo || ativo === document.body) caixa.current?.focus();
    if (st !== desde) focoPendente.current = null;
  }, [st, aplicando]);

  const aplicar = async (desligar: boolean) => {
    if (aplicando) return;
    focoPendente.current = st;
    setAplicando(true);
    setErro(null);
    setFeito(null);
    setReiniciado(false);
    setBusyWith([]);
    try {
      setFeito(await gpuP2Set(desligar));
    } catch (e) {
      const { tipo, detalhe } = erroP2(e);
      setErro(tipo ? t(`power.p2.errors.${tipo}`, { detalhe }) : detalhe);
    } finally {
      setAplicando(false);
      recarregar();
    }
  };

  const reiniciar = async () => {
    setReiniciando(true);
    setBusyWith([]);
    setErro(null);
    try {
      await restartServer();
      setReiniciado(true);
    } catch (e) {
      const quem = engineBusyReason(e);
      if (quem) setBusyWith(quem);
      else setErro(errorMessage(e));
    } finally {
      setReiniciando(false);
    }
  };

  const perfis = [...new Set(st.apps.map((a) => a.perfil).filter(Boolean))].join(", ");
  const texto = estadoP2Texto(st);
  const estadoNoDriver =
    texto === "stateOff"
      ? t("power.p2.stateOff", { perfil: perfis || st.perfil })
      : t(`power.p2.${texto}`);
  const mantido = feito != null && p2Mantido(feito);

  return (
    <div className={sozinha ? "" : "mt-5 border-t border-edge pt-4"}>
      <label className="flex items-start gap-2 text-[13px] text-ink">
        {/* `aria-disabled` e não `disabled` enquanto aplica: o foco fica no
            interruptor em vez de cair no corpo da página. */}
        <input
          ref={caixa}
          type="checkbox"
          className="mt-0.5 rounded border-edge accent-[var(--color-accent)]"
          checked={st.p2Desligado}
          disabled={st.erro != null}
          aria-disabled={aplicando || undefined}
          aria-describedby="p2-o-que p2-estado"
          onChange={(e) => void aplicar(e.target.checked)}
        />
        <span className="min-w-0 flex-1">{t("power.p2.toggle")}</span>
        {aplicando && (
          <span className="shrink-0 text-[11px] text-dim">{t("power.applying")}</span>
        )}
      </label>
      <p id="p2-o-que" className="mt-1.5 pl-6 text-[12px] leading-relaxed text-dim">
        {t("power.p2.what")}
      </p>

      {st.erro ? (
        <p
          id="p2-estado"
          role="alert"
          className="ml-6 mt-2 rounded-lg border border-bad/40 bg-bad/10 px-3 py-2 text-[12px] text-bad"
        >
          {t("power.p2.readError", { erro: st.erro })}
        </p>
      ) : (
        <p id="p2-estado" className="mt-2 pl-6 text-[11px] text-dim">
          {estadoNoDriver}
        </p>
      )}

      {/* Fica montado enquanto aplica (os botões só ficam inertes): o foco de
          quem clicou não se perde. "Não quero mais" desfaz o que sobrou e
          esquece o pedido; com o driver já zerado, não grava nada nem pede
          administrador. */}
      {st.perdido && (
        <div role="alert" className="ml-6 mt-2 flex flex-wrap items-center gap-3">
          <span className="text-[11px] leading-relaxed text-warn">{t("power.p2.lost")}</span>
          <button
            type="button"
            className={botao}
            aria-disabled={aplicando || undefined}
            onClick={() => void aplicar(true)}
          >
            {t("power.p2.reapply")}
          </button>
          <button
            type="button"
            className={botao}
            aria-disabled={aplicando || undefined}
            onClick={() => void aplicar(false)}
          >
            {t("power.p2.dismiss")}
          </button>
        </div>
      )}

      {/* Região viva sempre montada: o leitor de tela anuncia o que entra nela. */}
      <div role="status" aria-live="polite">
        {feito && (
          <div className="ml-6 mt-2 flex flex-col gap-1.5">
            {mantido ? (
              <>
                {feito.mantidoPor.length > 0 && (
                  <p className="text-[11px] leading-relaxed text-warn">
                    {t("power.p2.keptForeign", { perfis: feito.mantidoPor.join(", ") })}
                  </p>
                )}
                {feito.mantidoPeloGlobal && (
                  <p className="text-[11px] leading-relaxed text-warn">
                    {t("power.p2.keptGlobal")}
                  </p>
                )}
              </>
            ) : (
              <div className="flex flex-wrap items-center gap-3">
                <span className="text-[11px] text-ok">
                  {t(
                    feito.desligado
                      ? "power.p2.appliedOff"
                      : feito.mudou
                        ? "power.p2.appliedOn"
                        : "power.p2.nothingToUndo",
                  )}
                </span>
                {running && feito.mudou && !reiniciado && (
                  <button
                    type="button"
                    disabled={reiniciando}
                    onClick={() => void reiniciar()}
                    className={botao}
                  >
                    {reiniciando ? t("common.loading") : t("server.connect.restartNow")}
                  </button>
                )}
                {reiniciado && (
                  <span className="text-[11px] text-ok">{t("power.p2.restarted")}</span>
                )}
              </div>
            )}
            {feito.alheios.length > 0 && (
              <p className="text-[11px] leading-relaxed text-dim">
                {t("power.p2.foreign", { perfis: feito.alheios.join(", ") })}
              </p>
            )}
            {feito.comando && (
              <p className="text-[11px] text-dim">
                {t("power.p2.ranElevated")}{" "}
                <code className="break-all font-mono text-[11px]">{feito.comando}</code>
              </p>
            )}
          </div>
        )}
      </div>

      {busyWith.length > 0 && (
        <p role="alert" className="ml-6 mt-2 text-[11px] leading-relaxed text-warn">
          {t("server.busyToApply", {
            who: busyWith.map((w) => t(`server.busyWith.${w}`)).join(", "),
          })}
        </p>
      )}

      <ul className="ml-6 mt-3 list-disc space-y-1 pl-4 text-[11px] leading-relaxed text-dim">
        <li>{t("power.p2.appliesToAll")}</li>
        <li>{t("power.p2.needsAdmin")}</li>
        <li>{t("power.p2.driverUpdate")}</li>
        <li>{t("power.p2.temperature")}</li>
      </ul>

      {erro && (
        <p
          role="alert"
          className="ml-6 mt-2 rounded-lg border border-bad/40 bg-bad/10 px-3 py-2 text-[12px] text-bad"
        >
          {erro}
        </p>
      )}
    </div>
  );
}
/** Alvo econômico sugerido: ~70% do padrão, arredondado a 10 W. */
function alvoEconomico(p: GpuPower): number {
  const base = p.defaultW ?? p.limitW;
  const alvo = Math.round((base * 0.7) / 10) * 10;
  return Math.max(p.minW ?? alvo, Math.min(alvo, p.maxW ?? alvo));
}

function Barra({ atual, limite }: { atual: number; limite: number }) {
  const p = Math.max(0, Math.min(100, (atual / Math.max(1, limite)) * 100));
  return (
    <div className="h-1.5 w-full overflow-hidden rounded-full bg-panel2">
      <div
        className={`h-full rounded-full transition-[width] duration-700 ${
          p > 90 ? "bg-warn" : "bg-accent"
        }`}
        style={{ width: `${p}%` }}
      />
    </div>
  );
}

export default function PowerCard({ running = false }: { running?: boolean }) {
  const { t } = useTranslation();
  const [gpus, setGpus] = useState<GpuPower[] | null>(null);
  const [p2, setP2] = useState<GpuP2Status | null>(null);
  const [aberto, setAberto] = useState(false);
  const [aplicando, setAplicando] = useState<number | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  const recarregar = useCallback(() => {
    gpuPowerStatus()
      .then(setGpus)
      .catch(() => setGpus([]));
  }, []);

  // O perfil do driver não muda sozinho a cada 2 s: lê ao montar e depois de
  // aplicar. Ler cedo é o que avisa, já no card fechado, que uma atualização
  // de driver levou embora o que a pessoa tinha ligado.
  const recarregarP2 = useCallback(() => {
    gpuP2Status()
      .then(setP2)
      .catch(() => setP2(null));
  }, []);

  useEffect(() => recarregar(), [recarregar]);
  useEffect(() => recarregarP2(), [recarregarP2]);

  // Consumo é um número vivo: enquanto o card está aberto ele acompanha.
  useEffect(() => {
    if (!aberto) return;
    const id = window.setInterval(recarregar, 2000);
    return () => window.clearInterval(id);
  }, [aberto, recarregar]);

  // Sem placa NVIDIA não há o que mostrar — e isso não é erro. Sem o limite
  // de energia (o NVML de muitos notebooks não o lê), o card ainda traz a
  // opção de P2, que vem da NVAPI.
  const conteudo = conteudoCardEnergia(gpus, p2);
  if (!gpus || !conteudo) return null;

  const aplicar = async (g: GpuPower, watts: number) => {
    setAplicando(g.index);
    setErro(null);
    try {
      await gpuPowerSet(g.index, watts);
      recarregar();
    } catch (e) {
      setErro(String(e));
    } finally {
      setAplicando(null);
    }
  };

  return (
    <div className="mt-4 rounded-xl border border-edge bg-panel">
      <button
        onClick={() => setAberto((v) => !v)}
        className="flex w-full items-center gap-3 px-5 py-3 text-left"
      >
        <span className="min-w-0 flex-1">
          <span className="block text-sm">{t("power.title")}</span>
          <span className="mt-0.5 block text-[11px] text-dim">
            {conteudo.energia
              ? gpus
                  .map((g) =>
                    g.usageW != null
                      ? `${g.usageW} W / ${g.limitW} W`
                      : `${t("power.limit")} ${g.limitW} W`,
                  )
                  .join(" · ")
              : t("power.p2.headerOnly")}
            {p2?.perdido && (
              <span className="text-warn"> · {t("power.p2.lostShort")}</span>
            )}
          </span>
        </span>
        <span className="shrink-0 text-dim">
          <Icon name={aberto ? "chevron-down" : "chevron-right"} />
        </span>
      </button>

      {aberto && (
        <div className="border-t border-edge px-5 py-4">
          {conteudo.energia && (
            <>
              <p className="text-[12px] leading-relaxed text-dim">
                {t("power.subtitle")}
              </p>

              {gpus.map((g) => {
                const economico = alvoEconomico(g);
                const noEconomico = g.limitW === economico;
                const noPadrao = g.defaultW != null && g.limitW === g.defaultW;
                return (
                  <div
                    key={g.index}
                    className="mt-4 rounded-xl border border-edge bg-panel2/40 p-4"
                  >
                    <div className="flex flex-wrap items-baseline gap-2">
                      <span className="text-[13px] font-medium text-ink">
                        {g.name}
                      </span>
                      {g.usageW != null && (
                        <span className="ml-auto text-[12px] tabular-nums text-dim">
                          {g.usageW} W / {g.limitW} W
                        </span>
                      )}
                    </div>

                    {g.usageW != null && (
                      <div className="mt-2">
                        <Barra atual={g.usageW} limite={g.limitW} />
                      </div>
                    )}

                    <div className="mt-3 flex flex-wrap items-center gap-2">
                      {/* Ligar e desligar o limite é alternar entre estes dois
                          valores — ambos vindos do driver, nenhum inventado. */}
                      <button
                        type="button"
                        disabled={aplicando != null || g.defaultW == null}
                        onClick={() => g.defaultW && void aplicar(g, g.defaultW)}
                        className={chipClass(noPadrao)}
                      >
                        {t("power.standard", { w: g.defaultW ?? g.maxW ?? g.limitW })}
                      </button>
                      <button
                        type="button"
                        disabled={aplicando != null}
                        onClick={() => void aplicar(g, economico)}
                        className={chipClass(noEconomico)}
                      >
                        {t("power.eco", { w: economico })}
                      </button>
                      {aplicando === g.index && (
                        <span className="text-[11px] text-dim">
                          {t("power.applying")}
                        </span>
                      )}
                    </div>

                    {g.minW != null && g.maxW != null && (
                      <p className="mt-2 text-[11px] tabular-nums text-dim">
                        {t("power.range", { min: g.minW, max: g.maxW })}
                      </p>
                    )}
                  </div>
                );
              })}

              <p className="mt-3 text-[11px] leading-relaxed text-warn/90">
                {t("power.notPersistent")}
              </p>
              <p className="mt-1 text-[11px] leading-relaxed text-dim">
                {t("power.needsAdmin")}
              </p>

              {erro && (
                <p
                  role="alert"
                  className="mt-2 rounded-lg border border-bad/40 bg-bad/10 px-3 py-2 text-[12px] text-bad"
                >
                  {erro}
                </p>
              )}
            </>
          )}

          {conteudo.p2 && p2 && (
            <P2Opcao
              st={p2}
              recarregar={recarregarP2}
              running={running}
              sozinha={!conteudo.energia}
            />
          )}
        </div>
      )}
    </div>
  );
}
