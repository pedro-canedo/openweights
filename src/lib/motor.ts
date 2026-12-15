// O motor padrão: llama.cpp (qualquer máquina, GGUF) ou Strata (MoEs
// gigantes repartidos entre placa, RAM e SSD).
//
// "Padrão" não prende nada: a placa troca de motor sozinha pelo modelo que a
// conversa usa. O que a escolha muda é por onde o app começa — o catálogo que
// o Descobrir abre, quais modelos vêm primeiro no chat e o que as boas-vindas
// sugerem. Fica no aparelho (localStorage), como as outras preferências de tela.

import { useSyncExternalStore } from "react";

export type Motor = "llama" | "strata";

const CHAVE = "ow.motor";
/** A fonte do Descobrir (`screens/Discover.tsx`), que acompanha o motor. */
const CHAVE_FONTE = "ow.discover.fonte";

const ouvintes = new Set<() => void>();

function ler(): Motor {
  try {
    return localStorage.getItem(CHAVE) === "strata" ? "strata" : "llama";
  } catch {
    return "llama";
  }
}

let atual: Motor = ler();

export function getMotor(): Motor {
  return atual;
}

/** A pessoa já escolheu (nas boas-vindas ou depois)? */
export function motorEscolhido(): boolean {
  try {
    return localStorage.getItem(CHAVE) != null;
  } catch {
    return false;
  }
}

export function setMotor(m: Motor): void {
  try {
    localStorage.setItem(CHAVE, m);
    localStorage.setItem(CHAVE_FONTE, m === "strata" ? "strata" : "hf");
  } catch {
    // sem armazenamento: vale só nesta sessão
  }
  if (m === atual) return;
  atual = m;
  for (const f of ouvintes) f();
}

export function subscribeMotor(f: () => void): () => void {
  ouvintes.add(f);
  return () => ouvintes.delete(f);
}

export function useMotor(): Motor {
  return useSyncExternalStore(subscribeMotor, getMotor);
}

/** Põe os modelos do motor padrão primeiro, sem mudar a ordem de cada grupo. */
export function ordenarPorMotor(gguf: string[], strata: string[], motor: Motor = atual): string[] {
  return motor === "strata" ? [...strata, ...gguf] : [...gguf, ...strata];
}
