// Lista de mensagens do chat com auto-scroll para o fim durante o
// streaming (só "gruda" no fundo se o usuário já estiver perto dele).
// Cada mensagem tem uma barra de ações discreta no hover (copiar, ouvir,
// regenerar, editar-e-reenviar, apagar) e as respostas do assistente
// exibem raciocínio (ThinkingBlock) e métricas de geração.

import {
  useEffect,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";
import { Virtuoso } from "react-virtuoso";
import type { GenerationMetrics } from "../../lib/generationStore";
import { useTranslation } from "react-i18next";
import { speechStore } from "../../lib/speech";
import Markdown from "./Markdown";
import ThinkingBlock from "./ThinkingBlock";
import PrismEngineCard from "../models/PrismEngineCard";
import ErroAcionavel from "../ErroAcionavel";
import { isPrismRequired } from "../../lib/prism";
import { isStrataError } from "../../lib/strata";
import { StrataCarga, StrataErroCard } from "../strata/StrataChat";
import { formatDuration } from "../../lib/format";

export interface UiMessage {
  metrics?: GenerationMetrics;
  createdAt?: number;
  role: "user" | "assistant";
  content: string;
  tokensPerSec: number | null;
  /** id da linha no DB quando a mensagem está persistida. */
  rowId?: number;
  /** Raciocínio do modelo (modelos thinking). */
  reasoning?: string;
  thinkingMs?: number | null;
  genTokens?: number | null;
  genMs?: number | null;
  startedAt?: number | null;
  thinkStartedAt?: number | null;
  answerStartedAt?: number | null;
  /** Imagens anexadas nesta sessão (enviadas como image_url à API). */
  images?: { name: string; dataUrl: string }[];
  error?: boolean;
  /** A resposta não foi gravada: ao reabrir a conversa ela não volta. */
  unsaved?: boolean;
}

function ActionButton({
  title,
  onClick,
  danger = false,
  children,
}: {
  title: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      onClick={onClick}
      title={title}
      className={`flex h-6 w-6 items-center justify-center rounded text-dim transition-colors ${
        danger ? "hover:bg-bad/20 hover:text-bad" : "hover:bg-panel2 hover:text-ink"
      }`}
    >
      {children}
    </button>
  );
}

const icon = (path: string) => (
  <svg
    className="h-3.5 w-3.5"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.8"
    strokeLinecap="round"
    strokeLinejoin="round"
    viewBox="0 0 24 24"
  >
    <path d={path} />
  </svg>
);

const COPY_ICON = icon(
  "M8 8h12v12H8zM8 8V6a2 2 0 012-2h10a2 2 0 012 2v10a2 2 0 01-2 2h-2",
);
const REGEN_ICON = icon("M21 12a9 9 0 11-2.64-6.36M21 3v6h-6");
const EDIT_ICON = icon(
  "M11 4H4a2 2 0 00-2 2v14a2 2 0 002 2h14a2 2 0 002-2v-7M18.5 2.5a2.1 2.1 0 013 3L12 15l-4 1 1-4z",
);
const TRASH_ICON = icon(
  "M3 6h18M8 6V4a1 1 0 011-1h6a1 1 0 011 1v2m3 0v14a2 2 0 01-2 2H7a2 2 0 01-2-2V6",
);
const SPEAK_ICON = icon("M11 5L6 9H3v6h3l5 4zM15.5 8.5a5 5 0 010 7");
const SILENCE_ICON = icon("M11 5L6 9H3v6h3l5 4zM22 9l-6 6M16 9l6 6");



/** Relógio local (~10 Hz) enquanto a última resposta ainda está em curso. */
function useNow(active: boolean): number {
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    if (!active) return;
    setNow(performance.now());
    const id = window.setInterval(() => setNow(performance.now()), 100);
    return () => window.clearInterval(id);
  }, [active]);
  return now;
}

export default function MessageList({
  messages,
  generating,
  loadingModel,
  onRegenerate,
  onNewChat,
  onEditResend,
  onDeleteMsg,
}: {
  messages: UiMessage[];
  generating: boolean;
  loadingModel: boolean;
  onRegenerate?: () => void;
  /** "Nova conversa", para o erro de contexto estourado. */
  onNewChat?: () => void;
  onEditResend?: (index: number) => void;
  onDeleteMsg?: (index: number) => void;
}) {
  const { t, i18n } = useTranslation();
  const [copiedIdx, setCopiedIdx] = useState<number | null>(null);
  const speaking = useSyncExternalStore(speechStore.subscribe, speechStore.get);
  const canSpeak = speechStore.available();
  // Sair da conversa cala a voz: ninguém espera que ela continue falando de
  // outra tela.
  useEffect(() => () => speechStore.stop(), []);

  const copyMsg = (i: number, text: string) => {
    void navigator.clipboard.writeText(text).then(() => {
      setCopiedIdx(i);
      window.setTimeout(() => setCopiedIdx((c) => (c === i ? null : c)), 1500);
    });
  };

  // Índices da última user e última assistant (ações contextuais).
  let lastUserIdx = -1;
  let lastAssistantIdx = -1;
  for (let i = messages.length - 1; i >= 0; i--) {
    if (lastUserIdx < 0 && messages[i].role === "user") lastUserIdx = i;
    if (lastAssistantIdx < 0 && messages[i].role === "assistant") {
      lastAssistantIdx = i;
    }
    if (lastUserIdx >= 0 && lastAssistantIdx >= 0) break;
  }

  const liveTimes = (m: UiMessage, _live: boolean) => {
    let thinkingMs = m.thinkingMs ?? null;
    let genMs = m.genMs ?? null;
    return { thinkingMs, genMs };
  };

  /** Linha sutil de métricas sob a resposta — só os campos disponíveis. */
  const statsFor = (m: UiMessage, live: boolean): string | null => {
    const { genMs: ms } = liveTimes(m, live);
    const tokens = m.genTokens ?? null;
    if (tokens != null && ms != null) {
      const tps =
        m.tokensPerSec ?? (ms > 0 ? tokens / (ms / 1000) : null);
      if (tps != null) {
        return t("chat.statsLine", {
          tps: tps.toFixed(1),
          tokens,
          time: formatDuration(ms),
        });
      }
    }
    if (m.tokensPerSec != null && ms != null) {
      return t("chat.statsTpsTime", {
        tps: m.tokensPerSec.toFixed(1),
        time: formatDuration(ms),
      });
    }
    if (ms != null) {
      return live
        ? t("chat.answeringTimer", { time: formatDuration(ms) })
        : t("chat.statsTime", { time: formatDuration(ms) });
    }
    if (m.tokensPerSec != null) {
      return `${m.tokensPerSec.toFixed(1)} ${t("status.tokensPerSec")}`;
    }
    return null;
  };

  const actionBar = (m: UiMessage, i: number) => {
    const isLastUser = i === lastUserIdx;
    const isLastAssistant = i === lastAssistantIdx;
    return (
      <div
        className={`mt-0.5 flex items-center gap-0.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 ${generating ? "invisible pointer-events-none" : ""} ${
          m.role === "user" ? "justify-end" : ""
        }`}
      >
        <ActionButton
          title={copiedIdx === i ? t("chat.copied") : t("chat.copyMsg")}
          onClick={() => copyMsg(i, m.content)}
        >
          {copiedIdx === i ? (
            <svg
              className="h-3.5 w-3.5 text-ok"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              viewBox="0 0 24 24"
            >
              <path d="M20 6L9 17l-5-5" />
            </svg>
          ) : (
            COPY_ICON
          )}
        </ActionButton>
        {m.role === "assistant" && canSpeak && m.content.trim() && (
          <ActionButton
            title={
              speaking === String(i) ? t("chat.speakStop") : t("chat.speak")
            }
            onClick={() =>
              speechStore.speak(String(i), m.content, i18n.language)
            }
          >
            {speaking === String(i) ? SILENCE_ICON : SPEAK_ICON}
          </ActionButton>
        )}
        {isLastAssistant && m.role === "assistant" && onRegenerate && (
          <ActionButton title={t("chat.regenerate")} onClick={onRegenerate}>
            {REGEN_ICON}
          </ActionButton>
        )}
        {isLastUser && m.role === "user" && onEditResend && (
          <ActionButton
            title={t("chat.editResend")}
            onClick={() => onEditResend(i)}
          >
            {EDIT_ICON}
          </ActionButton>
        )}
        {(isLastUser || isLastAssistant) && onDeleteMsg && (
          <ActionButton
            title={t("chat.deleteMsg")}
            onClick={() => onDeleteMsg(i)}
            danger
          >
            {TRASH_ICON}
          </ActionButton>
        )}
      </div>
    );
  };

  return (
    <Virtuoso
      className="min-h-0 flex-1"
      data={messages}
      initialTopMostItemIndex={Math.max(0, messages.length - 1)}
      followOutput={atBottom => atBottom ? "auto" : false}
      atBottomThreshold={48}
      increaseViewportBy={200}
      itemContent={(i, m) => <div className="mx-auto flex max-w-3xl flex-col px-6 py-2">
          {m.role === "user" ? (
            <div key={i} className="group flex max-w-[80%] flex-col self-end">
              {m.images?.map((image, index) => <img key={index} src={image.dataUrl} alt={image.name} loading="lazy" className="mb-2 max-h-64 max-w-full rounded-xl object-contain" />)}
              <div className="rounded-2xl rounded-br-sm bg-accent-fill px-4 py-2.5 text-sm whitespace-pre-wrap text-white select-text">
                {m.content}
              </div>
              {actionBar(m, i)}
            </div>
          ) : (
            <div key={i} className="group max-w-full self-start select-text">
              {m.error && isPrismRequired(m.content) ? (
                // O modelo pede o motor da PrismML e ele não está aqui: em
                // vez de uma bolha vermelha com uma chave de erro, o botão
                // que resolve — e a mensagem é reenviada quando ele chega.
                <PrismEngineCard onInstalled={onRegenerate} />
              ) : m.error && isStrataError(m.content) ? (
                // O Strata não carregou: o motivo dele, tentar de novo e o log.
                <StrataErroCard
                  erro={m.content}
                  onRetry={i === messages.length - 1 && !generating ? onRegenerate : undefined}
                />
              ) : m.error ? (
                // Erro conhecido vira "o que houve e o que fazer"; o texto
                // original fica recolhido no próprio cartão. Refazer só
                // vale para a última mensagem.
                <ErroAcionavel
                  erro={m.content}
                  acoes={{
                    tentar: i === messages.length - 1 && !generating ? onRegenerate : undefined,
                    novaConversa: onNewChat,
                  }}
                />
              ) : m.content === "" &&
                !m.reasoning &&
                generating &&
                i === messages.length - 1 ? (
                <div className="flex items-center gap-2 py-1 text-sm text-dim">
                  <span className="h-2 w-2 animate-pulse rounded-full bg-accent" />
                  {/* Trocando de motor ou lendo os pesos no Strata: diz isso,
                      com o tempo — um "aguardando" pareceria travado. */}
                  <StrataCarga senao={<Waiting message={m} />} />
                </div>
              ) : (
                <>
                  {m.reasoning && (
                    <ThinkingBlock
                      reasoning={m.reasoning}
                      badge={m.metrics?.jev ? t(m.metrics.jev.source === "local" ? "generation.jevBadgeLocal" : "generation.jevBadge", { effort: m.metrics.jev.effort }) : null}
                      thinkingMs={
                        liveTimes(m, generating && i === messages.length - 1)
                          .thinkingMs
                      }
                      active={
                        generating &&
                        i === messages.length - 1 &&
                        m.content === ""
                      }
                    />
                  )}
                  {m.content !== "" && <Markdown text={m.content} streaming={generating && i === messages.length - 1} />}
                  {/* Nunca um buraco: uma resposta sem texto e sem
                      raciocínio precisa DIZER que veio vazia, senão parece
                      que a mensagem sumiu. */}
                  {m.content === "" && !m.reasoning && (
                    <p className="text-sm text-dim italic">
                      {t("chat.emptyAnswer")}
                    </p>
                  )}
                  {/* O teto de tokens acabou. No raciocínio, sem isto a
                      mensagem terminava no "Pensou por…" e parecia que o
                      modelo tinha escolhido não responder. */}
                  {m.metrics?.cutOff && !(generating && i === messages.length - 1) && (
                    <p className="mt-1 text-[11px] leading-relaxed text-warn">
                      {m.metrics.maxTokens != null
                        ? t(m.metrics.cutOff === "reasoning" ? "chat.cutOffThinking" : "chat.cutOffAnswer", { n: m.metrics.maxTokens })
                        : t(m.metrics.cutOff === "reasoning" ? "chat.cutOffThinkingContext" : "chat.cutOffAnswerContext")}
                    </p>
                  )}
                  {m.unsaved && (
                    <p className="mt-1 text-[11px] leading-relaxed text-warn">
                      {t("chat.notSaved")}
                    </p>
                  )}
                  {loadingModel && generating && i === messages.length - 1 && (
                    <div className="mt-1 text-xs text-dim">
                      {t("chat.loadingModel")}
                    </div>
                  )}
                  {(() => {
                    const live = generating && i === messages.length - 1;
                    const stats = statsFor(m, live);
                    return stats ? (
                      <div className="mt-1 text-[11px] tabular-nums text-dim">
                        {stats}
                      </div>
                    ) : null;
                  })()}
                </>
              )}
              {m.metrics && !generating && <RunMetrics metrics={m.metrics} />}
              {actionBar(m, i)}
            </div>
          )}
      </div>}
    />
  );
}

function Waiting({ message }: { message: UiMessage }) {
  const { t } = useTranslation();
  const now = useNow(true);
  return <span role="status">{t(`generation.${message.metrics?.phase ?? "waiting"}`)} · {formatDuration(now - (message.createdAt ?? message.startedAt ?? now))}</span>;
}
function RunMetrics({ metrics }: { metrics: GenerationMetrics }) {
  const { t } = useTranslation();
  const time = (v: number | null) => v == null ? t("generation.unavailable") : formatDuration(v);
  return <details className="mt-1 text-xs text-dim">
    <summary>{t("generation.metrics")}</summary>
    <dl className="grid grid-cols-2 gap-x-4 gap-y-1 py-2">
      <dt>{t("generation.firstToken")}</dt><dd>{time(metrics.firstTokenMs)}</dd>
      <dt>{t("generation.firstAnswer")}</dt><dd>{time(metrics.firstAnswerMs)}</dd>
      <dt>{t("generation.queue")}</dt><dd>{time(metrics.queueMs)}</dd>
      <dt>{t("generation.total")}</dt><dd>{time(metrics.totalMs)}</dd>
      <dt>{t("generation.prompt")}</dt><dd>{metrics.promptTokens ?? t("generation.unavailable")}</dd>
      <dt>{t("generation.cache")}</dt><dd>{metrics.cachedTokens ?? t("generation.unavailable")}</dd>
      {metrics.jev && <><dt>{t(metrics.jev.source === "local" ? "generation.jevLocal" : "generation.jev")}</dt><dd>{t("generation.jevValue", { effort: metrics.jev.effort, confidence: metrics.jev.confidence == null ? "?" : Math.round(metrics.jev.confidence * 100) })}</dd></>}
    </dl>
  </details>;
}
