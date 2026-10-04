// Avisos passageiros: "copiado", "modelo pronto → Conversar", "apagado →
// Desfazer".
//
// Sem isto, o fim de um download não avisava nada, apagar não tinha volta, e
// confirmações de cópia só trocavam um ícone que o leitor de tela não
// anunciava. O aviso mora numa região `aria-live` que existe desde o boot —
// região criada junto com o texto não é anunciada — e pausa o relógio
// enquanto o mouse ou o foco estiverem nele, para dar tempo de clicar na ação.

import { useEffect, useRef, useSyncExternalStore, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "./Button";

export type ToastTone = "info" | "ok" | "warn" | "bad";

export interface ToastOptions {
  message: ReactNode;
  tone?: ToastTone;
  /** Uma ação só ("Desfazer", "Conversar"). Clicar fecha o aviso. */
  action?: { label: string; run: () => void };
  /** Milissegundos na tela; 0 = até alguém fechar. */
  duration?: number;
  /**
   * Chamado uma vez quando o aviso sai: `acao` (clicaram na ação), `fechado`
   * (o "x", ou substituído) ou `expirou` (acabou o tempo).
   */
  onClose?: (motivo: MotivoDoFim) => void;
}

export type MotivoDoFim = "acao" | "fechado" | "expirou";

interface Aviso extends ToastOptions {
  id: number;
}

const DURACAO_PADRAO_MS = 5000;
const MAXIMO = 4;

let avisos: Aviso[] = [];
let proximo = 1;
const ouvintes = new Set<() => void>();
const avisar = () => ouvintes.forEach((f) => f());

export function toast(opcoes: ToastOptions): number {
  const id = proximo++;
  let todos: Aviso[] = [...avisos, { ...opcoes, id }];
  // Com a fila cheia, sai primeiro o aviso mais antigo SEM ação: um
  // "Desfazer" despejado por avisos comuns terminaria antes do prazo que
  // prometeu. Só quando todos têm ação sai o mais antigo deles.
  const excedente: Aviso[] = [];
  while (todos.length > MAXIMO) {
    const semAcao = todos.findIndex((a) => !a.action && a.id !== id);
    const sai = todos[semAcao >= 0 ? semAcao : 0];
    excedente.push(sai);
    todos = todos.filter((a) => a !== sai);
  }
  avisos = todos;
  // O que sai pela fila cheia também termina: quem espera o fim não fica pendurado.
  excedente.forEach((a) => a.onClose?.("fechado"));
  avisar();
  return id;
}

export function dismissToast(id: number, motivo: MotivoDoFim = "fechado") {
  const aviso = avisos.find((a) => a.id === id);
  if (!aviso) return;
  avisos = avisos.filter((a) => a.id !== id);
  avisar();
  aviso.onClose?.(motivo);
}

const COR: Record<ToastTone, string> = {
  info: "border-edge",
  ok: "border-ok/50",
  warn: "border-warn/50",
  bad: "border-bad/50",
};

function Item({ aviso }: { aviso: Aviso }) {
  const { t } = useTranslation();
  const pausado = useRef(false);
  const duracao = aviso.duration ?? DURACAO_PADRAO_MS;

  useEffect(() => {
    if (duracao === 0) return;
    let restante = duracao;
    let ultimo = Date.now();
    const relogio = window.setInterval(() => {
      const agora = Date.now();
      if (!pausado.current) restante -= agora - ultimo;
      ultimo = agora;
      if (restante <= 0) dismissToast(aviso.id, "expirou");
    }, 200);
    return () => window.clearInterval(relogio);
  }, [aviso.id, duracao]);

  return (
    <div
      role={aviso.tone === "bad" ? "alert" : undefined}
      onMouseEnter={() => (pausado.current = true)}
      onMouseLeave={() => (pausado.current = false)}
      onFocus={() => (pausado.current = true)}
      onBlur={() => (pausado.current = false)}
      className={`pointer-events-auto flex max-w-md items-center gap-3 rounded-xl border bg-panel py-2 pl-4 pr-2 text-sm text-ink shadow-xl ${COR[aviso.tone ?? "info"]}`}
    >
      <span className="min-w-0 flex-1 select-text">{aviso.message}</span>
      {aviso.action && (
        <button
          type="button"
          onClick={() => {
            dismissToast(aviso.id, "acao");
            aviso.action!.run();
          }}
          className="shrink-0 rounded-lg px-2 py-1 text-sm font-medium text-accent-ink hover:bg-panel2"
        >
          {aviso.action.label}
        </button>
      )}
      <IconButton
        icon="close"
        size="sm"
        label={t("common.close")}
        onClick={() => dismissToast(aviso.id)}
      />
    </div>
  );
}

/** Montado uma vez no App, acima da barra de status. */
export function ToastHost() {
  const lista = useSyncExternalStore(
    (f) => {
      ouvintes.add(f);
      return () => ouvintes.delete(f);
    },
    () => avisos,
  );
  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed inset-x-0 bottom-12 z-[55] flex flex-col items-center gap-2 px-4"
    >
      {lista.map((a) => (
        <Item key={a.id} aviso={a} />
      ))}
    </div>
  );
}

/** Para os testes: os avisos na tela agora. */
export function _avisos(): readonly Aviso[] {
  return avisos;
}
