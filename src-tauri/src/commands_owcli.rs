//! O OwCLI do lado do app: o gateway e o `openweights.json`.
//!
//! O OwCLI (fork do Codex CLI) pensa só com os modelos do app. Ele lê, na casa
//! dele (`OWCLI_HOME`, padrão `~/.owcli`), um `openweights.json` com o
//! endereço do gateway, o token e o catálogo; o gateway (`lr_owgw`) roteia
//! pelo prefixo do modelo e injeta a chave de cada fonte. As chaves nunca
//! saem do app. Contrato: `FORK.md` do fork, seção "O contrato com o app".
//!
//! Nada disso acontece para quem nunca usou o OwCLI: a casa e o gateway só
//! nascem depois da primeira sessão (setting `owcli.ativo`).

use std::path::{Path, PathBuf};

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::catalogo::{self, Fonte};
use crate::owcli_historico::SessaoPassada;
use crate::state::AppState;

/// Setting: o OwCLI já foi usado (liga o gateway e o arquivo no boot).
pub const SETTING_ATIVO: &str = "owcli.ativo";
/// Setting: o token do gateway (persistido: quem abriu o `owcli` no terminal
/// do sistema continua valendo depois de o app reiniciar).
const SETTING_TOKEN: &str = "owcli.token";
/// Setting: as conversas arquivadas à espera de serem apagadas (JSON com a
/// lista de ids). Sobrevive a fechar o app no meio do "Desfazer".
const SETTING_EXCLUSOES: &str = "owcli.exclusoesPendentes";

/// O prefixo de cada fonte no id do modelo (`local:…`).
fn prefixo(fonte: &Fonte) -> &'static str {
    match fonte.id {
        catalogo::LOCAL => "local",
        catalogo::OPENROUTER => "openrouter",
        catalogo::STRATA => "strata",
        _ => "ninerouter",
    }
}

/// A casa do OwCLI, a mesma regra do lançador do fork.
pub fn casa(app: &AppHandle) -> Option<PathBuf> {
    if let Some(v) = lr_proc::host_var("OWCLI_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(v));
    }
    app.path().home_dir().ok().map(|h| h.join(".owcli"))
}

pub fn ativo(state: &AppState) -> bool {
    state
        .store
        .get_setting(SETTING_ATIVO)
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

fn token(state: &AppState) -> Result<String, String> {
    if let Some(t) = state
        .store
        .get_setting(SETTING_TOKEN)
        .ok()
        .flatten()
        .filter(|t| !t.is_empty())
    {
        return Ok(t);
    }
    let novo = lr_owgw::novo_token()?;
    state
        .store
        .set_setting(SETTING_TOKEN, &novo)
        .map_err(|e| e.to_string())?;
    Ok(novo)
}

/// As rotas do gateway a partir das fontes do catálogo.
fn rotas(fontes: &[Fonte]) -> Vec<lr_owgw::Rota> {
    fontes
        .iter()
        .map(|f| lr_owgw::Rota {
            prefixo: prefixo(f).to_string(),
            base_url: f.base_url.clone(),
            chave: f.chave.clone(),
            modelos: f.modelos.iter().map(|m| m.id.clone()).collect(),
        })
        .collect()
}

/// O `openweights.json` (contrato v1 do fork).
pub fn conexao(base_url: &str, token: &str, fontes: &[Fonte]) -> Value {
    let modelos: Vec<Value> = fontes
        .iter()
        .flat_map(|f| {
            let p = prefixo(f);
            let local = f.id == catalogo::LOCAL;
            f.modelos.iter().map(move |m| {
                let nome = if local {
                    format!("{} (local)", m.id)
                } else {
                    m.id.clone()
                };
                json!({
                    "id": format!("{p}:{}", m.id),
                    "nome": nome,
                    "janela": m.janela,
                    "esforcos": m.esforcos,
                })
            })
        })
        .collect();
    json!({
        "versao": 1,
        "baseUrl": base_url,
        "token": token,
        "modelos": modelos,
        // O primeiro modelo local, se houver: o OwCLI pensa com a máquina.
        "modeloPadrao": modelos.first().and_then(|m| m["id"].as_str()),
    })
}

/// Um modelo que a tela oferece ao abrir o OwCLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeloDoOwcli {
    /// O id com o prefixo da fonte (`local:…`), o que vai no `-m`.
    pub id: String,
    /// O id que a fonte conhece.
    pub nome: String,
    /// O nome da fonte, para agrupar.
    pub fonte: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelosDoOwcli {
    pub modelos: Vec<ModeloDoOwcli>,
    /// Sem modelo nenhum, a tela mostra o que falta em cada fonte.
    pub fontes: catalogo::EstadoDasFontes,
}

fn modelos_do_owcli(fontes: &[Fonte]) -> Vec<ModeloDoOwcli> {
    fontes
        .iter()
        .flat_map(|f| {
            f.modelos.iter().map(|m| ModeloDoOwcli {
                id: format!("{}:{}", prefixo(f), m.id),
                nome: m.id.clone(),
                fonte: f.nome,
            })
        })
        .collect()
}

/// Um id de modelo que pode ir para o `-m` sem virar opção da linha de comando.
pub fn modelo_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.starts_with('-') && !id.chars().any(char::is_control)
}

/// Escreve de forma atômica e, no Unix, só para o dono (o token vale a chave
/// do OpenRouter de quem o tiver).
fn escrever_privado(caminho: &Path, conteudo: &[u8]) -> std::io::Result<()> {
    let dir = caminho.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".openweights.{}.tmp", std::process::id()));
    std::fs::write(&temp, conteudo)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&temp, caminho)
}

/// Garante o gateway no ar com as fontes de agora e reescreve o arquivo.
/// Não faz nada enquanto o OwCLI não foi usado.
pub async fn sincronizar(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !ativo(&state) {
        return;
    }
    if let Err(e) = sincronizar_ja(app, &state).await {
        log::warn!("OwCLI: não foi possível atualizar o gateway ou o openweights.json: {e}");
        crate::logs::registrar(
            crate::logs::GATEWAY,
            &format!("não foi possível atualizar o gateway ou o openweights.json: {e}"),
        );
    }
}

async fn sincronizar_ja(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let token = token(state)?;
    let fontes = catalogo::fontes(state).await;
    let config = lr_owgw::Configuracao {
        token: token.clone(),
        rotas: rotas(&fontes),
    };
    let base_url = {
        let mut guard = state.owcli_gateway.lock().await;
        match guard.as_ref() {
            Some(gw) => {
                gw.atualizar(config);
                gw.base_url()
            }
            None => {
                let gw = lr_owgw::Gateway::iniciar(lr_owgw::PORTA_PREFERIDA, config)
                    .await
                    .map_err(|e| format!("gateway: {e}"))?;
                let base = gw.base_url();
                crate::logs::registrar(
                    crate::logs::GATEWAY,
                    &format!("gateway do OwCLI ouvindo em {base}"),
                );
                *guard = Some(gw);
                base
            }
        }
    };
    let casa = casa(app).ok_or("sem pasta pessoal para a casa do OwCLI")?;
    let arquivo = casa.join("openweights.json");
    let json = serde_json::to_vec_pretty(&conexao(&base_url, &token, &fontes))
        .map_err(|e| e.to_string())?;
    escrever_privado(&arquivo, &json).map_err(|e| format!("{}: {e}", arquivo.display()))
}

/// Um build do fork em `OW_OWCLI_BIN` (desenvolvimento): o cargo o gera como
/// `codex`, e o lançador vira OwCLI porque a sessão define `OWCLI_HOME`.
fn binario_de_desenvolvimento() -> Option<PathBuf> {
    std::env::var_os("OW_OWCLI_BIN")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

/// O executável do OwCLI: o build de desenvolvimento, se houver; senão o
/// runtime pinado (`lr_owcli`), se estiver instalado e verificado.
pub fn binario(data_dir: &Path) -> Result<PathBuf, String> {
    if let Some(p) = binario_de_desenvolvimento() {
        return Ok(p);
    }
    lr_owcli::Layout::new(data_dir).executavel().ok_or_else(|| {
        "owcli-not-installed: o agente OwCLI ainda não está instalado neste app.".to_string()
    })
}

/// Liga o OwCLI (primeira sessão): daqui em diante o gateway sobe com o app.
pub async fn ativar(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !ativo(&state) {
        let _ = state.store.set_setting(SETTING_ATIVO, "1");
    }
    sincronizar(app).await;
}

/// O agente abre agora, sem instalar nada?
#[tauri::command]
pub fn owcli_disponivel(state: State<'_, AppState>) -> bool {
    binario(&state.data_dir).is_ok()
}

/// O runtime do agente, para a tela decidir entre abrir, oferecer a
/// instalação (com o tamanho) ou dizer que não há pacote para esta máquina.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwcliStatus {
    /// Há pacote do OwCLI para esta máquina (ou um build de desenvolvimento).
    pub supported: bool,
    /// O agente abre agora.
    pub installed: bool,
    /// `OW_OWCLI_BIN` em uso: o runtime pinado nem é consultado.
    pub dev: bool,
    pub installing: bool,
    /// Tamanho do pacote desta máquina, para a tela pedir consentimento.
    pub download_bytes: Option<u64>,
    /// Tag da release do runtime que este app fixa.
    pub tag: String,
    pub last_error: Option<String>,
}

fn status(state: &AppState) -> OwcliStatus {
    let dev = binario_de_desenvolvimento().is_some();
    let asset = lr_owcli::pins::asset_atual();
    OwcliStatus {
        supported: dev || asset.is_some(),
        installed: binario(&state.data_dir).is_ok(),
        dev,
        installing: state.owcli_instalando.load(Ordering::SeqCst),
        download_bytes: asset.map(|(_, a)| a.size),
        tag: lr_owcli::pins::pins().tag.clone(),
        last_error: state
            .owcli_erro
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
    }
}

#[tauri::command]
pub fn owcli_status(state: State<'_, AppState>) -> OwcliStatus {
    status(&state)
}

/// O evento da instalação do runtime.
pub const EVENTO_RUNTIME: &str = "owcli-runtime";

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EventoDoRuntime {
    /// `download`, `verifying`, `extracting`, `checking` ou `installed`.
    Phase {
        phase: &'static str,
    },
    Progress {
        received_bytes: u64,
        total_bytes: u64,
    },
    Failed {
        message: String,
    },
}

fn emitir(app: &AppHandle, ev: EventoDoRuntime) {
    let _ = app.emit(EVENTO_RUNTIME, &ev);
}

/// Baixa, verifica e instala o runtime pinado — só quando a pessoa pede (a
/// tela mostra o tamanho antes). Um pacote que não roda nesta máquina não
/// fica instalado.
#[tauri::command]
pub async fn owcli_instalar(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<OwcliStatus, String> {
    let _op = state.owcli_operacao.lock().await;
    if binario(&state.data_dir).is_ok() {
        return Ok(status(&state));
    }
    state.owcli_instalando.store(true, Ordering::SeqCst);
    *state.owcli_erro.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let resultado = instalar_e_conferir(&app, &state.data_dir).await;
    state.owcli_instalando.store(false, Ordering::SeqCst);
    match resultado {
        Ok(()) => {
            emitir(&app, EventoDoRuntime::Phase { phase: "installed" });
            podar_em_segundo_plano(&state.data_dir);
            Ok(status(&state))
        }
        Err(e) => {
            log::warn!("OwCLI: a instalação do runtime falhou: {e}");
            *state.owcli_erro.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.clone());
            emitir(&app, EventoDoRuntime::Failed { message: e.clone() });
            Err(e)
        }
    }
}

async fn instalar_e_conferir(app: &AppHandle, data_dir: &Path) -> Result<(), String> {
    let layout = lr_owcli::Layout::new(data_dir);
    let app_ev = app.clone();
    let on_event = move |ev: lr_owcli::EventoDeInstalacao| {
        use lr_owcli::EventoDeInstalacao as E;
        emitir(
            &app_ev,
            match ev {
                E::Progress {
                    received_bytes,
                    total_bytes,
                } => EventoDoRuntime::Progress {
                    received_bytes,
                    total_bytes,
                },
                E::Verifying => EventoDoRuntime::Phase { phase: "verifying" },
                E::Extracting => EventoDoRuntime::Phase {
                    phase: "extracting",
                },
                // O "instalado" da tela só sai depois da conferência abaixo.
                E::Installed => EventoDoRuntime::Phase { phase: "checking" },
            },
        );
    };
    emitir(app, EventoDoRuntime::Phase { phase: "download" });
    let exe = lr_owcli::install::instalar(&layout, &on_event)
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = conferir_executavel(&exe, &layout).await {
        let atual = layout.atual();
        let _ =
            tokio::task::spawn_blocking(move || lr_fetch::remove_dir_all_retrying(&atual)).await;
        return Err(format!("o OwCLI instalado não rodou nesta máquina: {e}"));
    }
    Ok(())
}

/// Executar o binário é o que separa "os arquivos estão lá" de "funciona":
/// `owcli --version` numa casa descartável (dentro da pasta do runtime, e não
/// no /tmp, onde o Codex não cria os atalhos do arg0).
async fn conferir_executavel(exe: &Path, layout: &lr_owcli::Layout) -> Result<(), String> {
    let casa = layout.raiz().join(".verificacao");
    std::fs::create_dir_all(&casa).map_err(|e| e.to_string())?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg("--version")
        .env("OWCLI_HOME", &casa)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    lr_proc::host_env(&mut cmd);
    lr_proc::no_window(&mut cmd);
    let saida = tokio::time::timeout(Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| "--version não respondeu em 30 s".to_string())?
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&casa);
    if saida.status.success() {
        log::info!(
            "OwCLI instalado: {}",
            String::from_utf8_lossy(&saida.stdout).trim()
        );
        Ok(())
    } else {
        Err(format!(
            "--version saiu com {}: {}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr).trim()
        ))
    }
}

/// Depois de instalar e no boot: o `owcli` do terminal do sistema (se ligado)
/// passa a apontar para a versão atual e só então as antigas saem — as que
/// ainda têm uma sessão rodando ficam. Este processo só abre sessões com o
/// executável do pin atual (ou o de desenvolvimento), nunca o de uma pasta
/// antiga.
pub fn podar_em_segundo_plano(data_dir: &Path) {
    let layout = lr_owcli::Layout::new(data_dir);
    tokio::task::spawn_blocking(move || {
        let n = lr_owcli::install::manter_versoes(&layout);
        if n > 0 {
            log::info!("OwCLI: {n} versão(ões) antiga(s) do runtime removida(s)");
        }
    });
}

/// O `owcli` no terminal do sistema, para a tela de Configurações.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwcliNoTerminal {
    /// Este sistema tem como pôr o comando no terminal (Linux, macOS, Windows).
    pub supported: bool,
    /// O runtime pinado está instalado: sem ele não há o que apontar.
    pub installed: bool,
    #[serde(flatten)]
    pub estado: lr_owcli::noterminal::Estado,
}

fn status_no_terminal(data_dir: &Path) -> OwcliNoTerminal {
    let layout = lr_owcli::Layout::new(data_dir);
    let exe = layout.executavel();
    OwcliNoTerminal {
        supported: cfg!(any(unix, windows)),
        installed: exe.is_some(),
        estado: lr_owcli::noterminal::estado(layout.raiz(), exe.as_deref()),
    }
}

#[tauri::command]
pub async fn owcli_terminal_status(state: State<'_, AppState>) -> Result<OwcliNoTerminal, String> {
    let dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || status_no_terminal(&dir))
        .await
        .map_err(|e| e.to_string())
}

/// Liga o `owcli` no terminal do sistema, apontando para o runtime instalado.
///
/// O comando do terminal só funciona com o gateway de pé e o `openweights.json`
/// na casa do OwCLI, e isso só nasce na primeira sessão: sem ligar aqui, quem
/// ativa o comando antes de abrir o agente no app teria um `owcli` que se
/// recusa a abrir enquanto o cartão diz "ativo".
#[tauri::command]
pub async fn owcli_terminal_ativar(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<OwcliNoTerminal, String> {
    let dir = state.data_dir.clone();
    let dir2 = dir.clone();
    tokio::task::spawn_blocking(move || {
        let layout = lr_owcli::Layout::new(&dir2);
        let exe = layout.executavel().ok_or_else(|| {
            "owcli-not-installed: instale o agente na tela OwCLI primeiro.".to_string()
        })?;
        lr_owcli::noterminal::ativar(layout.raiz(), &exe).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    ativar(&app).await;
    tokio::task::spawn_blocking(move || status_no_terminal(&dir))
        .await
        .map_err(|e| e.to_string())
}

/// Tira o `owcli` do terminal do sistema: só o que o app pôs.
#[tauri::command]
pub async fn owcli_terminal_desativar(
    state: State<'_, AppState>,
) -> Result<OwcliNoTerminal, String> {
    let dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || {
        let layout = lr_owcli::Layout::new(&dir);
        lr_owcli::noterminal::desativar(layout.raiz()).map_err(|e| e.to_string())?;
        Ok(status_no_terminal(&dir))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A tela liga o OwCLI ao abrir a primeira sessão dele.
#[tauri::command]
pub async fn owcli_ligar(app: AppHandle) -> Result<(), String> {
    ativar(&app).await;
    Ok(())
}

/// Os modelos com que o OwCLI pode abrir agora, e o estado de cada fonte.
#[tauri::command]
pub async fn owcli_modelos(app: AppHandle) -> Result<ModelosDoOwcli, String> {
    let state = app.state::<AppState>();
    Ok(ModelosDoOwcli {
        modelos: modelos_do_owcli(&catalogo::fontes(&state).await),
        fontes: catalogo::estado_das_fontes(&state),
    })
}

/// Uma aba do agente que saiu na abertura: se foi porque o OwCLI não
/// conseguiu abrir os bancos da casa, confere cada um e põe em quarentena só
/// o que está danificado (ver `owcli_casa`). `None` quando a saída da aba não
/// fala de banco — aí não há o que reparar, e a tela não reabre nada.
#[tauri::command]
pub async fn owcli_reparar(
    app: AppHandle,
    sessao: lr_pty::SessaoId,
) -> Result<Option<crate::owcli_casa::Reparo>, String> {
    let state = app.state::<AppState>();
    let Some(saida) = state.terminais.texto(sessao) else {
        return Ok(None);
    };
    if !crate::owcli_casa::falhou_no_banco(&saida) {
        return Ok(None);
    }
    let casa = casa(&app).ok_or("sem pasta pessoal")?;
    // Com a vez da abertura: nenhum OwCLI do app abre os bancos enquanto
    // eles são conferidos.
    let _vez = crate::owcli_casa::abertura().await;
    let reparo = tauri::async_runtime::spawn_blocking(move || crate::owcli_casa::reparar(&casa))
        .await
        .map_err(|e| e.to_string())?;
    log::info!("OwCLI: bancos conferidos depois de uma abertura que falhou: {reparo:?}");
    Ok(Some(reparo))
}

/// As conversas gravadas do OwCLI. Vazio quando ele não está instalado ou
/// nunca foi usado — não é erro para a tela.
#[tauri::command]
pub async fn owcli_historico(app: AppHandle) -> Result<Vec<SessaoPassada>, String> {
    let Ok(exe) = binario(&app.state::<AppState>().data_dir) else {
        return Ok(Vec::new());
    };
    let Some(casa) = casa(&app).filter(|c| c.join("sessions").is_dir()) else {
        return Ok(Vec::new());
    };
    crate::owcli_historico::listar(&exe, &casa).await
}

#[tauri::command]
pub async fn owcli_renomear(app: AppHandle, id: String, nome: String) -> Result<(), String> {
    if !crate::owcli_historico::id_valido(&id) || nome.trim().is_empty() {
        return Err("conversa ou nome inválido".to_string());
    }
    let exe = binario(&app.state::<AppState>().data_dir)?;
    let casa = casa(&app).ok_or("sem pasta pessoal para a casa do OwCLI")?;
    crate::owcli_historico::renomear(&exe, &casa, &id, &nome).await
}

// ------------------------------------------------ excluir com Desfazer ---
//
// Excluir é arquivar agora e apagar depois: `owcli_arquivar` tira a conversa
// da lista e a põe nas pendentes; `owcli_desarquivar` desfaz; `owcli_excluir`
// apaga de vez. O que ficar pendente (o app fechou antes do aviso sumir)
// `owcli_concluir_exclusoes_pendentes` termina no arranque. Só se apaga o que
// passou por aqui — nunca uma conversa arquivada por outro caminho.

/// As exclusões pendentes, lidas e regravadas uma de cada vez.
static PENDENTES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Os ids pendentes gravados no setting (o que não é id fica de fora).
fn pendentes_de(json: Option<&str>) -> Vec<String> {
    json.and_then(|j| serde_json::from_str::<Vec<String>>(j).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| crate::owcli_historico::id_valido(id))
        .collect()
}

fn pendentes(state: &AppState) -> Vec<String> {
    pendentes_de(
        state
            .store
            .get_setting(SETTING_EXCLUSOES)
            .ok()
            .flatten()
            .as_deref(),
    )
}

/// Põe (`true`) ou tira (`false`) `id` das pendentes.
fn marcar_pendente(store: &lr_store::Store, id: &str, pendente: bool) -> Result<(), String> {
    let _vez = PENDENTES.lock().unwrap_or_else(|e| e.into_inner());
    let mut lista = pendentes_de(
        store
            .get_setting(SETTING_EXCLUSOES)
            .ok()
            .flatten()
            .as_deref(),
    );
    lista.retain(|x| x != id);
    if pendente {
        lista.push(id.to_string());
    }
    let json = serde_json::to_string(&lista).map_err(|e| e.to_string())?;
    store
        .set_setting(SETTING_EXCLUSOES, &json)
        .map_err(|e| e.to_string())
}

/// O que se precisa para falar com o histórico: o executável e a casa.
fn historico(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let exe = binario(&app.state::<AppState>().data_dir)?;
    let casa = casa(app).ok_or("sem pasta pessoal para a casa do OwCLI")?;
    Ok((exe, casa))
}

fn conferir_id(id: &str) -> Result<(), String> {
    if crate::owcli_historico::id_valido(id) {
        Ok(())
    } else {
        Err("conversa inválida".to_string())
    }
}

const ERRO_ABA_ABERTA: &str =
    "owcli-aba-aberta: esta conversa está aberta numa aba; feche a aba antes de excluí-la.";
const ERRO_INEXISTENTE: &str = "owcli-conversa-inexistente: esta conversa não existe mais.";

/// Recusa mexer numa conversa que uma aba viva pode estar escrevendo.
fn recusar_se_aberta(
    app: &AppHandle,
    id: &str,
    origem: &crate::owcli_historico::Origem,
) -> Result<(), String> {
    let raiz = crate::commands_terminal::raiz_owcli(app)?;
    let state = app.state::<AppState>();
    if crate::commands_terminal::conversa_aberta(&state.terminais, &raiz, id, origem) {
        return Err(ERRO_ABA_ABERTA.to_string());
    }
    Ok(())
}

/// O erro do `thread/archive` em palavras da tela. A trava de escrita do
/// OwCLI barra a conversa que outro processo escreve — a aba que a pegou
/// pelo `/resume`, que o app não vê —, e a conversa já arquivada não tem o
/// que arquivar (dois pedidos seguidos).
fn erro_de_arquivar(e: String) -> String {
    if crate::owcli_historico::erro_de_aba_aberta(&e) {
        ERRO_ABA_ABERTA.to_string()
    } else if crate::owcli_historico::erro_de_inexistente(&e) {
        ERRO_INEXISTENTE.to_string()
    } else {
        e
    }
}

/// O primeiro tempo do excluir: tira a conversa da lista e a deixa pendente.
#[tauri::command]
pub async fn owcli_arquivar(app: AppHandle, id: String) -> Result<(), String> {
    conferir_id(&id)?;
    let (exe, casa) = historico(&app)?;
    let origem = crate::owcli_historico::origem(&exe, &casa, &id)
        .await?
        .ok_or(ERRO_INEXISTENTE)?;
    recusar_se_aberta(&app, &id, &origem)?;
    crate::owcli_historico::arquivar(&exe, &casa, &id)
        .await
        .map_err(erro_de_arquivar)?;
    marcar_pendente(&app.state::<AppState>().store, &id, true)
}

/// O "Desfazer": a conversa volta para a lista (e sai das pendentes).
/// `None` quando não havia arquivada com esse id (já voltou, ou foi apagada):
/// a tela recarrega a lista.
///
/// Sai das pendentes ANTES de pedir a volta: o Desfazer é a pessoa dizendo
/// "fica". Se o `app-server` falhar (tempo, arquivo preso), a conversa fica
/// arquivada — escondida, mas nunca apagada sozinha no próximo arranque.
#[tauri::command]
pub async fn owcli_desarquivar(
    app: AppHandle,
    id: String,
) -> Result<Option<SessaoPassada>, String> {
    let (exe, casa) = historico(&app)?;
    let store = app.state::<AppState>().store.clone();
    desarquivar_com(&exe, &casa, &store, &id).await
}

async fn desarquivar_com(
    exe: &Path,
    casa: &Path,
    store: &lr_store::Store,
    id: &str,
) -> Result<Option<SessaoPassada>, String> {
    conferir_id(id)?;
    marcar_pendente(store, id, false)?;
    match crate::owcli_historico::desarquivar(exe, casa, id).await {
        Ok(s) => Ok(s),
        Err(e) if crate::owcli_historico::erro_de_inexistente(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// O que `owcli_excluir` fez.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exclusao {
    pub id: String,
    /// A pasta em que a conversa rodou (`None` se ela já não existia).
    pub pasta: Option<String>,
    pub pasta_apagada: bool,
    /// A pasta avulsa ficou porque tem arquivos e `apagarPasta` era falso.
    pub pasta_com_arquivos: bool,
}

/// Quantos arquivos e quantos bytes há numa pasta.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoDaPasta {
    pub arquivos: u64,
    pub bytes: u64,
    /// É pasta avulsa do agente (a única que o app apaga).
    pub avulsa: bool,
}

/// Há um ponto de montagem em `pasta` ou dentro dela? No Linux o
/// `remove_dir_all` atravessa montagens (bind, sshfs, rclone): apagar a
/// pasta apagaria o que está montado nela, fora de `~/OwCLI`. No Windows o
/// volume montado numa pasta é um ponto de reparse, que nem `contar` nem o
/// `remove_dir_all` seguem.
#[cfg(target_os = "linux")]
fn tem_montagem(pasta: &Path) -> bool {
    let Ok(pasta) = std::fs::canonicalize(pasta) else {
        return true; // na dúvida, a pasta fica
    };
    match std::fs::read_to_string("/proc/self/mountinfo") {
        Ok(texto) => montagens_de(&texto).iter().any(|m| m.starts_with(&pasta)),
        Err(_) => true,
    }
}

#[cfg(not(target_os = "linux"))]
fn tem_montagem(_pasta: &Path) -> bool {
    false
}

/// Os pontos de montagem de um `/proc/self/mountinfo`: o 5º campo, com os
/// escapes em octal (`\040` é o espaço) desfeitos.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn montagens_de(mountinfo: &str) -> Vec<PathBuf> {
    mountinfo
        .lines()
        .filter_map(|l| l.split(' ').nth(4))
        .map(|campo| {
            let b = campo.as_bytes();
            let mut saida = Vec::with_capacity(b.len());
            let mut i = 0;
            while i < b.len() {
                let octal = b
                    .get(i + 1..i + 4)
                    .filter(|o| b[i] == b'\\' && o.iter().all(|c| (b'0'..=b'7').contains(c)));
                match octal {
                    Some(o) => {
                        saida.push((o[0] - b'0') * 64 + (o[1] - b'0') * 8 + (o[2] - b'0'));
                        i += 4;
                    }
                    None => {
                        saida.push(b[i]);
                        i += 1;
                    }
                }
            }
            PathBuf::from(String::from_utf8_lossy(&saida).into_owned())
        })
        .collect()
}

/// Conta os arquivos de `pasta`. Link (ou junção) conta como um arquivo e
/// não é seguido. Pastas vazias não contam: uma árvore só de pastas está
/// "vazia".
fn contar(pasta: &Path) -> (u64, u64) {
    let mut arquivos = 0u64;
    let mut bytes = 0u64;
    let mut pilha = vec![pasta.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        let Ok(entradas) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entradas.flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if m.is_dir() && !m.file_type().is_symlink() {
                pilha.push(e.path());
            } else {
                arquivos += 1;
                bytes += m.len();
            }
        }
    }
    (arquivos, bytes)
}

/// O que fazer com a pasta da conversa que acabou de ser apagada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DestinoDaPasta {
    Fica,
    /// Avulsa, sem uso e com arquivos, mas ninguém mandou apagar.
    FicaComArquivos,
    Apaga,
}

/// A regra da pasta, sem efeito nenhum: só a avulsa que nenhuma outra
/// conversa usa (`outras` é `None` quando a varredura não terminou: na
/// dúvida, fica); vazia vai sempre, com arquivos só com `apagar_pasta`.
fn destino_da_pasta(
    raiz: &Path,
    pasta: &Path,
    outras: Option<&[String]>,
    apagar_pasta: bool,
) -> DestinoDaPasta {
    let em_uso = match outras {
        None => true,
        Some(o) => o
            .iter()
            .any(|p| crate::commands_terminal::mesma_pasta(Path::new(p), pasta)),
    };
    if pasta.as_os_str().is_empty()
        || em_uso
        || !pasta.is_dir()
        || !crate::commands_terminal::eh_pasta_avulsa(raiz, pasta)
        || tem_montagem(pasta)
    {
        return DestinoDaPasta::Fica;
    }
    if !apagar_pasta && contar(pasta).0 > 0 {
        return DestinoDaPasta::FicaComArquivos;
    }
    DestinoDaPasta::Apaga
}

/// Onde e com quem a exclusão acontece: o que `excluir_com` precisa saber
/// da máquina, sem o `AppHandle` (o teste de integração monta um à mão).
struct Lugar<'a> {
    exe: &'a Path,
    casa: &'a Path,
    raiz: &'a Path,
    store: &'a lr_store::Store,
}

/// Apaga a conversa e, se a regra de [`destino_da_pasta`] deixar, a pasta.
/// Uma conversa que já não existia sai das pendentes sem erro. `recusar`
/// barra a conversa que uma aba viva pode estar escrevendo.
async fn excluir_com(
    lugar: &Lugar<'_>,
    id: &str,
    apagar_pasta: bool,
    recusar: impl Fn(&crate::owcli_historico::Origem) -> Result<(), String>,
) -> Result<Exclusao, String> {
    conferir_id(id)?;
    let mut r = Exclusao {
        id: id.to_string(),
        pasta: None,
        pasta_apagada: false,
        pasta_com_arquivos: false,
    };
    let Some(origem) = crate::owcli_historico::origem(lugar.exe, lugar.casa, id).await? else {
        marcar_pendente(lugar.store, id, false)?;
        return Ok(r);
    };
    recusar(&origem)?;
    let outras = match crate::owcli_historico::excluir(lugar.exe, lugar.casa, id).await {
        Ok(o) => o,
        // Sumiu entre a leitura e o delete: a pasta fica.
        Err(e) if crate::owcli_historico::erro_de_inexistente(&e) => None,
        Err(e) if crate::owcli_historico::erro_de_aba_aberta(&e) => {
            return Err(ERRO_ABA_ABERTA.to_string());
        }
        Err(e) => return Err(e),
    };
    marcar_pendente(lugar.store, id, false)?;
    r.pasta = Some(origem.pasta.clone());

    let raiz = lugar.raiz.to_path_buf();
    let pasta = PathBuf::from(&origem.pasta);
    let destino = tokio::task::spawn_blocking(move || {
        let d = destino_da_pasta(&raiz, &pasta, outras.as_deref(), apagar_pasta);
        if d == DestinoDaPasta::Apaga {
            lr_fetch::remove_dir_all_retrying(&pasta)
                .map_err(|e| format!("owcli-pasta-ficou: {e}"))?;
        }
        Ok::<_, String>(d)
    })
    .await
    .map_err(|e| e.to_string())??;
    r.pasta_apagada = destino == DestinoDaPasta::Apaga;
    r.pasta_com_arquivos = destino == DestinoDaPasta::FicaComArquivos;
    Ok(r)
}

async fn excluir_ja(app: &AppHandle, id: &str, apagar_pasta: bool) -> Result<Exclusao, String> {
    let (exe, casa) = historico(app)?;
    let raiz = crate::commands_terminal::raiz_owcli(app)?;
    let store = app.state::<AppState>().store.clone();
    let lugar = Lugar {
        exe: &exe,
        casa: &casa,
        raiz: &raiz,
        store: &store,
    };
    excluir_com(&lugar, id, apagar_pasta, |origem| {
        recusar_se_aberta(app, id, origem)
    })
    .await
}

/// O segundo tempo do excluir: apaga a conversa de vez (arquivada ou não).
#[tauri::command]
pub async fn owcli_excluir(
    app: AppHandle,
    id: String,
    apagar_pasta: bool,
) -> Result<Exclusao, String> {
    excluir_ja(&app, &id, apagar_pasta).await
}

/// O resumo de uma pasta. Só a avulsa é contada: é a única que o app apaga,
/// e percorrer a pasta pessoal (a das conversas de antes da 0.28.0) ou um
/// repositório com `node_modules` levaria minutos para nada. A mesma ordem
/// de [`destino_da_pasta`]: primeiro se a pasta pode ir, depois o que há nela.
fn resumo_da_pasta(raiz: &Path, pasta: &Path) -> ResumoDaPasta {
    if pasta.as_os_str().is_empty()
        || !pasta.is_dir()
        || !crate::commands_terminal::eh_pasta_avulsa(raiz, pasta)
        || tem_montagem(pasta)
    {
        return ResumoDaPasta::default();
    }
    let (arquivos, bytes) = contar(pasta);
    ResumoDaPasta {
        arquivos,
        bytes,
        avulsa: true,
    }
}

/// Quantos arquivos e bytes há na pasta avulsa, para a tela perguntar com
/// números. Qualquer outra pasta (ou uma que não existe) tem zero de tudo.
#[tauri::command]
pub async fn owcli_pasta_resumo(app: AppHandle, caminho: String) -> Result<ResumoDaPasta, String> {
    let raiz = crate::commands_terminal::raiz_owcli(&app)?;
    tokio::task::spawn_blocking(move || {
        if caminho.trim().is_empty() {
            return ResumoDaPasta::default();
        }
        resumo_da_pasta(&raiz, Path::new(&caminho))
    })
    .await
    .map_err(|e| e.to_string())
}

/// Das pendentes, as que se apagam (ainda arquivadas) e as que só saem da
/// lista: a pessoa a desarquivou (pelo `owcli` do terminal, ou um Desfazer
/// cuja resposta se perdeu) ou ela já não existe. Sem a lista inteira das
/// arquivadas, nenhuma se apaga e todas continuam pendentes.
fn separar_pendentes(
    lista: Vec<String>,
    arquivadas: Option<&std::collections::HashSet<String>>,
) -> (Vec<String>, Vec<String>) {
    match arquivadas {
        None => (Vec::new(), Vec::new()),
        Some(a) => lista.into_iter().partition(|id| a.contains(id)),
    }
}

/// No arranque: apaga o que ficou arquivado à espera (o app fechou antes de
/// o aviso de "Desfazer" sumir) — só o que AINDA está arquivado. Pastas com
/// arquivos ficam — ninguém foi perguntado. Devolve o que foi concluído; o
/// que falhou continua pendente. Antes, leva as pastas avulsas vazias que
/// ficaram de abas fechadas sem conversa.
#[tauri::command]
pub async fn owcli_concluir_exclusoes_pendentes(app: AppHandle) -> Result<Vec<Exclusao>, String> {
    crate::commands_terminal::limpar_avulsas_vazias(&app).await;
    let lista = pendentes(&app.state::<AppState>());
    let Ok((exe, casa)) = historico(&app) else {
        return Ok(Vec::new());
    };
    if lista.is_empty() {
        return Ok(Vec::new());
    }
    let arquivadas = match crate::owcli_historico::arquivadas(&exe, &casa).await {
        Ok(a) => a,
        Err(e) => {
            log::warn!("OwCLI: as exclusões pendentes ficam para depois: {e}");
            return Ok(Vec::new());
        }
    };
    if arquivadas.is_none() {
        log::warn!("OwCLI: arquivadas demais para conferir; as exclusões pendentes ficam");
    }
    let (apagar, soltar) = separar_pendentes(lista, arquivadas.as_ref());
    let store = app.state::<AppState>().store.clone();
    for id in soltar {
        if let Err(e) = marcar_pendente(&store, &id, false) {
            log::warn!("OwCLI: {id} não saiu das pendentes: {e}");
        }
    }
    let mut feitas = Vec::new();
    for id in apagar {
        match excluir_ja(&app, &id, false).await {
            Ok(r) => feitas.push(r),
            Err(e) => log::warn!("OwCLI: a exclusão pendente de {id} não terminou: {e}"),
        }
    }
    Ok(feitas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogo::ModeloDaFonte;

    fn fontes() -> Vec<Fonte> {
        vec![
            Fonte {
                id: catalogo::LOCAL,
                nome: "OpenWeights (local)",
                base_url: "http://127.0.0.1:11711/v1".into(),
                chave: None,
                modelos: vec![ModeloDaFonte {
                    id: "Qwen3-Coder-30B".into(),
                    janela: Some(65_536),
                    esforcos: vec![],
                    raciocinio: false,
                }],
            },
            Fonte {
                id: catalogo::OPENROUTER,
                nome: "OpenRouter",
                base_url: "https://openrouter.ai/api/v1".into(),
                chave: Some("sk-or-segredo".into()),
                modelos: vec![ModeloDaFonte {
                    id: "openai/gpt-oss-20b:free".into(),
                    janela: None,
                    esforcos: vec![],
                    raciocinio: false,
                }],
            },
        ]
    }

    #[test]
    fn o_arquivo_leva_o_token_do_gateway_e_nunca_a_chave_das_fontes() {
        let v = conexao("http://127.0.0.1:11740/owcli/v1", "tok", &fontes());
        let texto = v.to_string();
        assert!(!texto.contains("sk-or-segredo"));
        assert_eq!(v["token"], "tok");
        assert_eq!(v["versao"], 1);
        let ids: Vec<&str> = v["modelos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "local:Qwen3-Coder-30B",
                "openrouter:openai/gpt-oss-20b:free"
            ]
        );
        assert_eq!(v["modeloPadrao"], "local:Qwen3-Coder-30B");
        assert_eq!(v["modelos"][0]["janela"], 65_536);
    }

    #[test]
    fn a_tela_recebe_o_id_com_prefixo_e_o_nome_da_fonte() {
        let m = modelos_do_owcli(&fontes());
        assert_eq!(m[0].id, "local:Qwen3-Coder-30B");
        assert_eq!(m[0].nome, "Qwen3-Coder-30B");
        assert_eq!(m[0].fonte, "OpenWeights (local)");
        assert_eq!(m[1].id, "openrouter:openai/gpt-oss-20b:free");
        assert_eq!(m[1].fonte, "OpenRouter");
    }

    #[test]
    fn so_modelo_de_verdade_vai_para_o_dash_m() {
        assert!(modelo_valido("openrouter:openai/gpt-oss-20b:free"));
        assert!(!modelo_valido("--sandbox"));
        assert!(!modelo_valido(""));
        assert!(!modelo_valido("a\nb"));
    }

    #[test]
    fn as_rotas_do_gateway_levam_a_chave_de_cada_fonte() {
        let r = rotas(&fontes());
        assert_eq!(r[0].prefixo, "local");
        assert_eq!(r[0].chave, None);
        assert_eq!(r[1].prefixo, "openrouter");
        assert_eq!(r[1].chave.as_deref(), Some("sk-or-segredo"));
        assert_eq!(r[1].modelos, ["openai/gpt-oss-20b:free"]);
    }

    #[cfg(unix)]
    #[test]
    fn o_arquivo_nasce_so_para_o_dono() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("owcli-teste-{}", std::process::id()));
        let arquivo = dir.join("openweights.json");
        escrever_privado(&arquivo, b"{}").unwrap();
        let modo = std::fs::metadata(&arquivo).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo, 0o600);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A regra da pasta e as pendentes, sem o `app-server`.
#[cfg(test)]
mod testes_do_excluir {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Self {
            let mut b = [0u8; 4];
            getrandom::fill(&mut b).unwrap();
            let p = std::env::temp_dir().join(format!(
                "ow-excluir-{nome}-{}-{:02x}{:02x}{:02x}{:02x}",
                std::process::id(),
                b[0],
                b[1],
                b[2],
                b[3]
            ));
            std::fs::create_dir_all(&p).unwrap();
            Temp(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn as_pendentes_entram_saem_e_ignoram_lixo() {
        let s = lr_store::Store::open_in_memory().unwrap();
        marcar_pendente(&s, "019a-1", true).unwrap();
        marcar_pendente(&s, "019a-2", true).unwrap();
        marcar_pendente(&s, "019a-1", true).unwrap();
        let lido = pendentes_de(s.get_setting(SETTING_EXCLUSOES).unwrap().as_deref());
        assert_eq!(lido, ["019a-2", "019a-1"], "sem repetir");
        marcar_pendente(&s, "019a-2", false).unwrap();
        let lido = pendentes_de(s.get_setting(SETTING_EXCLUSOES).unwrap().as_deref());
        assert_eq!(lido, ["019a-1"]);
        assert!(pendentes_de(Some("não é json")).is_empty());
        assert_eq!(pendentes_de(Some(r#"["--sandbox","ok-1"]"#)), ["ok-1"]);
        assert!(pendentes_de(None).is_empty());
    }

    #[test]
    fn so_a_pasta_avulsa_sem_uso_vai_embora() {
        let t = Temp::nova("destino");
        let raiz = t.0.join("OwCLI");
        let vazia = raiz.join("20250103-120000-aaaa");
        let cheia = raiz.join("20250103-120000-bbbb");
        let projeto = raiz.join("projetos").join("site");
        for p in [&vazia, &cheia, &projeto] {
            std::fs::create_dir_all(p).unwrap();
        }
        // Só pastas dentro conta como vazia.
        std::fs::create_dir_all(vazia.join("a").join("b")).unwrap();
        std::fs::write(cheia.join("main.rs"), b"fn main() {}").unwrap();

        let nenhuma: &[String] = &[];
        assert_eq!(
            destino_da_pasta(&raiz, &vazia, Some(nenhuma), false),
            DestinoDaPasta::Apaga
        );
        assert_eq!(
            destino_da_pasta(&raiz, &cheia, Some(nenhuma), false),
            DestinoDaPasta::FicaComArquivos
        );
        assert_eq!(
            destino_da_pasta(&raiz, &cheia, Some(nenhuma), true),
            DestinoDaPasta::Apaga
        );
        // Outra conversa (arquivada inclusive) na mesma pasta: fica.
        let outra = [vazia.to_string_lossy().into_owned()];
        assert_eq!(
            destino_da_pasta(&raiz, &vazia, Some(&outra), true),
            DestinoDaPasta::Fica
        );
        // Varredura incompleta: fica.
        assert_eq!(
            destino_da_pasta(&raiz, &vazia, None, true),
            DestinoDaPasta::Fica
        );
        // Pasta de projeto, pasta qualquer, pasta que não existe: fica.
        assert_eq!(
            destino_da_pasta(&raiz, &projeto, Some(nenhuma), true),
            DestinoDaPasta::Fica
        );
        assert_eq!(
            destino_da_pasta(&raiz, &t.0, Some(nenhuma), true),
            DestinoDaPasta::Fica
        );
        assert_eq!(
            destino_da_pasta(
                &raiz,
                &raiz.join("20250103-120000-cccc"),
                Some(nenhuma),
                true
            ),
            DestinoDaPasta::Fica
        );
        assert_eq!(
            destino_da_pasta(&raiz, Path::new(""), Some(nenhuma), true),
            DestinoDaPasta::Fica
        );
    }

    #[test]
    fn o_resumo_so_conta_a_pasta_avulsa() {
        let t = Temp::nova("resumo");
        let raiz = t.0.join("OwCLI");
        let avulsa = raiz.join("20250103-120000-aaaa");
        let projeto = raiz.join("projetos").join("site");
        let pessoal = t.0.join("pessoal");
        for p in [&avulsa, &projeto, &pessoal] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(avulsa.join("a.txt"), b"123").unwrap();
        std::fs::write(projeto.join("index.html"), b"<p>oi</p>").unwrap();
        std::fs::write(pessoal.join("grande.bin"), vec![0u8; 4096]).unwrap();
        assert_eq!(
            resumo_da_pasta(&raiz, &avulsa),
            ResumoDaPasta {
                arquivos: 1,
                bytes: 3,
                avulsa: true
            }
        );
        // As outras nem são percorridas: zero de tudo.
        for outra in [&projeto, &pessoal, &raiz.join("20250103-120000-bbbb")] {
            assert_eq!(resumo_da_pasta(&raiz, outra), ResumoDaPasta::default());
        }
    }

    /// O Desfazer que falha (aqui, o OwCLI nem sobe) não deixa a conversa
    /// pendente: o próximo arranque não a apaga.
    #[tokio::test]
    async fn o_desfazer_que_falha_ja_tirou_a_conversa_das_pendentes() {
        let t = Temp::nova("desfazer");
        let s = lr_store::Store::open_in_memory().unwrap();
        marcar_pendente(&s, "019a-1", true).unwrap();
        marcar_pendente(&s, "019a-2", true).unwrap();
        let exe = t.0.join("nao-existe").join("owcli.exe");
        assert!(desarquivar_com(&exe, &t.0, &s, "019a-1").await.is_err());
        let lido = pendentes_de(s.get_setting(SETTING_EXCLUSOES).unwrap().as_deref());
        assert_eq!(lido, ["019a-2"]);
    }

    #[test]
    fn so_a_pendente_ainda_arquivada_se_apaga() {
        let lista = || vec!["a-1".to_string(), "b-2".to_string(), "c-3".to_string()];
        let arquivadas: std::collections::HashSet<String> =
            ["a-1".to_string(), "c-3".to_string(), "z-9".to_string()].into();
        let (apagar, soltar) = separar_pendentes(lista(), Some(&arquivadas));
        assert_eq!(apagar, ["a-1", "c-3"]);
        assert_eq!(soltar, ["b-2"], "desarquivada (ou sumida): só sai da lista");
        // Sem saber quais estão arquivadas, nada se apaga nem sai.
        let (apagar, soltar) = separar_pendentes(lista(), None);
        assert!(apagar.is_empty() && soltar.is_empty());
    }

    #[test]
    fn os_pontos_de_montagem_do_mountinfo() {
        let texto = "22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
            36 22 0:45 / /home/ana/OwCLI/20250103-120000-aaaa/drive rw - fuse.rclone gdrive: rw\n\
            37 22 8:2 /home/ana/Documentos /home/ana/com\\040espa\\303\\247o rw - ext4 /dev/sda2 rw\n";
        assert_eq!(
            montagens_de(texto),
            [
                PathBuf::from("/"),
                PathBuf::from("/home/ana/OwCLI/20250103-120000-aaaa/drive"),
                PathBuf::from("/home/ana/com espaço"),
            ]
        );
    }

    #[test]
    fn contar_nao_segue_link() {
        let t = Temp::nova("contar");
        std::fs::create_dir_all(t.0.join("a").join("b")).unwrap();
        std::fs::write(t.0.join("a").join("x.txt"), b"12345").unwrap();
        std::fs::write(t.0.join("a").join("b").join("y.txt"), b"123").unwrap();
        assert_eq!(contar(&t.0), (2, 8));
        let fora = Temp::nova("contar-fora");
        std::fs::write(fora.0.join("grande.bin"), vec![0u8; 4096]).unwrap();
        #[cfg(unix)]
        let link = std::os::unix::fs::symlink(&fora.0, t.0.join("link"));
        #[cfg(windows)]
        let link = std::os::windows::fs::symlink_dir(&fora.0, t.0.join("link"));
        if link.is_ok() {
            let (arquivos, bytes) = contar(&t.0);
            assert_eq!(arquivos, 3, "o link conta como um");
            assert!(bytes < 4096, "e o que ele aponta não entra");
        }
    }

    // ------------------------------------------- contra o OwCLI de verdade --

    /// Uma conversa gravada como o OwCLI grava (`session_meta` + a primeira
    /// mensagem), na fonte do app.
    fn rollout(casa: &Path, n: u64, cwd: &Path, mensagem: &str) -> String {
        let id = format!("01934f3a-0000-7000-8000-{n:012x}");
        let dia = casa.join("sessions").join("2025").join("01").join("03");
        std::fs::create_dir_all(&dia).unwrap();
        let meta = serde_json::json!({
            "timestamp": "2025-01-03T12:00:00.000Z",
            "type": "session_meta",
            "payload": {
                "session_id": id, "id": id, "forked_from_id": null,
                "timestamp": "2025-01-03T12:00:00.000Z",
                "cwd": cwd, "originator": "openweights-teste", "cli_version": "0.0.0",
                "source": "cli", "model_provider": "openweights", "history_mode": "legacy",
                "git": null
            }
        });
        let msg = serde_json::json!({
            "timestamp": "2025-01-03T12:00:00.000Z",
            "type": "event_msg",
            "payload": { "type": "user_message", "message": mensagem, "kind": "plain" }
        });
        std::fs::write(
            dia.join(format!("rollout-2025-01-03T12-00-00-{id}.jsonl")),
            format!("{meta}\n{msg}\n"),
        )
        .unwrap();
        id
    }

    /// Roda listar, arquivar, desarquivar e excluir contra um `owcli` real,
    /// numa casa temporária com conversas de mentira. Precisa do binário:
    ///
    /// `OW_TESTE_OWCLI_BIN=…/owcli.exe cargo test -p openweights -- --ignored historico_de_verdade`
    #[tokio::test]
    #[ignore = "precisa de OW_TESTE_OWCLI_BIN apontando para um owcli instalado"]
    async fn historico_de_verdade() {
        let exe = PathBuf::from(
            std::env::var_os("OW_TESTE_OWCLI_BIN").expect("defina OW_TESTE_OWCLI_BIN"),
        );
        assert!(exe.is_file(), "{}", exe.display());
        let t = Temp::nova("real");
        let casa = t.0.join("casa");
        let raiz = t.0.join("OwCLI");
        let a1 = raiz.join("20250103-120000-0001");
        let a2 = raiz.join("20250103-120000-0002");
        let a3 = raiz.join("20250103-120000-0003");
        let a4 = raiz.join("20250103-120000-0004");
        let projeto = raiz.join("projetos").join("site");
        let muitas = t.0.join("muitas");
        for p in [&a1, &a2, &a3, &a4, &projeto, &muitas] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(a3.join("notas.md"), b"# importante").unwrap();
        std::fs::write(a4.join("lixo.txt"), b"x").unwrap();
        std::fs::write(projeto.join("index.html"), b"<p>oi</p>").unwrap();

        let c1 = rollout(&casa, 1, &a1, "avulsa vazia");
        let c2 = rollout(&casa, 2, &a2, "divide a pasta");
        let c3 = rollout(&casa, 3, &a2, "divide a pasta também");
        let c4 = rollout(&casa, 4, &projeto, "do projeto");
        let c5 = rollout(&casa, 5, &a3, "avulsa com arquivo");
        let c6 = rollout(&casa, 6, &a4, "avulsa com arquivo, apagar");
        // Mais de uma página (o app-server devolve 100 por vez).
        for n in 100..205 {
            rollout(&casa, n, &muitas, &format!("conversa {n}"));
        }
        let store = lr_store::Store::open_in_memory().unwrap();
        let lugar = Lugar {
            exe: &exe,
            casa: &casa,
            raiz: &raiz,
            store: &store,
        };
        let livre = |_: &crate::owcli_historico::Origem| Ok(());
        let listar = || crate::owcli_historico::listar(&exe, &casa);
        let ids = |l: &[SessaoPassada]| l.iter().map(|s| s.id.clone()).collect::<Vec<_>>();

        // Listar segue o cursor até o teto.
        let lista = listar().await.unwrap();
        assert_eq!(lista.len(), 111, "6 + 105 conversas, em duas páginas");
        assert!(lista.iter().all(|s| !s.arquivada));
        let s4 = lista.iter().find(|s| s.id == c4).unwrap();
        assert_eq!(Path::new(&s4.pasta), projeto.as_path());

        // Arquivar tira da lista; desarquivar devolve; de novo não há o que
        // desfazer.
        crate::owcli_historico::arquivar(&exe, &casa, &c1)
            .await
            .unwrap();
        marcar_pendente(&store, &c1, true).unwrap();
        assert!(!ids(&listar().await.unwrap()).contains(&c1));
        let de_volta = crate::owcli_historico::desarquivar(&exe, &casa, &c1)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(de_volta.id, c1);
        assert!(ids(&listar().await.unwrap()).contains(&c1));
        let erro = crate::owcli_historico::desarquivar(&exe, &casa, &c1)
            .await
            .unwrap_err();
        assert!(crate::owcli_historico::erro_de_inexistente(&erro), "{erro}");

        // A origem vem também da arquivada, e a lista das arquivadas a traz.
        crate::owcli_historico::arquivar(&exe, &casa, &c1)
            .await
            .unwrap();
        let arquivadas = crate::owcli_historico::arquivadas(&exe, &casa)
            .await
            .unwrap()
            .unwrap();
        assert!(arquivadas.contains(&c1) && !arquivadas.contains(&c2));
        // Arquivar de novo: o erro do OwCLI vira o código da tela.
        let erro = crate::owcli_historico::arquivar(&exe, &casa, &c1)
            .await
            .map_err(erro_de_arquivar)
            .unwrap_err();
        assert!(erro.starts_with("owcli-conversa-inexistente"), "{erro}");
        let o = crate::owcli_historico::origem(&exe, &casa, &c1)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(Path::new(&o.pasta), a1.as_path());
        assert!(o.criada_em > 0);

        // Excluir a arquivada: a conversa e a pasta avulsa vazia vão embora,
        // e ela sai das pendentes.
        let r = excluir_com(&lugar, &c1, false, livre).await.unwrap();
        assert!(r.pasta_apagada, "{r:?}");
        assert!(!a1.exists());
        assert!(pendentes_de(store.get_setting(SETTING_EXCLUSOES).unwrap().as_deref()).is_empty());
        assert!(
            crate::owcli_historico::origem(&exe, &casa, &c1)
                .await
                .unwrap()
                .is_none()
        );

        // Duas conversas na mesma pasta, uma arquivada à espera: a primeira
        // excluída não leva a pasta; a última leva.
        crate::owcli_historico::arquivar(&exe, &casa, &c3)
            .await
            .unwrap();
        let r = excluir_com(&lugar, &c2, true, livre).await.unwrap();
        assert!(!r.pasta_apagada && a2.is_dir(), "{r:?}");
        let r = excluir_com(&lugar, &c3, true, livre).await.unwrap();
        assert!(r.pasta_apagada && !a2.exists(), "{r:?}");

        // Uma aba aberta barra a exclusão, e a conversa fica.
        let erro = excluir_com(&lugar, &c4, false, |_| {
            Err("owcli-aba-aberta: feche a aba".to_string())
        })
        .await
        .unwrap_err();
        assert!(erro.starts_with("owcli-aba-aberta"), "{erro}");
        assert!(ids(&listar().await.unwrap()).contains(&c4));
        // A pasta de projeto fica, mesmo sem nenhuma conversa nela.
        let r = excluir_com(&lugar, &c4, true, livre).await.unwrap();
        assert!(
            !r.pasta_apagada && projeto.join("index.html").is_file(),
            "{r:?}"
        );

        // Avulsa com arquivos: sem ordem, fica e avisa; com ordem, vai.
        let r = excluir_com(&lugar, &c5, false, livre).await.unwrap();
        assert!(r.pasta_com_arquivos && !r.pasta_apagada, "{r:?}");
        assert!(a3.join("notas.md").is_file());
        let r = excluir_com(&lugar, &c6, true, livre).await.unwrap();
        assert!(r.pasta_apagada && !a4.exists(), "{r:?}");

        // Uma conversa que não existe: nada a fazer, sem erro.
        let r = excluir_com(&lugar, "01934f3a-0000-7000-8000-0000000fffff", true, livre)
            .await
            .unwrap();
        assert_eq!(r.pasta, None);

        let restantes = ids(&listar().await.unwrap());
        for c in [&c1, &c2, &c3, &c4, &c5, &c6] {
            assert!(!restantes.contains(c), "{c} devia ter saído");
        }
        assert_eq!(restantes.len(), 105);
        assert!(muitas.is_dir(), "a pasta das outras conversas fica");
    }
}
