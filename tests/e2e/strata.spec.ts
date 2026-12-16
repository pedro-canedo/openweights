import { test, expect, type Page } from "@playwright/test";

// O Strata no navegador, com o mock de `lib/strataMock.ts`: do Descobrir ao
// chat sem saber o que é Control, motor ou run config.

const nav = (page: Page) => page.getByRole("navigation").first();

async function abrirStrata(page: Page) {
  await page.goto("/");
  await nav(page).getByRole("button", { name: "Descobrir", exact: true }).click();
  await page.getByRole("radio", { name: "Strata · gigantes" }).click();
  await expect(page.getByRole("heading", { name: "Modelos gigantes no seu PC" })).toBeVisible();
}

test.afterEach(async ({ page }) => {
  await page.evaluate(() => localStorage.removeItem("ow.discover.fonte"));
});

test("baixar e conversar: prepara, baixa e abre o chat com o modelo", async ({ page }) => {
  await abrirStrata(page);
  await page.getByRole("button", { name: "Ver os modelos" }).click();

  const familias = page.getByRole("list", { name: "Famílias de modelos do Strata" });
  await expect(familias).toBeVisible();
  // O que cabe vem primeiro.
  await expect(familias.getByRole("button").first()).toContainText("Inkling 2 Mini");

  const tamanhos = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" });
  const sq10 = tamanhos.getByRole("row", { name: /SQ-10/ });
  await expect(sq10).toContainText("Cabe");
  await expect(tamanhos.getByRole("row", { name: /SQ-20/ })).toContainText("Pode ficar mais lento");

  await sq10.getByRole("button", { name: "Baixar e conversar" }).click();
  const plano = page.getByRole("region", { name: "Antes de baixar" });
  await expect(plano).toContainText("11,7 GB");
  await expect(plano).toContainText("motor do Strata para a sua placa");
  await plano.getByRole("button", { name: "Baixar", exact: true }).click();

  await expect(page.getByRole("progressbar").first()).toBeVisible();
  await expect(nav(page).getByRole("button", { name: "Chat", exact: true })).toHaveAttribute("aria-current", "page", {
    timeout: 15_000,
  });
  await expect(page.getByRole("main").getByRole("button", { name: /inkling-2-mini-sq-10/ })).toBeVisible();
});

test("o plano do download abre na linha clicada, à vista, mesmo com a tabela maior que a tela", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await abrirStrata(page);
  await page.getByRole("button", { name: "Ver os modelos" }).click();

  const tamanhos = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" });
  await tamanhos.getByRole("row").nth(1).getByRole("button", { name: "Baixar e conversar" }).click();
  const plano = page.getByRole("region", { name: "Antes de baixar" });
  await expect(plano).toBeInViewport();
  await expect(plano.getByRole("button", { name: "Baixar", exact: true })).toBeFocused();
  // Logo abaixo da linha que pediu, não no fim da tabela.
  const depois = await tamanhos.getByRole("row").nth(2).evaluate((tr) => tr.contains(document.activeElement));
  expect(depois).toBe(true);
});

test("um computador sem suporte recebe o motivo, não um botão quebrado", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { suportado: false };
  });
  await abrirStrata(page);
  await expect(page.getByText(/O Strata precisa de uma placa NVIDIA, AMD ou Intel Arc/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Ver os modelos" })).toHaveCount(0);
});

test("os modelos instalados aparecem em Meus Modelos com conversar e remover", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { instalado: true, modelos: ["inkling-2-mini-sq-10"] };
  });
  await page.goto("/");
  await nav(page).getByRole("button", { name: "Meus Modelos", exact: true }).click();
  const secao = page.getByRole("region", { name: "Modelos do Strata" });
  const item = secao.getByRole("listitem").filter({ hasText: "inkling-2-mini-sq-10" });
  await expect(item).toBeVisible();
  await item.getByRole("button", { name: "Remover" }).click();
  await expect(item).toContainText("libera 11,1 GB");
  await item.getByRole("button", { name: "Remover" }).click();
  await expect(secao).toHaveCount(0);
});

test("uma carga que falha vira o cartão do Strata com o log", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = {
      instalado: true,
      modelos: ["inkling-2-mini-sq-10"],
      falhaAoCarregar: "sem memória de vídeo",
    };
  });
  await page.goto("/");
  await nav(page).getByRole("button", { name: "Meus Modelos", exact: true }).click();
  await page.getByRole("region", { name: "Modelos do Strata" }).getByRole("button", { name: "Conversar" }).click();

  const caixa = page.getByRole("textbox").last();
  await caixa.fill("oi");
  await caixa.press("Enter");
  // Enquanto o Strata lê os pesos, a bolha diz isso (e não "aguardando").
  await expect(page.getByText("Carregando o modelo no Strata", { exact: false })).toBeVisible();

  const cartao = page.getByRole("alert").filter({ hasText: "O Strata não conseguiu atender" });
  await expect(cartao).toBeVisible({ timeout: 10_000 });
  await expect(cartao).toContainText("sem memória de vídeo");
  await cartao.getByRole("button", { name: "Ver o log" }).click();
  await expect(cartao).toContainText("ready: http://127.0.0.1:11780/v1");
});

test("o fim do download avisa de outra tela e leva ao chat", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { instalado: true, passoMs: 700 };
  });
  await abrirStrata(page);
  const sq10 = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" }).getByRole("row", { name: /SQ-10/ });
  await sq10.getByRole("button", { name: "Baixar e conversar" }).click();
  await page.getByRole("region", { name: "Antes de baixar" }).getByRole("button", { name: "Baixar", exact: true }).click();
  await expect(sq10.getByRole("progressbar")).toBeVisible();

  // Ninguém espera olhando: vai para outra tela.
  await nav(page).getByRole("button", { name: "Configurações", exact: true }).click();
  const aviso = page.getByText("inkling-2-mini-sq-10 está pronto no Strata.");
  await expect(aviso).toBeVisible({ timeout: 15_000 });
  await page.getByRole("button", { name: "Conversar" }).click();
  await expect(page.getByRole("main").getByRole("button", { name: /inkling-2-mini-sq-10/ })).toBeVisible();
});

test("uma falha no download diz o motivo e devolve o botão", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = {
      instalado: true,
      falhaNoDownload: "sha256 diferente em model-00003.safetensors",
    };
  });
  await abrirStrata(page);
  const sq10 = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" }).getByRole("row", { name: /SQ-10/ });
  await sq10.getByRole("button", { name: "Baixar e conversar" }).click();
  await page.getByRole("region", { name: "Antes de baixar" }).getByRole("button", { name: "Baixar", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "O download do Strata não terminou: sha256 diferente em model-00003.safetensors",
    { timeout: 10_000 },
  );
  await expect(sq10.getByRole("button", { name: "Baixar e conversar" })).toBeEnabled();
  await expect(nav(page).getByRole("button", { name: "Descobrir", exact: true })).toHaveAttribute("aria-current", "page");
});

test("reabrir o app no meio de um download mostra a barra na linha certa", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = {
      instalado: true,
      passoMs: 800,
      retomando: { familia: "inkling-2-mini", modelo: "SQ-15" },
    };
  });
  await abrirStrata(page);
  const tabela = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" });
  await expect(tabela.getByRole("row", { name: /SQ-15/ }).getByRole("progressbar")).toBeVisible();
  // Um download por vez: os outros tamanhos esperam.
  await expect(tabela.getByRole("row", { name: /SQ-10/ }).getByRole("button", { name: "Baixar e conversar" })).toBeDisabled();
});

test("um download parado avisa em 3 minutos e tentar de novo o destrava", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { instalado: true, travarEm: 20 };
  });
  await page.clock.install();
  await abrirStrata(page);
  const sq10 = page.getByRole("table", { name: "Tamanhos de Inkling 2 Mini" }).getByRole("row", { name: /SQ-10/ });
  await sq10.getByRole("button", { name: "Baixar e conversar" }).click();
  await page.getByRole("region", { name: "Antes de baixar" }).getByRole("button", { name: "Baixar", exact: true }).click();
  await page.clock.runFor(2_000);
  await expect(sq10).toContainText(/de 11,7 GB/);
  await expect(sq10.getByRole("alert")).toHaveCount(0);

  await page.clock.runFor(185_000);
  const aviso = sq10.getByRole("alert");
  await expect(aviso).toContainText("O download parou de avançar");
  await aviso.getByRole("button", { name: "Ver o log" }).click();
  await expect(aviso).toContainText("Waiting for huggingface.co");

  await aviso.getByRole("button", { name: "Tentar de novo" }).click();
  await page.clock.runFor(4_000);
  await expect(sq10.getByRole("alert")).toHaveCount(0);
  await page.clock.runFor(4_000);
  await expect(nav(page).getByRole("button", { name: "Chat", exact: true })).toHaveAttribute("aria-current", "page");
});

test("a troca rápida de motor muda o catálogo do Descobrir e a ordem do chat", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owStrata?: object }).__owStrata = { instalado: true, modelos: ["inkling-2-mini-sq-10"] };
  });
  await page.goto("/");
  const motor = page.getByRole("radiogroup", { name: "Motor padrão" });
  await nav(page).getByRole("button", { name: "Descobrir", exact: true }).click();
  await expect(page.getByRole("radio", { name: "Hugging Face" })).toHaveAttribute("aria-checked", "true");

  await motor.getByRole("radio", { name: "Strata" }).click();
  await expect(page.getByRole("heading", { name: "Modelos gigantes no seu PC" })).toBeVisible();

  await nav(page).getByRole("button", { name: "Chat", exact: true }).click();
  await page.getByRole("main").locator('button[aria-haspopup="true"]').first().click();
  // No seletor do chat, o modelo do Strata vem antes do GGUF da biblioteca.
  const strata = page.getByRole("button", { name: /inkling-2-mini-sq-10/ }).last();
  const gguf = page.getByRole("button", { name: /Qwen3-8B-UD-Q4_K_XL/ }).last();
  await expect(strata).toBeVisible();
  await expect(gguf).toBeVisible();
  const antes = await strata.evaluate(
    (a, b) => !!(a.compareDocumentPosition(b as Node) & Node.DOCUMENT_POSITION_FOLLOWING),
    await gguf.elementHandle(),
  );
  expect(antes).toBe(true);
  await page.keyboard.press("Escape");

  await motor.getByRole("radio", { name: "llama.cpp" }).click();
  await page.evaluate(() => localStorage.removeItem("ow.motor"));
});
