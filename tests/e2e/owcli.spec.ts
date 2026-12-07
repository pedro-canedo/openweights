import { test, expect, type Locator, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

// A tela do OwCLI no navegador, com o shell simulado de lib/terminals.ts.
// O que se prova aqui é o contrato da interface: abrir, digitar, o terminal
// sobreviver à troca de tela, fechar. O pseudoterminal de verdade tem os
// testes dele no crate lr_pty.

/** Terminal novo pelo menu "Nova sessão" (ou pelo botão do estado vazio). */
async function novoTerminal(page: Page) {
  const vazio = page.getByRole("button", { name: "Novo terminal" }).first();
  if (await page.getByRole("heading", { name: "Nenhuma sessão aberta" }).isVisible()) {
    await vazio.click();
    return;
  }
  await page.getByRole("button", { name: "Nova sessão" }).click();
  await page.getByRole("menuitem", { name: "Novo terminal" }).click();
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
});

test("abre um terminal, digita e o terminal sobrevive à troca de tela", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Nenhuma sessão aberta" })).toBeVisible();
  await page.getByRole("button", { name: "Novo terminal" }).first().click();

  const sessoes = page.getByRole("list", { name: "Terminais abertos" });
  await expect(sessoes.locator('[aria-current="true"]')).toContainText("bash");
  const tela = page.locator(".xterm-rows");
  await expect(tela).toContainText("voce@navegador");

  await page.keyboard.type("echo ola mundo");
  await page.keyboard.press("Enter");
  await expect(tela).toContainText("ola mundo");

  // Trocar de tela desmonta a tela, não o terminal.
  await page.getByRole("button", { name: "Chat", exact: true }).click();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await expect(page.locator(".xterm-rows")).toContainText("ola mundo");
});

test("duas sessões, setas trocam e fechar volta ao estado vazio", async ({ page }) => {
  const itens = page.getByRole("list", { name: "Terminais abertos" }).getByRole("listitem");
  await novoTerminal(page);
  await expect(itens).toHaveCount(1);
  await page.keyboard.type("echo primeira");
  await page.keyboard.press("Enter");
  await novoTerminal(page);
  await expect(itens).toHaveCount(2);
  const botoes = page.locator("[data-sessao]");
  await expect(botoes.nth(1)).toHaveAttribute("aria-current", "true");

  await botoes.nth(1).focus();
  await page.keyboard.press("ArrowUp");
  await expect(botoes.first()).toHaveAttribute("aria-current", "true");
  await expect(botoes.first()).toBeFocused();
  await expect(page.locator(".xterm-rows")).toContainText("primeira");

  const fechar = page.getByRole("button", { name: /^Fechar bash/ });
  while ((await fechar.count()) > 0) {
    await fechar.first().click();
  }
  await expect(page.getByRole("heading", { name: "Nenhuma sessão aberta" })).toBeVisible();
});

test("menu de contexto limpa a tela e fecha a sessão", async ({ page }) => {
  await page.getByRole("button", { name: "Novo terminal" }).first().click();
  await page.keyboard.type("echo marca-unica");
  await page.keyboard.press("Enter");
  const tela = page.locator(".xterm-rows");
  await expect(tela).toContainText("marca-unica");

  await page.getByRole("region", { name: "bash" }).click({ button: "right", position: { x: 200, y: 120 } });
  const menu = page.getByRole("menu", { name: "Ações do terminal" });
  await expect(menu).toBeVisible();
  // Sem seleção, copiar não tem o que copiar.
  await expect(menu.getByRole("menuitem", { name: "Copiar" })).toBeDisabled();
  await menu.getByRole("menuitem", { name: "Limpar a tela" }).click();
  await expect(tela).not.toContainText("marca-unica");

  await page.getByRole("region", { name: "bash" }).click({ button: "right", position: { x: 200, y: 120 } });
  await page.getByRole("menuitem", { name: "Fechar a sessão" }).click();
  await expect(page.getByRole("heading", { name: "Nenhuma sessão aberta" })).toBeVisible();
});

test("a sessão fora de vista que pede atenção aparece na lista", async ({ page }) => {
  await novoTerminal(page);
  await page.keyboard.type("avisar Aprovar o comando?");
  await page.keyboard.press("Enter");
  // Troca de sessão antes do aviso chegar: ele vem para a que não está à vista.
  await novoTerminal(page);
  const primeira = page.locator("[data-sessao]").first();
  await expect(primeira).toContainText("pede sua atenção");
  await primeira.click();
  await expect(primeira).not.toContainText("pede sua atenção");
});

test("grade de dois painéis: cada sessão no seu, sem duplicar", async ({ page }) => {
  await page.getByRole("button", { name: "Novo terminal" }).first().click();
  await page.keyboard.type("echo painel-um");
  await page.keyboard.press("Enter");

  const dois = page.getByRole("button", { name: "Dois lado a lado" });
  await dois.click();
  await expect(dois).toHaveAttribute("aria-pressed", "true");
  const p1 = page.locator('[data-painel="0"]');
  const p2 = page.locator('[data-painel="1"]');
  await expect(p2).toContainText("Escolha uma sessão na lista");

  await p2.getByRole("button", { name: "Novo terminal" }).click();
  await expect(page.locator(".xterm-rows")).toHaveCount(2);
  await page.keyboard.type("echo painel-dois");
  await page.keyboard.press("Enter");
  await expect(p2.locator(".xterm-rows")).toContainText("painel-dois");
  await expect(p1.locator(".xterm-rows")).toContainText("painel-um");
  await expect(p1.locator(".xterm-rows")).not.toContainText("painel-dois");

  // A sessão 1 já está à vista: clicar nela na lista leva o foco ao painel
  // dela, não a copia para o painel com foco.
  await page.locator("[data-sessao]").first().click();
  await expect(page.locator(".xterm-rows")).toHaveCount(2);
  await expect(p2.locator(".xterm-rows")).toContainText("painel-dois");
  await expect(page.locator("[data-sessao]").first()).toHaveAttribute("aria-current", "true");
});

test("quatro painéis e de volta a um mantém as sessões vivas", async ({ page }) => {
  await page.getByRole("button", { name: "Novo terminal" }).first().click();
  await page.keyboard.type("echo sobrevive");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Quatro em grade" }).click();
  await expect(page.locator("[data-painel]")).toHaveCount(4);
  await expect(page.getByRole("separator")).toHaveCount(3);
  await page.getByRole("button", { name: "Um painel" }).click();
  await expect(page.locator("[data-painel]")).toHaveCount(1);
  await expect(page.locator(".xterm-rows")).toContainText("sobrevive");
});

test("o agente abre pelo diálogo com aprovação e sandbox escolhidos", async ({ page }) => {
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const dialogo = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await expect(dialogo).toBeVisible();
  // Sem projeto, a conversa é avulsa: nunca mais a pasta pessoal.
  await expect(dialogo.getByLabel("Projeto")).toHaveValue("");
  await expect(dialogo).toContainText("Nenhum — conversa avulsa (~/OwCLI/…)");
  // O primeiro do catálogo (os locais vêm antes) já vem escolhido.
  await expect(dialogo.getByLabel("Modelo")).toHaveValue("local:Qwen3-Coder-30B");
  await dialogo.getByLabel("Modelo").selectOption("openrouter:qwen/qwen3-coder");
  await dialogo.getByLabel("Quando pedir sua aprovação").selectOption("untrusted");
  await dialogo.getByLabel("O que ele pode fazer").selectOption("read-only");
  await dialogo.getByRole("button", { name: "Abrir", exact: true }).click();
  await expect(dialogo).toBeHidden();
  const tela = page.locator(".xterm-rows");
  await expect(tela).toContainText("OwCLI");
  await expect(tela).toContainText("modelo: openrouter:qwen/qwen3-coder");
  await expect(tela).toContainText("aprovação: untrusted · sandbox: read-only");
  await expect(page.locator("[data-sessao]").first()).toContainText("OwCLI");
  // A pasta avulsa nasce em ~/OwCLI/<AAAAMMDD-HHMMSS-xxxx>.
  await expect(page.locator("[data-sessao]").first()).toHaveAttribute(
    "title",
    /^\/home\/voce\/OwCLI\/\d{8}-\d{6}-[0-9a-f]{4}$/,
  );

  // O modelo fica lembrado para a próxima sessão; aprovação e sandbox voltam
  // ao recomendado (a escolha de uma vez não vaza para a seguinte).
  await page.getByRole("button", { name: "Nova sessão" }).click();
  await page.getByRole("menuitem", { name: "Agente OwCLI…" }).click();
  const outra = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await expect(outra.getByLabel("Modelo")).toHaveValue("openrouter:qwen/qwen3-coder");
  await expect(outra.getByLabel("Quando pedir sua aprovação")).toHaveValue("on-request");
  await expect(outra.getByLabel("O que ele pode fazer")).toHaveValue("workspace-write");
});

test("a sessão que morre na abertura com o banco ocupado é reaberta sozinha, igual", async ({ page }) => {
  await page.evaluate(() => {
    (globalThis as { __owcliBancoOcupado?: boolean }).__owcliBancoOcupado = true;
  });
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const dialogo = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await dialogo.getByLabel("O que ele pode fazer").selectOption("read-only");
  await dialogo.getByRole("button", { name: "Abrir", exact: true }).click();

  await expect(page.getByText(/Os bancos estão íntegros, e a sessão foi aberta de novo/)).toBeVisible();
  // A aba que morreu sai; a nova abre com as mesmas escolhas.
  await expect(page.locator("[data-sessao]")).toHaveCount(1);
  const tela = page.locator(".xterm-rows");
  await expect(tela).toContainText("aprovação: on-request · sandbox: read-only");
  await expect(tela).not.toContainText("local database");
});

test("sem modelo nenhum, o diálogo mostra de onde tirar um", async ({ page }) => {
  await page.addInitScript(() => {
    (window as { __owcliSemModelos?: boolean }).__owcliSemModelos = true;
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const dialogo = page.getByRole("dialog", { name: "Escolha o cérebro do OwCLI" });
  await expect(dialogo).toBeVisible();
  await expect(dialogo.getByRole("button", { name: "Abrir", exact: true })).toHaveCount(0);
  await expect(dialogo).toContainText("2 modelos na biblioteca, servidor parado.");

  // Continuar uma conversa gravada também cai aqui, em vez de abrir sem modelo.
  await dialogo.getByRole("button", { name: "Fechar" }).click();
  await page
    .getByRole("button", { name: "Continuar a conversa Migração do banco" })
    .click();
  await expect(page.getByRole("dialog", { name: "Escolha o cérebro do OwCLI" })).toBeVisible();

  // As ações levam à tela certa e fecham o diálogo.
  await page.getByRole("button", { name: "Configurar em Fontes" }).first().click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Fontes", exact: true })).toHaveAttribute(
    "aria-current",
    "page",
  );
});

test("o histórico continua uma conversa e renomeia outra", async ({ page }) => {
  const historico = page.getByRole("region", { name: "Conversas" });
  await expect(historico.getByRole("listitem")).toHaveCount(2);
  await expect(historico).toContainText("projetos/api");

  await historico
    .getByRole("button", { name: "Continuar a conversa Conserte o teste que falha no parser" })
    .click();
  const tela = page.locator(".xterm-rows");
  await expect(tela).toContainText("retomando 01a0e747-cde3-79e1-bd44-168d74d9976c");
  // O modelo da conversa, que ainda está no catálogo.
  await expect(tela).toContainText("modelo: local:Qwen3-Coder-30B");
  await expect(tela).toContainText("aprovação: on-request · sandbox: workspace-write");

  await historico.getByRole("button", { name: "Ações da conversa Migração do banco" }).click();
  await page.getByRole("menuitem", { name: "Renomear" }).click();
  const dialogo = page.getByRole("dialog", { name: "Renomear a conversa" });
  const campo = dialogo.getByLabel("Nome da conversa");
  await expect(campo).toBeFocused();
  await expect(campo).toHaveValue("Migração do banco");
  await campo.fill("Migração para o Postgres");
  await campo.press("Enter");
  await expect(dialogo).toBeHidden();
  await expect(historico).toContainText("Migração para o Postgres");
});

test("a tela do OwCLI não tem violação séria de acessibilidade", async ({ page }) => {
  await page.getByRole("button", { name: "Novo terminal" }).first().click();
  await expect(page.locator(".xterm-rows")).toContainText("voce@navegador");
  const r = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  const graves = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
  expect(graves.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
});

test("sem o agente instalado, o + oferece instalar com o tamanho e segue para abrir", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owcliNaoInstalado?: boolean }).__owcliNaoInstalado = true;
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Nova sessão" }).click();
  await page.getByRole("menuitem", { name: "Agente OwCLI…" }).click();

  const instalar = page.getByRole("dialog", { name: "Instalar o agente OwCLI" });
  await expect(instalar).toBeVisible();
  // O tamanho vem antes de qualquer download: só baixa se a pessoa aceitar.
  await expect(instalar).toContainText("baixados uma vez só");
  const baixar = instalar.getByRole("button", { name: /^Baixar e instalar \(.+ MB\)$/ });
  await expect(baixar).toBeFocused();
  await baixar.click();

  // Instalado, segue direto para escolher modelo e pasta.
  const abrir = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await expect(abrir).toBeVisible();
  await abrir.getByRole("button", { name: "Abrir", exact: true }).click();
  await expect(page.locator(".xterm-rows")).toContainText("OwCLI");
});

test("uma instalação que falha diz por quê e deixa tentar de novo", async ({ page }) => {
  await page.addInitScript(() => {
    const g = globalThis as { __owcliNaoInstalado?: boolean; __owcliFalhaAoInstalar?: boolean };
    g.__owcliNaoInstalado = true;
    g.__owcliFalhaAoInstalar = true;
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const instalar = page.getByRole("dialog", { name: "Instalar o agente OwCLI" });
  await instalar.getByRole("button", { name: /^Baixar e instalar/ }).click();
  await expect(instalar.getByRole("alert")).toContainText("sha256 não confere");
  await expect(instalar.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Abrir o agente OwCLI" })).toHaveCount(0);
});

test("sem pacote do agente para a máquina, a tela explica e os terminais seguem", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owcliSemSuporte?: boolean }).__owcliSemSuporte = true;
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const aviso = page.getByRole("dialog", { name: "O agente OwCLI não está disponível aqui" });
  await expect(aviso).toBeVisible();
  await aviso.getByRole("button", { name: "Fechar" }).click();
  await page.getByRole("button", { name: "Nova sessão" }).click();
  await page.getByRole("menuitem", { name: "Novo terminal" }).click();
  await expect(page.locator(".xterm-rows")).toContainText("voce@navegador");
});

test("o painel vazio da grade também abre o agente", async ({ page }) => {
  await page.getByRole("button", { name: "Novo terminal" }).first().click();
  await page.getByRole("button", { name: "Dois lado a lado" }).click();
  const p2 = page.locator('[data-painel="1"]');
  await p2.getByRole("button", { name: "Agente OwCLI" }).click();
  const abrir = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await abrir.getByRole("button", { name: "Abrir", exact: true }).click();
  await expect(p2.locator(".xterm-rows")).toContainText("OwCLI");
});

// ------------------------------------------------ projetos e excluir ---

/** Abre o agente pelo diálogo e manda uma mensagem (que grava a conversa). */
async function conversar(page: Page, mensagem: string, sair = true) {
  await page
    .getByRole("dialog", { name: "Abrir o agente OwCLI" })
    .getByRole("button", { name: "Abrir", exact: true })
    .click();
  const tela = page.locator(".xterm-rows").last();
  await expect(tela).toContainText("sandbox: workspace-write");
  await page.keyboard.type(mensagem);
  await page.keyboard.press("Enter");
  await expect(tela).toContainText("•");
  if (!sair) return;
  // Sair relê o histórico; a aba fica, com o processo terminado.
  await page.keyboard.type("exit");
  await page.keyboard.press("Enter");
}

test("projeto com pasta nova: o + dele abre o agente lá e a conversa fica nele", async ({ page }) => {
  const projetos = page.getByRole("region", { name: "Projetos" });
  await expect(projetos).toContainText("Um projeto junta as conversas de uma pasta");
  await projetos.getByRole("button", { name: "Novo projeto" }).click();

  const dialogo = page.getByRole("dialog", { name: "Novo projeto" });
  const nome = dialogo.getByLabel("Nome do projeto");
  await expect(nome).toBeFocused();
  await nome.fill("Meu Site (v2)");
  await expect(dialogo.getByLabel(/Criar pasta nova em/)).toBeChecked();
  await expect(dialogo).toContainText("~/OwCLI/projetos/meu-site-v2");
  await nome.press("Enter");
  await expect(dialogo).toBeHidden();

  await projetos.getByRole("button", { name: "Novo agente em Meu Site (v2)" }).click();
  const agente = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await expect(agente.getByLabel("Projeto").locator("option:checked")).toHaveText("Meu Site (v2)");
  await expect(agente).toContainText("/home/voce/OwCLI/projetos/meu-site-v2");
  await conversar(page, "monte a página inicial");

  // A conversa aparece dentro do projeto, não entre as soltas.
  const doProjeto = projetos.getByRole("list", { name: "Conversas de Meu Site (v2)" });
  await expect(doProjeto).toContainText("monte a página inicial");
  await expect(page.getByRole("region", { name: "Conversas" })).toHaveCount(1);
  await expect(page.getByRole("region", { name: "Conversas" })).not.toContainText(
    "monte a página inicial",
  );

  // Recolher esconde e fica lembrado.
  const cabeca = projetos.getByRole("button", { name: "Meu Site (v2)", exact: true });
  await expect(cabeca).toHaveAttribute("aria-expanded", "true");
  await cabeca.click();
  await expect(cabeca).toHaveAttribute("aria-expanded", "false");
  await expect(doProjeto).toHaveCount(0);
  expect(await page.evaluate(() => localStorage.getItem("ow.owcli.projetosAbertos"))).toContain(
    "false",
  );

  // Renomear pelo menu do projeto.
  await projetos.getByRole("button", { name: "Ações do projeto Meu Site (v2)" }).click();
  await page.getByRole("menuitem", { name: "Renomear" }).click();
  const renomear = page.getByRole("dialog", { name: "Renomear o projeto" });
  await renomear.getByLabel("Nome do projeto").fill("Site");
  await renomear.getByRole("button", { name: "Renomear" }).click();
  await expect(projetos.getByRole("button", { name: "Site", exact: true })).toBeVisible();

  // Remover da lista não apaga nada: as conversas passam às soltas.
  await projetos.getByRole("button", { name: "Ações do projeto Site" }).click();
  await page.getByRole("menuitem", { name: "Remover da lista" }).click();
  const confirma = page.getByRole("dialog", { name: "Remover Site da lista?" });
  await expect(confirma).toContainText("ficam como estão");
  await confirma.getByRole("button", { name: "Remover da lista" }).click();
  await expect(page.getByRole("region", { name: "Conversas" })).toContainText(
    "monte a página inicial",
  );
});

test("projeto numa pasta existente, criado de dentro do diálogo do agente", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __pastaEscolhida?: string }).__pastaEscolhida = "/home/voce";
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  const agente = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await agente.getByLabel("Projeto").selectOption({ label: "+ Novo projeto…" });

  const dialogo = page.getByRole("dialog", { name: "Novo projeto" });
  await dialogo.getByLabel("Nome do projeto").fill("Api");
  await dialogo.getByLabel("Usar uma pasta existente…").check();
  await expect(dialogo.getByRole("button", { name: "Criar projeto" })).toBeDisabled();
  await dialogo.getByRole("button", { name: "Escolher…" }).click();
  // A pasta pessoal é recusada, com o motivo.
  await dialogo.getByRole("button", { name: "Criar projeto" }).click();
  await expect(dialogo.getByRole("alert")).toContainText("pasta pessoal");

  await page.evaluate(() => {
    (globalThis as { __pastaEscolhida?: string }).__pastaEscolhida = "/home/voce/projetos/api";
  });
  await dialogo.getByRole("button", { name: "Escolher…" }).click();
  await dialogo.getByRole("button", { name: "Criar projeto" }).click();
  await expect(dialogo).toBeHidden();

  // O projeto criado já vem escolhido, e a conversa antiga daquela pasta
  // passa a aparecer nele.
  await expect(agente.getByLabel("Projeto").locator("option:checked")).toHaveText("Api");
  await expect(agente).toContainText("O agente trabalha em /home/voce/projetos/api.");
  await agente.getByRole("button", { name: "Cancelar" }).click();
  await expect(
    page.getByRole("region", { name: "Projetos" }).getByRole("list", { name: "Conversas de Api" }),
  ).toContainText("Conserte o teste que falha no parser");
});

test("excluir uma conversa, desfazer, e excluir de novo perguntando da pasta", async ({ page }) => {
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  await conversar(page, "escreva um script de backup", false);
  // Outra sessão do agente relê o histórico: a conversa da primeira, ainda
  // aberta, aparece sem esperar ela acabar.
  await page.getByRole("button", { name: "Nova sessão" }).click();
  await page.getByRole("menuitem", { name: "Agente OwCLI…" }).click();
  await page
    .getByRole("dialog", { name: "Abrir o agente OwCLI" })
    .getByRole("button", { name: "Abrir", exact: true })
    .click();
  const conversas = page.getByRole("region", { name: "Conversas" });
  const nova = conversas.getByRole("listitem").filter({ hasText: "escreva um script de backup" });
  await expect(nova).toHaveCount(1);

  // Com a aba do agente aberta, a exclusão é recusada.
  await nova.getByRole("button", { name: /^Ações da conversa/ }).click();
  await page.getByRole("menuitem", { name: "Excluir" }).click();
  await expect(page.getByText("Esta conversa está aberta numa aba.")).toBeVisible();
  await expect(nova).toHaveCount(1);
  await page.getByRole("button", { name: /^Fechar OwCLI/ }).first().click();

  // Excluir some com ela na hora; Desfazer a traz de volta.
  await nova.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Excluir" }).click();
  await expect(nova).toHaveCount(0);
  await page.getByRole("button", { name: "Desfazer" }).click();
  await expect(nova).toHaveCount(1);

  // De novo, pelo Delete, deixando o aviso sair: a pasta avulsa tem
  // arquivos, então pergunta antes, com os números.
  await nova.getByRole("button", { name: /^Continuar a conversa/ }).focus();
  await page.keyboard.press("Delete");
  await expect(nova).toHaveCount(0);
  // O foco não cai no vazio: vai para a conversa vizinha.
  await expect(conversas.locator("[data-conversa]:focus")).toHaveCount(1);
  const aviso = page.locator("[aria-live] > div").filter({ hasText: "excluída." });
  await aviso.getByRole("button", { name: "Fechar" }).click();
  const pergunta = page.getByRole("dialog", { name: /^Apagar também a pasta de “/ });
  await expect(pergunta).toContainText("12 arquivos");
  await expect(pergunta).toContainText("(3 MB)");
  // No que apaga, o foco nasce no "Manter pasta".
  await expect(pergunta.getByRole("button", { name: "Manter pasta" })).toBeFocused();
  await pergunta.getByRole("button", { name: "Apagar", exact: true }).click();
  await expect(pergunta).toBeHidden();
  await expect(conversas.getByRole("listitem")).toHaveCount(2);
});

test("projeto com a pasta sumida fica esmaecido, com aviso e sem violação de acessibilidade", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __pastaEscolhida?: string }).__pastaEscolhida = "/home/voce/projetos/api";
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  const projetos = page.getByRole("region", { name: "Projetos" });
  await projetos.getByRole("button", { name: "Novo projeto" }).click();
  const dialogo = page.getByRole("dialog", { name: "Novo projeto" });
  await dialogo.getByLabel("Nome do projeto").fill("Api");
  await dialogo.getByLabel("Usar uma pasta existente…").check();
  await dialogo.getByRole("button", { name: "Escolher…" }).click();
  await dialogo.getByRole("button", { name: "Criar projeto" }).click();
  await expect(dialogo).toBeHidden();

  // A pasta some; a tela relê os projetos ao voltar.
  await page.evaluate(() => {
    (globalThis as { __owcliPastasSumidas?: string[] }).__owcliPastasSumidas = [
      "/home/voce/projetos/api",
    ];
  });
  await page.getByRole("button", { name: "Chat", exact: true }).click();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await expect(projetos).toContainText("A pasta /home/voce/projetos/api não existe mais.");
  await expect(projetos.getByRole("button", { name: "Novo agente em Api" })).toBeDisabled();

  await projetos.getByRole("button", { name: "Ações do projeto Api" }).click();
  await expect(page.getByRole("menuitem", { name: "Abrir a pasta" })).toBeDisabled();
  const r = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  const graves = r.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
  expect(graves.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(projetos.getByRole("button", { name: "Ações do projeto Api" })).toBeFocused();
});

test("continuar uma conversa cuja pasta sumiu explica e oferece excluir", async ({ page }) => {
  await page.addInitScript(() => {
    (globalThis as { __owcliPastasSumidas?: string[] }).__owcliPastasSumidas = [
      "/home/voce/projetos/web",
    ];
  });
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await page.getByRole("button", { name: "Continuar a conversa Migração do banco" }).click();
  const dialogo = page.getByRole("dialog", { name: "A pasta desta conversa não existe mais" });
  await expect(dialogo).toContainText("/home/voce/projetos/web");
  await dialogo.getByRole("button", { name: "Excluir a conversa" }).click();
  await expect(dialogo).toBeHidden();
  await expect(page.getByRole("region", { name: "Conversas" })).not.toContainText(
    "Migração do banco",
  );
  await expect(page.getByRole("button", { name: "Desfazer" })).toBeVisible();
});

test("o Desfazer que falha avisa, não apaga, e Tentar de novo a traz de volta", async ({ page }) => {
  const conversas = page.getByRole("region", { name: "Conversas" });
  const item = conversas.getByRole("listitem").filter({ hasText: "Migração do banco" });
  await expect(item).toHaveCount(1);
  await page.evaluate(() => {
    (globalThis as { __owcliFalhaAoDesfazer?: boolean }).__owcliFalhaAoDesfazer = true;
  });
  await item.getByRole("button", { name: /^Ações da conversa/ }).click();
  await page.getByRole("menuitem", { name: "Excluir" }).click();
  await expect(item).toHaveCount(0);
  await page.getByRole("button", { name: "Desfazer" }).click();
  const aviso = page.locator("[aria-live] > div").filter({ hasText: "não voltou para a lista" });
  await expect(aviso).toContainText("mas não será apagada");

  await page.evaluate(() => {
    (globalThis as { __owcliFalhaAoDesfazer?: boolean }).__owcliFalhaAoDesfazer = false;
  });
  await aviso.getByRole("button", { name: "Tentar de novo" }).click();
  await expect(item).toHaveCount(1);
});

test("o projeto cuja pasta sumiu com o diálogo aberto não vira conversa avulsa", async ({ page }) => {
  const projetos = page.getByRole("region", { name: "Projetos" });
  await projetos.getByRole("button", { name: "Novo projeto" }).click();
  const novo = page.getByRole("dialog", { name: "Novo projeto" });
  await novo.getByLabel("Nome do projeto").fill("Notas");
  await novo.getByLabel("Nome do projeto").press("Enter");
  await expect(novo).toBeHidden();

  // A pasta some sem a tela reler os projetos: o "+" ainda está ativo, e o
  // diálogo, que relê ao abrir, descobre.
  await page.evaluate(() => {
    (globalThis as { __owcliPastasSumidas?: string[] }).__owcliPastasSumidas = [
      "/home/voce/OwCLI/projetos/notas",
    ];
  });
  await projetos.getByRole("button", { name: "Novo agente em Notas" }).click();
  const agente = page.getByRole("dialog", { name: "Abrir o agente OwCLI" });
  await expect(agente).toContainText("A pasta /home/voce/OwCLI/projetos/notas não existe mais.");
  await expect(agente.getByRole("button", { name: "Abrir", exact: true })).toBeDisabled();
  // Escolher "nenhum" é o jeito de abrir avulsa, de propósito.
  await agente.getByLabel("Projeto").selectOption({ index: 0 });
  await expect(agente.getByRole("button", { name: "Abrir", exact: true })).toBeEnabled();
});

// ------------------------------------------- o Desfazer que expira ---
//
// O aviso conta 8 s pelo relógio da página. Com o relógio do Playwright, o
// teste pula esse tempo em vez de esperar por ele.

/** As pastas que a simulação ainda tem (criadas ou "escritas"). */
const pastasDaSimulacao = (page: Page) =>
  page.evaluate(() => (globalThis as { __owcliPastas?: () => string[] }).__owcliPastas?.() ?? []);

/** Abre a página com o relógio do Playwright no lugar do da página. */
async function comRelogio(page: Page) {
  await page.clock.install();
  await page.reload();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
}

/** Exclui pelo menu da conversa e deixa o Desfazer passar sem tocar nele. */
async function excluirEDeixarExpirar(page: Page, item: Locator) {
  await item.getByRole("button", { name: /^Ações da conversa/ }).click();
  await page.getByRole("menuitem", { name: "Excluir" }).click();
  await expect(item).toHaveCount(0);
  const desfazer = page.getByRole("button", { name: "Desfazer" });
  await expect(desfazer).toBeVisible();
  // O aviso pausa com o ponteiro ou o foco em cima; longe dele, ele corre.
  await page.mouse.move(0, 0);
  await page.clock.fastForward(8_400);
  await expect(desfazer).toHaveCount(0);
}

test("o Desfazer expira: apaga de vez e a pasta avulsa vazia vai junto, sem perguntar", async ({ page }) => {
  await comRelogio(page);
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  await conversar(page, "explique o projeto");
  const pasta = await page.locator("[data-sessao]").first().getAttribute("title");
  expect(pasta).toMatch(/^\/home\/voce\/OwCLI\/\d{8}-\d{6}-[0-9a-f]{4}$/);
  expect(await pastasDaSimulacao(page)).toContain(pasta);

  const conversas = page.getByRole("region", { name: "Conversas" });
  const item = conversas.getByRole("listitem").filter({ hasText: "explique o projeto" });
  await expect(item).toHaveCount(1);
  await excluirEDeixarExpirar(page, item);

  // Vazia, a pasta vai sem pergunta nenhuma.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect.poll(() => pastasDaSimulacao(page)).not.toContain(pasta);
  // Relida do backend ao voltar à tela, a lista continua sem ela.
  await page.getByRole("button", { name: "Chat", exact: true }).click();
  await page.getByRole("button", { name: "OwCLI", exact: true }).click();
  await expect(conversas.getByRole("listitem")).toHaveCount(2);
  await expect(conversas).not.toContainText("explique o projeto");
});

test("o Desfazer expira com a pasta cheia: pergunta, e Manter pasta a guarda", async ({ page }) => {
  await comRelogio(page);
  await page.getByRole("button", { name: "Abrir o agente OwCLI" }).click();
  await conversar(page, "escreva os testes do parser");
  const pasta = await page.locator("[data-sessao]").first().getAttribute("title");

  const conversas = page.getByRole("region", { name: "Conversas" });
  const item = conversas.getByRole("listitem").filter({ hasText: "escreva os testes do parser" });
  await excluirEDeixarExpirar(page, item);

  const pergunta = page.getByRole("dialog", { name: /^Apagar também a pasta de “/ });
  await expect(pergunta).toContainText(pasta!);
  await expect(pergunta).toContainText("12 arquivos");
  await pergunta.getByRole("button", { name: "Manter pasta" }).click();
  await expect(pergunta).toBeHidden();
  // A conversa foi embora; a pasta, com o que o agente escreveu, ficou.
  await expect(item).toHaveCount(0);
  await expect.poll(() => pastasDaSimulacao(page)).toContain(pasta);
});

test("o Desfazer expira numa conversa de projeto: a pasta do projeto fica", async ({ page }) => {
  await comRelogio(page);
  const projetos = page.getByRole("region", { name: "Projetos" });
  await projetos.getByRole("button", { name: "Novo projeto" }).click();
  const dialogo = page.getByRole("dialog", { name: "Novo projeto" });
  await dialogo.getByLabel("Nome do projeto").fill("Docs");
  await dialogo.getByLabel("Nome do projeto").press("Enter");
  await expect(dialogo).toBeHidden();

  await projetos.getByRole("button", { name: "Novo agente em Docs" }).click();
  await conversar(page, "escreva o guia de instalação");
  const doProjeto = projetos.getByRole("list", { name: "Conversas de Docs" });
  const item = doProjeto.getByRole("listitem").filter({ hasText: "escreva o guia de instalação" });
  await expect(item).toHaveCount(1);
  await excluirEDeixarExpirar(page, item);

  // Pasta de projeto nunca é do app para apagar: nem pergunta.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await pastasDaSimulacao(page)).toContain("/home/voce/OwCLI/projetos/docs");
  await expect(projetos.getByRole("button", { name: "Docs", exact: true })).toBeVisible();
});
