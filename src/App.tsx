import { Fragment, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { listLocalModels } from "./lib/api";
import { enderecoDaAjuda, montarComandos, novaConversa, TELAS_POR_NUMERO } from "./lib/comandos";
import { openUrl } from "./lib/openExternal";
import { aplicarEscala, escalaGuardada } from "./lib/escala";
import { decidirModoInicial, useModo } from "./lib/mode";
import { navigate, onNavigate, type Screen } from "./lib/nav";
import { aoConcluirDownload, iniciarDownloads } from "./lib/downloads";
import { aoConcluirStrata } from "./lib/strata";
import { notificarSemFoco } from "./lib/notificar";
import { errorMessage } from "./lib/serverSession";
import { useTema } from "./lib/tema";
import { engineStore, motorPedeAtencao, verificarMotor } from "./lib/engine";
import { iniciar as iniciarTerminais } from "./lib/terminals";
import StatusBar from "./components/StatusBar";
import DownloadsPanel from "./components/DownloadsPanel";
import GenerationPanel from "./components/GenerationPanel";
import Onboarding from "./components/Onboarding";
import SeletorDeMotor from "./components/SeletorDeMotor";
import NavConversations from "./components/NavConversations";
import UpdateBadge from "./components/UpdateBadge";
import { OwMark, OwWordmark } from "./components/OpenWeightsLogo";
import CommandPalette, { FolhaDeAtalhos } from "./components/CommandPalette";
import Icon from "./components/ui/Icon";
import { ConfirmHost } from "./components/ui/Dialog";
import { toast, ToastHost } from "./components/ui/Toast";
import Discover from "./screens/Discover";
import MyModels from "./screens/MyModels";
import Chat from "./screens/Chat";
import AgenticOw from "./screens/AgenticOw";
import OwCLI from "./screens/OwCLI";
import LocalServer from "./screens/LocalServer";
import Providers from "./screens/Providers";
import Studio from "./screens/Studio";
import Settings from "./screens/Settings";
import LogDrawer from "./components/LogDrawer";
import { iniciarLogs, painelDeLogs, usePainelDeLogs } from "./lib/logs";

const icons: Record<Screen, string> = {
  studio: "M9 3h6m-5 0v7L4 20h16l-6-10V3M8 15h8",
  discover: "M21 21l-4.35-4.35M17 10a7 7 0 11-14 0 7 7 0 0114 0z",
  models:
    "M20 7l-8-4-8 4m16 0l-8 4m8-4v10l-8 4m0-10L4 7m8 4v10M4 7v10l8 4",
  chat: "M8 12h8m-8-4h8m-9 12l-3 3V6a2 2 0 012-2h12a2 2 0 012 2v10a2 2 0 01-2 2H7z",
  agenticow: "M4 17l6-6-6-6m8 12h8",
  owcli: "M3 5h18v14H3zM7 10l3 2.5L7 15m5 0h5",
  server:
    "M5 12h14M5 12a2 2 0 01-2-2V6a2 2 0 012-2h14a2 2 0 012 2v4a2 2 0 01-2 2M5 12a2 2 0 00-2 2v4a2 2 0 002 2h14a2 2 0 002-2v-4a2 2 0 00-2-2m-2-5h.01M17 16h.01",
  providers:
    "M7 18a4 4 0 01-.44-7.976A6 6 0 0117.66 9.1 3.5 3.5 0 0117 18H7zm5-6v6m0-6l-2.5 2.5M12 12l2.5 2.5",
  settings:
    "M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065zM15 12a3 3 0 11-6 0 3 3 0 016 0z",
};

/** Ícone do próprio botão: um painel com a coluna lateral marcada. */
const ICONE_PAINEL =
  "M4 5a1 1 0 011-1h14a1 1 0 011 1v14a1 1 0 01-1 1H5a1 1 0 01-1-1V5zm5.5-1v16";

/** Onde a escolha de recolher a barra mora entre sessões. */
const CHAVE_BARRA = "ow.sidebar.collapsed";

/**
 * A barra lateral em grupos, pela função de cada tela. O grupo "Avançado"
 * some no modo Simples; Configurações fica sempre, sozinha no fim.
 */
const GRUPOS: { id: "start" | "agents" | "advanced"; telas: Screen[] }[] = [
  { id: "start", telas: ["chat", "discover", "models"] },
  { id: "agents", telas: ["agenticow", "owcli"] },
  { id: "advanced", telas: ["server", "providers", "studio"] },
];

export default function App() {
  const { t, i18n } = useTranslation();
  const [screen, setScreen] = useState<Screen>("discover");
  const modo = useModo();
  // A primeira tela: Descobrir para quem ainda não tem modelo, o Chat para
  // quem já tem — a menos que a pessoa já tenha ido a algum lugar.
  const navegou = useRef(false);
  const telaAtual = useRef(screen);
  telaAtual.current = screen;
  const ir = (s: Screen) => {
    navegou.current = true;
    setScreen(s);
  };
  // A barra recolhida devolve ~180 px ao palco — o que importa de verdade
  // com o harness embutido, que é uma aplicação inteira dentro do nosso
  // quadro. A escolha sobrevive ao fechar o app; um `localStorage` que falhe
  // (modo restrito) só significa começar aberto.
  const [recolhida, setRecolhida] = useState(() => {
    try {
      return localStorage.getItem(CHAVE_BARRA) === "1";
    } catch {
      return false;
    }
  });

  useEffect(() => onNavigate(ir), []);

  // A paleta de comandos e os atalhos de teclado.
  const tema = useTema();
  const logsAbertos = usePainelDeLogs();
  // Escuta desde o boot: o que a subida do servidor disser não se perde.
  useEffect(() => {
    void iniciarLogs();
  }, []);
  const [paleta, setPaleta] = useState(false);
  const [folha, setFolha] = useState(false);
  const comandos = useMemo(
    () =>
      montarComandos(t, {
        modo,
        idioma: i18n.language,
        tema,
        mostrarAtalhos: () => setFolha(true),
        aoFalhar: (e) => toast({ message: errorMessage(e), tone: "bad" }),
      }),
    [t, i18n.language, modo, tema],
  );
  useEffect(() => {
    // Na captura: chega antes do xterm, que consumiria a tecla.
    const tecla = (e: KeyboardEvent) => {
      const alvo = e.target instanceof Element ? e.target : null;
      const noTerminal = !!alvo?.closest(".xterm");
      const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
      const k = e.key.toLowerCase();
      // Dentro do terminal, Ctrl+K é do shell (apaga até o fim da linha):
      // a paleta abre com Ctrl+Shift+K. Fora, com qualquer um dos dois.
      if (mod && k === "k" && (e.shiftKey || !noTerminal)) {
        e.preventDefault();
        e.stopPropagation();
        setFolha(false);
        setPaleta(true);
        return;
      }
      // O resto do teclado é do programa no terminal — e, com um diálogo
      // aberto, de quem está nele.
      if (noTerminal || document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      if (mod && e.shiftKey && k === "l") {
        e.preventDefault();
        painelDeLogs.alternar();
        return;
      }
      if (mod && !e.shiftKey) {
        if (k === "n") {
          e.preventDefault();
          novaConversa();
        } else if (e.key === ",") {
          e.preventDefault();
          ir("settings");
        } else if (/^[1-9]$/.test(e.key)) {
          e.preventDefault();
          ir(TELAS_POR_NUMERO[Number(e.key) - 1]);
        }
        return;
      }
      const digitando = !!alvo?.closest('input, textarea, select, [contenteditable="true"]');
      if (e.key === "?" && !mod && !digitando) {
        e.preventDefault();
        setFolha(true);
      }
    };
    window.addEventListener("keydown", tecla, true);
    return () => window.removeEventListener("keydown", tecla, true);
  }, []);

  useEffect(() => {
    const escala = escalaGuardada();
    if (escala !== 1) void aplicarEscala(escala, false).catch(() => {});
    void decidirModoInicial();
    listLocalModels()
      .then((modelos) => {
        if (modelos.length > 0 && !navegou.current) setScreen("chat");
      })
      .catch(() => {});
  }, []);

  // "Modelo pronto → Conversar", de qualquer tela, quando um download que
  // esta sessão viu correr termina; com a janela sem foco, também um aviso
  // do sistema.
  useEffect(() => {
    void iniciarDownloads();
    return aoConcluirDownload((s) => {
      const nome = s.localName ?? s.artifactName;
      const message = t("discover.modelReady", { name: nome });
      toast({
        message,
        tone: "ok",
        action: { label: t("discover.chat"), run: () => navigate("chat", { chatModel: nome }) },
      });
      void notificarSemFoco("OpenWeights", message).catch(() => {});
    });
  }, [t]);

  // O mesmo para o Strata. Quem pediu "Baixar e conversar" e ainda está no
  // Descobrir vai direto ao chat; de outra tela, o aviso leva até lá.
  useEffect(
    () =>
      aoConcluirStrata(({ id, familia, modelo, falha }) => {
        if (falha) {
          // No Descobrir a falha já está escrita na tela; de outra, avisa.
          if (telaAtual.current !== "discover") toast({ message: falha, tone: "bad" });
          void notificarSemFoco("OpenWeights", falha).catch(() => {});
          return;
        }
        const message = t("strata.modelReady", { name: id ?? `${familia} ${modelo}` });
        void notificarSemFoco("OpenWeights", message).catch(() => {});
        if (id && telaAtual.current === "discover") {
          navigate("chat", { chatModel: `strata:${id}` });
          return;
        }
        toast({
          message,
          tone: "ok",
          action: id
            ? { label: t("discover.chat"), run: () => navigate("chat", { chatModel: `strata:${id}` }) }
            : { label: t("nav.models"), run: () => navigate("models") },
        });
      }),
    [t],
  );

  // Os terminais do OwCLI avisam mesmo com a tela fechada ("precisa de
  // você" vira aviso do sistema) — o store liga os avisos logo no começo.
  useEffect(() => {
    const id = window.setTimeout(() => void iniciarTerminais(), 1500);
    return () => window.clearTimeout(id);
  }, []);

  // O motor é verificado uma vez por sessão, um pouco depois da abertura —
  // o `--version` sobe o executável e carrega os backends do ggml, e isso
  // não pode disputar a partida do app. Quem ficou com uma build antiga no
  // disco (atualizou o OpenWeights, o llama.cpp continuou o de antes)
  // descobre pelo ponto no item de Ajustes, e não no meio de uma conversa.
  const motor = useSyncExternalStore(engineStore.subscribe, engineStore.get);
  useEffect(() => {
    const id = window.setTimeout(() => void verificarMotor(), 3000);
    return () => window.clearTimeout(id);
  }, []);
  const avisos: Partial<Record<Screen, boolean>> = {
    settings: motorPedeAtencao(motor),
  };

  useEffect(() => {
    try {
      localStorage.setItem(CHAVE_BARRA, recolhida ? "1" : "0");
    } catch {
      // sem armazenamento: a escolha vale só nesta sessão
    }
  }, [recolhida]);

  // No Simples o grupo Avançado some — menos a tela aberta agora, se alguém
  // chegou a ela por um botão: a barra continua dizendo onde a pessoa está.
  const grupos = GRUPOS.map((g) => ({
    ...g,
    telas:
      g.id === "advanced" && modo === "simples"
        ? g.telas.filter((s) => s === screen)
        : g.telas,
  })).filter((g) => g.telas.length > 0);

  const item = (s: Screen) => (
    <button
      key={s}
      onClick={() => ir(s)}
      aria-current={screen === s ? "page" : undefined}
      // Recolhida, o rótulo vira `title`: o ícone sozinho não diz
      // "Fontes" para quem chegou agora.
      title={recolhida ? t(`nav.${s}`) : undefined}
      aria-label={recolhida ? t(`nav.${s}`) : undefined}
      className={`flex items-center rounded-lg py-2 text-left text-sm transition-colors ${
        recolhida ? "justify-center px-0" : "gap-3 px-3"
      } ${
        screen === s
          ? "bg-panel2 text-ink"
          : "text-dim hover:bg-panel2/60 hover:text-ink"
      }`}
    >
      <span className="relative shrink-0">
        <svg
          className="h-4.5 w-4.5"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.8"
          strokeLinecap="round"
          strokeLinejoin="round"
          viewBox="0 0 24 24"
        >
          <path d={icons[s]} />
        </svg>
        {/* Recolhida, o ponto no ícone é o único aviso possível. */}
        {avisos[s] && recolhida && (
          <span className="absolute -right-0.5 -top-0.5 h-1.5 w-1.5 rounded-full bg-warn" />
        )}
      </span>
      {!recolhida && t(`nav.${s}`)}
      {avisos[s] && !recolhida && (
        <span
          className="ml-auto h-1.5 w-1.5 shrink-0 rounded-full bg-warn"
          title={t("settings.engine.navAlert")}
        />
      )}
    </button>
  );

  return (
    <div className="flex h-full flex-col">
      <div className="flex min-h-0 flex-1">
        <nav
          className={`flex shrink-0 flex-col border-r border-edge bg-panel transition-[width] ${
            recolhida ? "w-14" : "w-56"
          }`}
        >
          <div
            className={`flex items-center py-4 ${
              recolhida ? "justify-center px-0" : "gap-2 px-4"
            }`}
          >
            {recolhida ? (
              <OwMark className="h-6" />
            ) : (
              <OwWordmark className="text-[17px]" />
            )}
            <button
              type="button"
              onClick={() => setRecolhida((v) => !v)}
              title={t(recolhida ? "nav.expand" : "nav.collapse")}
              aria-label={t(recolhida ? "nav.expand" : "nav.collapse")}
              className={`rounded-lg p-1.5 text-dim transition-colors hover:bg-panel2 hover:text-ink ${
                recolhida ? "hidden" : "ml-auto"
              }`}
            >
              <svg
                className="h-4 w-4"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
                viewBox="0 0 24 24"
              >
                <path d={ICONE_PAINEL} />
              </svg>
            </button>
          </div>

          {/* O motor padrão, sempre à vista (some com a barra recolhida: não
              cabe em 56 px, e a escolha continua nas Configurações). */}
          {!recolhida && (
            <div className="px-3 pb-3">
              <SeletorDeMotor />
            </div>
          )}

          {/* Recolhida, o botão de reabrir vira o primeiro item da coluna:
              no cabeçalho ele disputaria os 56 px com a marca. */}
          {recolhida && (
            <button
              type="button"
              onClick={() => setRecolhida(false)}
              title={t("nav.expand")}
              aria-label={t("nav.expand")}
              className="mx-2 mb-1 flex items-center justify-center rounded-lg py-2 text-dim transition-colors hover:bg-panel2 hover:text-ink"
            >
              <svg
                className="h-4 w-4"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
                viewBox="0 0 24 24"
              >
                <path d={ICONE_PAINEL} />
              </svg>
            </button>
          )}

          <div className="flex shrink-0 flex-col gap-0.5 px-2">
            {grupos.map((g, i) => (
              <Fragment key={g.id}>
                {recolhida ? (
                  // Sem largura para o título, um traço separa os grupos.
                  i > 0 && <div className="mx-2 my-1.5 h-px bg-edge" />
                ) : (
                  <div
                    id={`nav-grupo-${g.id}`}
                    className={`px-3 pb-1 text-[10.5px] font-semibold tracking-wide text-dim uppercase ${
                      i > 0 ? "pt-3" : "pt-0.5"
                    }`}
                  >
                    {t(`nav.group.${g.id}`)}
                  </div>
                )}
                <div
                  role="group"
                  aria-labelledby={recolhida ? undefined : `nav-grupo-${g.id}`}
                  aria-label={recolhida ? t(`nav.group.${g.id}`) : undefined}
                  className="flex flex-col gap-0.5"
                >
                  {g.telas.map(item)}
                </div>
              </Fragment>
            ))}
            <div className={recolhida ? "mx-2 my-1.5 h-px bg-edge" : "h-2"} />
            {item("settings")}
            {/* O guia do site, fora do app: o ícone de saída avisa. */}
            <button
              type="button"
              onClick={() => void openUrl(enderecoDaAjuda(i18n.language))}
              title={recolhida ? t("nav.help") : undefined}
              aria-label={recolhida ? t("nav.help") : undefined}
              className={`flex items-center rounded-lg py-2 text-left text-sm text-dim transition-colors hover:bg-panel2/60 hover:text-ink ${
                recolhida ? "justify-center px-0" : "gap-3 px-3"
              }`}
            >
              <Icon name="help" className="h-4.5 w-4.5 shrink-0" />
              {!recolhida && (
                <>
                  {t("nav.help")}
                  <Icon name="external" className="ml-auto h-3.5 w-3.5 shrink-0 opacity-70" />
                </>
              )}
            </button>
          </div>

          {/* Conversas e versão só existem com largura para o texto: em 56 px
              a busca e os títulos não cabem, e meio título é pior que nenhum. */}
          {!recolhida && (
            <>
              <div className="mx-3 mt-3 h-px bg-edge" />
              <NavConversations />
              <UpdateBadge />
            </>
          )}
        </nav>

        {/* O palco não rola: quem rola é a tela.

            O Chat monta a própria altura (a lista de mensagens rola, o
            compositor fica parado no rodapé). Enquanto o `main` rolava, uma
            coluna alta — a trilha da execução, o explorador de arquivos —
            esticava o conteúdo e levava a interface inteira junto, compositor
            incluso: só a barra lateral ficava no lugar. As demais telas são
            documentos, e rolam por dentro do palco. */}
        <main className="min-w-0 flex-1 overflow-hidden">
          {screen === "chat" ? (
            <Chat />
          ) : screen === "agenticow" ? (
            /* O AgenticOw é uma moldura de altura fixa como o Chat: a webview
               dele ocupa a área de conteúdo, não empurra o palco. */
            <AgenticOw />
          ) : screen === "owcli" ? (
            /* Terminais: o xterm controla a própria altura e a própria
               rolagem; o palco não pode rolar por cima dele. */
            <OwCLI />
          ) : screen === "discover" ? (
            /* Duas colunas que rolam por conta própria: a lista de um lado, o
               detalhe do outro. Sob o scroll do palco, rolar o detalhe até o
               fim do README levaria a lista junto. */
            <Discover />
          ) : (
            <div className="h-full overflow-y-auto">
              {screen === "studio" && <Studio />}
              {screen === "models" && <MyModels />}
              {screen === "server" && <LocalServer />}
              {screen === "providers" && <Providers />}
              {screen === "settings" && <Settings />}
            </div>
          )}
        </main>
      </div>

      {logsAbertos && <LogDrawer />}
      <StatusBar />
      <GenerationPanel />
      <DownloadsPanel />
      <Onboarding />
      <CommandPalette aberta={paleta} aoFechar={() => setPaleta(false)} comandos={comandos} />
      <FolhaDeAtalhos aberta={folha} aoFechar={() => setFolha(false)} />
      <ToastHost />
      <ConfirmHost />
    </div>
  );
}
