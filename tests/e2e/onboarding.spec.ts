import { test, expect, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

// O primeiro uso, como numa instalação nova (sem motor e sem modelo): o
// computador, o motor e o primeiro modelo, com "Baixar e conversar".

async function instalacaoNova(page: Page) {
  await page.addInitScript(() => {
    (globalThis as { __owInstalacaoNova?: boolean }).__owInstalacaoNova = true;
  });
  await page.goto("/");
  return page.getByRole("dialog", { name: "Bem-vindo ao OpenWeights" });
}

test("do computador ao primeiro modelo, em três passos", async ({ page }) => {
  const dialogo = await instalacaoNova(page);
  await expect(dialogo).toBeVisible();
  const passos = dialogo.getByRole("listitem");
  // O passo feito troca o número pelo ✓.
  await expect(passos).toHaveText(["Seu computador", "2O motor", "3Primeiro modelo"]);
  // Com o hardware lido, o passo de agora é o motor.
  await expect(dialogo.locator('[aria-current="step"]')).toHaveText(/O motor/);

  await dialogo.getByRole("button", { name: "Instalar o motor" }).click();
  await expect(dialogo.getByRole("heading", { name: "Escolha o seu primeiro modelo" })).toBeVisible();
  await expect(dialogo.locator('[aria-current="step"]')).toHaveText(/Primeiro modelo/);
  await expect(dialogo).toContainText("Motor de IA pronto!");

  // Três sugestões, cada uma com a versão recomendada e o veredito.
  const baixar = dialogo.getByRole("button", { name: /^Baixar e conversar com / });
  await expect(baixar).toHaveCount(3);
  await expect(dialogo).toContainText("Qwen4 35B-A3B");
  await expect(dialogo).toContainText("UD-Q4_K_XL");

  await dialogo.getByRole("button", { name: "Baixar e conversar com Qwen4 35B-A3B" }).click();
  await expect(dialogo).toContainText("Baixando Qwen4 35B-A3B…");
  await expect(dialogo.getByRole("progressbar")).toBeVisible();

  // Fechar não cancela: o download segue no painel de downloads.
  await dialogo.getByRole("button", { name: "Continuar em segundo plano" }).click();
  await expect(dialogo).toBeHidden();
});

test("escolher em Descobrir fecha o primeiro uso e leva até lá", async ({ page }) => {
  const dialogo = await instalacaoNova(page);
  await dialogo.getByRole("button", { name: "Instalar o motor" }).click();
  await dialogo.getByRole("button", { name: "Escolher em Descobrir" }).click();
  await expect(dialogo).toBeHidden();
  await expect(page.getByRole("button", { name: "Descobrir", exact: true })).toHaveAttribute(
    "aria-current",
    "page",
  );
});

test("o primeiro uso não tem violação séria de acessibilidade", async ({ page }) => {
  const dialogo = await instalacaoNova(page);
  await dialogo.getByRole("button", { name: "Instalar o motor" }).click();
  await expect(dialogo.getByRole("button", { name: /^Baixar e conversar com / })).toHaveCount(3);
  const r = await new AxeBuilder({ page })
    .include('[role="dialog"]')
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  const graves = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
  expect(graves.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
});

test("escolher o Strata nas boas-vindas prepara ele e sugere o tamanho recomendado", async ({ page }) => {
  const dialogo = await instalacaoNova(page);
  const motores = dialogo.getByRole("radiogroup", { name: "Escolha o motor" });
  await expect(motores.getByRole("radio", { name: /llama\.cpp/ })).toHaveAttribute("aria-checked", "true");
  await motores.getByRole("radio", { name: /Strata/ }).click();
  await dialogo.getByRole("button", { name: "Preparar o Strata" }).click();

  await expect(dialogo).toContainText("Strata pronto.", { timeout: 10_000 });
  const baixar = dialogo.getByRole("button", { name: /^Baixar e conversar com / });
  await expect(baixar).toHaveCount(2);
  // O tamanho que o próprio Strata recomenda, não o maior que cabe.
  await expect(dialogo.getByRole("listitem").filter({ hasText: "Inkling 2 Mini" })).toContainText("SQ-15");
  await expect(dialogo.getByRole("listitem").filter({ hasText: "Qwen4-35B-A3B" })).toContainText("Compact");

  await dialogo.getByRole("button", { name: "Baixar e conversar com Inkling 2 Mini" }).click();
  await expect(dialogo).toBeHidden();
  // O download anda no Descobrir, no catálogo do Strata.
  await expect(page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" }).getByRole("row", { name: /SQ-15/ }).getByRole("progressbar")).toBeVisible();
  // E o motor padrão passou a ser o Strata.
  await expect(page.getByRole("radiogroup", { name: "Motor padrão" }).getByRole("radio", { name: "Strata" })).toHaveAttribute("aria-checked", "true");
});

test("sem placa que o Strata usa, a opção dele fica desligada com o motivo", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { suportado: false };
  });
  const dialogo = await instalacaoNova(page);
  const strata = dialogo.getByRole("radiogroup", { name: "Escolha o motor" }).getByRole("radio", { name: /Strata/ });
  await expect(strata).toHaveAttribute("aria-disabled", "true");
  await expect(strata).toContainText("O Strata precisa de uma placa NVIDIA, AMD ou Intel Arc");
  await strata.click({ force: true });
  await expect(strata).toHaveAttribute("aria-checked", "false");
});
