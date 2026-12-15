// A troca rápida do motor padrão: llama.cpp ou Strata. Fica no topo da barra
// lateral e nas Configurações (ver `lib/motor.ts` para o que a escolha muda).

import { useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { setMotor, useMotor, type Motor } from "../lib/motor";
import { getStrataSnapshot, subscribeStrata } from "../lib/strata";

export default function SeletorDeMotor({ className = "" }: { className?: string }) {
  const { t } = useTranslation();
  const motor = useMotor();
  const strata = useSyncExternalStore(subscribeStrata, getStrataSnapshot);
  // Sem placa que o Strata usa, a opção existe mas não escolhe: o motivo
  // fica na dica, em vez de a opção sumir sem explicação.
  const semStrata = strata.estado?.suportado === false;
  const opcoes: { id: Motor; rotulo: string; dica: string; desligada: boolean }[] = [
    { id: "llama", rotulo: "llama.cpp", dica: t("motor.llamaHint"), desligada: false },
    {
      id: "strata",
      rotulo: "Strata",
      dica: semStrata ? t("strata.unsupported") : t("motor.strataHint"),
      desligada: semStrata && motor !== "strata",
    },
  ];
  return (
    <div
      role="radiogroup"
      aria-label={t("motor.label")}
      className={`flex rounded-lg border border-edge bg-panel2/60 p-0.5 ${className}`}
    >
      {opcoes.map((o) => (
        <button
          key={o.id}
          type="button"
          role="radio"
          aria-checked={motor === o.id}
          aria-disabled={o.desligada || undefined}
          title={o.dica}
          onClick={() => !o.desligada && setMotor(o.id)}
          className={`flex-1 rounded-md px-2 py-1 text-[11.5px] font-medium transition-colors ${
            motor === o.id
              ? "bg-panel text-ink shadow-sm"
              : o.desligada
                ? "cursor-not-allowed text-dim/60"
                : "text-dim hover:text-ink"
          }`}
        >
          {o.rotulo}
        </button>
      ))}
    </div>
  );
}
