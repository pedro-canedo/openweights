//! O Strata como motor do app: preparar (programa e motor da placa), baixar
//! modelos, servir, trocar de motor e atualizar.
//!
//! A pessoa nunca vê "Control", "pack" nem "run config": ela escolhe um modelo
//! e conversa. O resto acontece aqui, em três etapas que o app encadeia
//! sozinho — preparar o Strata (uma vez), baixar o modelo (o job do próprio
//! Strata) e servir (`strata serve`, filho do Job do app).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use lr_providers::{ProviderId, ResolvedEndpoint};
use lr_strata::control::{self, Control, Evento, Verificacao};
use lr_strata::mcp::{self, Andamento, Catalogo, Pedido, Status, Strata};
use lr_strata::servir::{Estado, Servidor};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

fn err_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Progresso de preparar ou atualizar o Strata (programa e motor).
pub const EVENTO_PREPARO: &str = "strata://preparo";
/// Andamento do download de um modelo.
pub const EVENTO_DOWNLOAD: &str = "strata://download";
/// O servidor mudou de estado (carregando, pronto, falhou, parado).
pub const EVENTO_SERVIDOR: &str = "strata://servidor";

/// A porta que o instalador grava no run config. O app sobe o servidor
/// numa porta livre na hora; esta só precisa não ser a 8080 de um Strata que
/// a pessoa rode por fora.
const PORTA_DO_INSTALADOR: u16 = 18555;
/// Porta preferida do servidor (cai numa livre se estiver ocupada).
const PORTA_PREFERIDA: u16 = 11780;
/// Quanto esperar o modelo carregar. O Strata avisa "um ou dois minutos";
/// um modelo de 100 GB lido de um HD lento passa disso.
const PRAZO_DE_CARGA: Duration = Duration::from_secs(20 * 60);

// ----------------------------------------------------------------- estado ---

/// O que a tela precisa para se desenhar, sem ir à rede nem ao Python.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrataEstado {
    /// O Strata tem versão para este sistema (Windows/Linux x64, Linux ARM,
    /// Mac com Apple Silicon).
    pub suportado: bool,
    pub plataforma: Option<&'static str>,
    /// O programa (Control) está instalado.
    pub instalado: bool,
    pub versao: Option<String>,
    /// O motor da placa está instalado.
    pub motor: bool,
    pub baixando: bool,
    pub servidor: Option<ServidorView>,
    pub auto_update: bool,
    /// Pasta dos modelos do Strata (para a tela de Configurações).
    pub pasta_de_dados: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServidorView {
    pub modelo: String,
    /// Base OpenAI-compatível, com `/v1`.
    pub url: String,
    pub porta: u16,
    /// A chave do servidor, para ligar outro programa a ele. Fica estável
    /// entre subidas (ver `StrataConfig::api_key`).
    pub chave: String,
    pub estado: Estado,
}

fn layout(state: &AppState) -> &lr_strata::Layout {
    &state.strata_layout
}

fn control_instalado(state: &AppState) -> Option<Control> {
    control::encontrar(layout(state))
}

fn control_ou_erro(state: &AppState) -> CmdResult<Control> {
    control_instalado(state).ok_or_else(|| "O Strata ainda não foi preparado.".to_string())
}

/// Há algum motor instalado em `components/engine`?
fn motor_instalado(state: &AppState) -> bool {
    std::fs::read_dir(layout(state).componentes().join("engine"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().is_dir())
}

fn api<'a>(state: &'a AppState, control: &'a Control) -> Strata<'a> {
    Strata {
        layout: layout(state),
        control,
        porta_do_modelo: PORTA_DO_INSTALADOR,
    }
}

async fn servidor_view(state: &AppState) -> Option<ServidorView> {
    let mut guard = state.strata.lock().await;
    let s = guard.as_mut()?;
    let estado = s.estado().await;
    Some(ServidorView {
        modelo: s.modelo().to_string(),
        url: s.url(),
        porta: s.porta(),
        chave: s.chave().to_string(),
        estado,
    })
}

/// Há uma placa que o Strata usa? Os motores dele são CUDA, HIP, SYCL e
/// Metal: nada de CPU nem de Vulkan.
///
/// Sem placa nenhuma detectada a resposta é "sim": a detecção pode falhar, e
/// errar para o sim custa um erro explicado ao baixar o motor; errar para o
/// não esconderia o Strata de quem pode usá-lo. Integrada só a da AMD (o
/// Strix Halo é uma APU) e a da Apple.
fn placa_serve(gpus: &[lr_types::GpuInfo]) -> bool {
    use lr_types::GpuVendor::*;
    gpus.is_empty()
        || gpus.iter().any(|g| match g.vendor {
            Nvidia | Apple | Amd => true,
            Intel => !g.is_integrated,
            Other => false,
        })
}

#[tauri::command]
pub async fn strata_estado(state: State<'_, AppState>) -> CmdResult<StrataEstado> {
    let control = control_instalado(&state);
    let cfg = crate::commands_providers::load_config(&state);
    Ok(StrataEstado {
        suportado: lr_strata::feed::plataforma().is_some() && placa_serve(&state.profile.gpus),
        plataforma: lr_strata::feed::plataforma(),
        instalado: control.is_some(),
        versao: control.map(|c| c.versao),
        motor: motor_instalado(&state),
        baixando: state.strata_baixando.load(Ordering::SeqCst),
        servidor: servidor_view(&state).await,
        auto_update: cfg.strata.auto_update,
        pasta_de_dados: layout(&state).dados().to_string_lossy().into_owned(),
    })
}

// ---------------------------------------------------------------- preparo ---

fn emissor(app: &AppHandle) -> impl Fn(Evento) + Send + Sync + 'static {
    let app = app.clone();
    move |ev: Evento| {
        if let Evento::Fase { mensagem, .. } = &ev {
            crate::logs::registrar(crate::logs::STRATA, mensagem);
        }
        let _ = app.emit(EVENTO_PREPARO, &ev);
    }
}

/// Deixa o Strata pronto para baixar e servir: o programa (do feed
/// assinado) e o motor da placa (`strata update --want-engine`). Já pronto,
/// não faz nada.
async fn preparar(app: &AppHandle, state: &AppState) -> CmdResult<Control> {
    let _op = state.strata_operacao.lock().await;
    let emitir = emissor(app);
    let control = match control_instalado(state) {
        Some(c) => c,
        None => control::instalar(layout(state), &emitir)
            .await
            .map_err(err_str)?,
    };
    if !motor_instalado(state) {
        let v = control::verificar(layout(state), &control)
            .await
            .map_err(err_str)?;
        if !v.tem_motor() {
            return Err(format!(
                "O Strata não tem motor para esta placa: {}",
                v.motivo().unwrap_or_default()
            ));
        }
        control::atualizar(layout(state), &control, true, &emitir)
            .await
            .map_err(err_str)?;
    }
    Ok(control)
}

#[tauri::command]
pub async fn strata_preparar(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<StrataEstado> {
    preparar(&app, &state).await?;
    strata_estado(state).await
}

/// O que mudaria numa atualização (programa e motor), sem instalar nada.
#[tauri::command]
pub async fn strata_verificar_atualizacao(state: State<'_, AppState>) -> CmdResult<Verificacao> {
    let control = control_ou_erro(&state)?;
    control::verificar(layout(&state), &control)
        .await
        .map_err(err_str)
}

/// Atualiza programa e motor. Um modelo no ar é parado antes (o motor novo
/// só vale na próxima subida) e volta depois.
#[tauri::command]
pub async fn strata_atualizar(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<StrataEstado> {
    let control = control_ou_erro(&state)?;
    let voltar = parar(&app, &state).await;
    {
        let _op = state.strata_operacao.lock().await;
        control::atualizar(layout(&state), &control, false, &emissor(&app))
            .await
            .map_err(err_str)?;
    }
    if let Some(modelo) = voltar {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app2.state::<AppState>();
            if let Err(e) = servir(&app2, &state, &modelo).await {
                log::warn!("Strata: o modelo não voltou depois da atualização: {e}");
            }
        });
    }
    strata_estado(state).await
}

/// Atualização sozinha, no boot, quando a pessoa deixou ligada. Silenciosa:
/// sem modelo no ar e sem download, para não trocar nada debaixo de alguém.
pub fn atualizar_no_boot(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Deixa o app abrir primeiro.
        tokio::time::sleep(Duration::from_secs(90)).await;
        let state = app.state::<AppState>();
        if !crate::commands_providers::load_config(&state)
            .strata
            .auto_update
        {
            return;
        }
        let Some(control) = control_instalado(&state) else {
            return;
        };
        if state.strata.lock().await.is_some() || state.strata_baixando.load(Ordering::SeqCst) {
            return;
        }
        let Ok(v) = control::verificar(layout(&state), &control).await else {
            return;
        };
        if v.a_baixar() == 0 {
            return;
        }
        let _op = state.strata_operacao.lock().await;
        match control::atualizar(layout(&state), &control, false, &emissor(&app)).await {
            Ok(_) => log::info!("Strata atualizado"),
            Err(e) => log::warn!("Strata: atualização automática falhou: {e}"),
        }
    });
}

// --------------------------------------------------------------- catálogo ---

#[tauri::command]
pub async fn strata_catalogo(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Catalogo> {
    // O catálogo vem do próprio Strata, com o veredito para esta máquina:
    // preparar é o preço de mostrá-lo (o programa tem ~60 MB).
    let control = preparar_so_o_programa(&app, &state).await?;
    api(&state, &control).catalogo().await
}

/// O programa sem o motor: o bastante para catálogo, plano e status.
async fn preparar_so_o_programa(app: &AppHandle, state: &AppState) -> CmdResult<Control> {
    if let Some(c) = control_instalado(state) {
        return Ok(c);
    }
    let _op = state.strata_operacao.lock().await;
    if let Some(c) = control_instalado(state) {
        return Ok(c);
    }
    control::instalar(layout(state), &emissor(app))
        .await
        .map_err(err_str)
}

/// Os modelos instalados, na hora (sem o Python): o seletor do chat e a
/// lista de modelos.
#[tauri::command]
pub async fn strata_instalados(
    state: State<'_, AppState>,
) -> CmdResult<Vec<lr_strata::modelos::ModeloInstalado>> {
    Ok(lr_strata::modelos::instalados(layout(&state)))
}

#[tauri::command]
pub async fn strata_status(state: State<'_, AppState>) -> CmdResult<Status> {
    let control = control_ou_erro(&state)?;
    api(&state, &control).status().await
}

#[tauri::command]
pub async fn strata_plano(
    app: AppHandle,
    state: State<'_, AppState>,
    pedido: Pedido,
) -> CmdResult<serde_json::Value> {
    let control = preparar_so_o_programa(&app, &state).await?;
    lr_strata::ambiente::criar_pastas(layout(&state)).map_err(err_str)?;
    api(&state, &control).plano(&pedido).await
}

// --------------------------------------------------------------- download ---

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadView {
    #[serde(flatten)]
    pub andamento: Andamento,
    pub percentual: f64,
}

/// Baixa e prepara um modelo. Prepara o Strata antes, se preciso — é o
/// "Baixar e conversar" de um clique só.
#[tauri::command]
pub async fn strata_baixar(
    app: AppHandle,
    state: State<'_, AppState>,
    pedido: Pedido,
) -> CmdResult<serde_json::Value> {
    let control = preparar(&app, &state).await?;
    lr_strata::ambiente::criar_pastas(layout(&state)).map_err(err_str)?;
    let r = api(&state, &control).instalar(&pedido).await?;
    state.strata_baixando.store(true, Ordering::SeqCst);
    preparar_partes_no_comeco(&app);
    acompanhar_download(&app);
    Ok(r)
}

/// Os `.part` esparsos precisam existir antes da etapa do download (ver
/// `lr_strata::esparso`): o job lista os arquivos logo ao começar, e o
/// download vem depois do motor e dos pacotes. Olha de perto no começo.
fn preparar_partes_no_comeco(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..70 {
            let layout = layout(&app.state::<AppState>()).clone();
            let _ =
                tokio::task::spawn_blocking(move || lr_strata::esparso::preparar_partes(&layout))
                    .await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    });
}

/// Lê o andamento a cada 2 s e o empurra para a tela, até o job acabar.
fn acompanhar_download(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Some(control) = control_instalado(&state) else {
            return;
        };
        let mut falhas = 0;
        let mut com_fim = false;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let l = layout(&state).clone();
            let marcados =
                tokio::task::spawn_blocking(move || lr_strata::esparso::preparar_partes(&l))
                    .await
                    .unwrap_or(0);
            if marcados > 0 {
                log::info!("Strata: {marcados} arquivo(s) do download marcados como esparsos");
            }
            match api(&state, &control).andamento().await {
                Ok(Some(a)) => {
                    falhas = 0;
                    let fim = !a.running;
                    let percentual = a.percentual();
                    let _ = app.emit(
                        EVENTO_DOWNLOAD,
                        &DownloadView {
                            andamento: a,
                            percentual,
                        },
                    );
                    if fim {
                        com_fim = true;
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    falhas += 1;
                    if falhas >= 5 {
                        log::warn!("Strata: andamento do download ilegível: {e}");
                        break;
                    }
                }
            }
        }
        if !com_fim {
            // O job sumiu ou ficou ilegível: sem isto a barra ficaria
            // "baixando" para sempre. `null` é "parou sem dizer como".
            let _ = app.emit(EVENTO_DOWNLOAD, Option::<DownloadView>::None);
        }
        state.strata_baixando.store(false, Ordering::SeqCst);
        // Modelo novo: os agentes e as listas precisam saber.
        crate::catalogo::agendar(&app);
    });
}

#[tauri::command]
pub async fn strata_andamento(state: State<'_, AppState>) -> CmdResult<Option<DownloadView>> {
    let Some(control) = control_instalado(&state) else {
        return Ok(None);
    };
    Ok(api(&state, &control)
        .andamento()
        .await?
        .map(|a| DownloadView {
            percentual: a.percentual(),
            andamento: a,
        }))
}

#[tauri::command]
pub async fn strata_cancelar(state: State<'_, AppState>) -> CmdResult<()> {
    let control = control_ou_erro(&state)?;
    api(&state, &control).cancelar().await?;
    state.strata_baixando.store(false, Ordering::SeqCst);
    Ok(())
}

/// No fechamento do app: o job do download roda fora do Job do app.
pub fn cancelar_download_blocking(state: &AppState) {
    let Some(control) = control_instalado(state) else {
        return;
    };
    if let Err(e) = mcp::chamar_blocking(
        layout(state),
        &control,
        "strata_install",
        serde_json::json!({"cancel": true}),
        Duration::from_secs(8),
    ) {
        log::warn!("Strata: não deu para parar o download ao fechar: {e}");
    }
}

/// Retoma o acompanhamento de um download que o app deixou em andamento (o
/// app fechou no meio e o job foi cancelado: não há o que retomar sozinho;
/// mas um job vivo, aberto por outra janela, continua sendo mostrado).
pub fn retomar_acompanhamento(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Some(control) = control_instalado(&state) else {
            return;
        };
        if let Ok(Some(a)) = api(&state, &control).andamento().await
            && a.running
        {
            state.strata_baixando.store(true, Ordering::SeqCst);
            acompanhar_download(&app);
        }
    });
}

#[tauri::command]
pub async fn strata_examinar(
    app: AppHandle,
    state: State<'_, AppState>,
    caminho: String,
) -> CmdResult<serde_json::Value> {
    let control = preparar_so_o_programa(&app, &state).await?;
    api(&state, &control).examinar(&caminho).await
}

#[tauri::command]
pub async fn strata_remover(
    app: AppHandle,
    state: State<'_, AppState>,
    modelo: String,
    confirmar: bool,
) -> CmdResult<serde_json::Value> {
    let control = control_ou_erro(&state)?;
    if confirmar {
        let no_ar = state
            .strata
            .lock()
            .await
            .as_ref()
            .is_some_and(|s| s.modelo() == modelo);
        if no_ar {
            parar(&app, &state).await;
        }
    }
    let r = api(&state, &control).remover(&modelo, confirmar).await?;
    if confirmar {
        crate::catalogo::agendar(&app);
    }
    Ok(r)
}

// ----------------------------------------------------------------- servir ---

/// Tira o llama.cpp da placa: o Strata reparte o modelo entre VRAM, RAM e
/// disco contando com a placa inteira.
async fn liberar_a_placa(app: &AppHandle, state: &AppState) {
    let local_no_ar = state.server.lock().await.is_some();
    if local_no_ar {
        log::info!("Strata: parando o servidor do llama.cpp para usar a placa");
        if let Err(e) = crate::commands::stop_engine(app, state).await {
            log::warn!("Strata: o servidor local não parou: {e}");
        }
    }
}

/// O inverso: o llama.cpp vai subir, o Strata sai da placa. Devolve o modelo
/// que estava no ar.
pub async fn liberar_para_o_llama(app: &AppHandle, state: &AppState) -> Option<String> {
    if state.strata.lock().await.is_none() {
        return None;
    }
    log::info!("Strata: parando para o servidor do llama.cpp usar a placa");
    parar(app, state).await
}

/// Para o Strata (se no ar) e devolve o modelo que estava servindo.
async fn parar(app: &AppHandle, state: &AppState) -> Option<String> {
    let modelo = {
        let mut guard = state.strata.lock().await;
        let mut s = guard.take()?;
        let modelo = s.modelo().to_string();
        *state
            .strata_ultimo_log
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = s.log();
        tokio::task::spawn_blocking(move || s.parar_blocking())
            .await
            .ok();
        modelo
    };
    state.strata_pid.store(0, Ordering::SeqCst);
    crate::gpu_lease::release("strata");
    let _ = app.emit(EVENTO_SERVIDOR, Option::<ServidorView>::None);
    crate::catalogo::agendar(app);
    Some(modelo)
}

#[tauri::command]
pub async fn strata_parar(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    parar(&app, &state).await;
    Ok(())
}

/// Garante `modelo` no ar e espera ele carregar.
async fn servir(app: &AppHandle, state: &AppState, modelo: &str) -> CmdResult<ServidorView> {
    let control = control_ou_erro(state)?;
    // Já no ar com este modelo: só espera ficar pronto.
    let outro = {
        let guard = state.strata.lock().await;
        guard.as_ref().map(|s| s.modelo() != modelo)
    };
    match outro {
        Some(false) => {}
        Some(true) => {
            parar(app, state).await;
        }
        None => {}
    }
    if outro != Some(false) {
        let _op = state.strata_operacao.lock().await;
        // Outra chamada pode ter subido este modelo enquanto esperávamos.
        let ja_no_ar = state
            .strata
            .lock()
            .await
            .as_ref()
            .is_some_and(|s| s.modelo() == modelo);
        if !ja_no_ar {
            subir(app, state, &control, modelo).await?;
        }
    }
    esperar_pronto(app, state).await
}

async fn subir(
    app: &AppHandle,
    state: &AppState,
    control: &Control,
    modelo: &str,
) -> CmdResult<()> {
    {
        // O run config direto do disco: o `strata_status` sonda o hardware
        // e custaria segundos a cada troca de modelo. Arquivo faltando, o
        // próprio `serve` diz qual — e a mensagem dele chega à tela.
        let Some(m) = lr_strata::modelos::instalados(layout(state))
            .into_iter()
            .find(|m| m.id == modelo)
        else {
            return Err(format!("O modelo {modelo} não está instalado no Strata."));
        };
        let run_config = m.run_config;
        liberar_a_placa(app, state).await;
        crate::gpu_lease::acquire("strata")?;
        let porta = lr_proc::free_port(PORTA_PREFERIDA);
        let mut cfg = crate::commands_providers::load_config(state);
        let mut mudou = false;
        if cfg.strata.api_key.is_empty() {
            cfg.strata.api_key = lr_strata::servir::gerar_chave();
            mudou = true;
        }
        let espelho: lr_strata::servir::Espelho =
            Arc::new(|l: &str| crate::logs::registrar(crate::logs::STRATA, l));
        let s = Servidor::iniciar(
            layout(state),
            control,
            modelo,
            &run_config,
            porta,
            cfg.strata.api_key.clone(),
            Some(espelho),
        )
        .map_err(|e| {
            crate::gpu_lease::release("strata");
            format!("O Strata não abriu: {e}")
        })?;
        if let Some(pid) = s.pid() {
            state.strata_pid.store(pid, Ordering::SeqCst);
        }
        *state.strata.lock().await = Some(s);
        if cfg.strata.last_model != modelo {
            cfg.strata.last_model = modelo.to_string();
            mudou = true;
        }
        if mudou {
            let _ = state
                .store
                .set_setting(crate::commands_providers::SETTING, &cfg.to_json());
        }
    }
    Ok(())
}

/// Espera o modelo no ar ficar pronto. Fora dos locks: status e parar
/// seguem respondendo durante a carga.
async fn esperar_pronto(app: &AppHandle, state: &AppState) -> CmdResult<ServidorView> {
    let inicio = std::time::Instant::now();
    loop {
        let Some(view) = servidor_view(state).await else {
            return Err("O Strata parou antes de carregar o modelo.".to_string());
        };
        let _ = app.emit(EVENTO_SERVIDOR, Some(&view));
        match &view.estado {
            Estado::Pronto => {
                crate::catalogo::agendar(app);
                return Ok(view);
            }
            Estado::Falhou { motivo } => {
                let motivo = motivo.clone();
                parar(app, state).await;
                return Err(format!("O Strata não carregou o modelo: {motivo}"));
            }
            Estado::Carregando { .. } => {}
        }
        if inicio.elapsed() > PRAZO_DE_CARGA {
            parar(app, state).await;
            return Err("O Strata não carregou o modelo em 20 minutos.".to_string());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

#[tauri::command]
pub async fn strata_servir(
    app: AppHandle,
    state: State<'_, AppState>,
    modelo: String,
) -> CmdResult<ServidorView> {
    servir(&app, &state, &modelo).await
}

#[tauri::command]
pub async fn strata_log(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    if let Some(s) = state.strata.lock().await.as_ref() {
        return Ok(s.log());
    }
    Ok(state
        .strata_ultimo_log
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone())
}

/// O endereço de um modelo do Strata para o chat: só quando ESTE modelo
/// está no ar e pronto. Senão a tela sobe ([`strata_servir`]) e mostra a
/// carga.
pub async fn endpoint(state: &AppState, modelo: &str) -> Result<ResolvedEndpoint, String> {
    let mut guard = state.strata.lock().await;
    let Some(s) = guard.as_mut() else {
        return Err(lr_providers::EndpointError::StrataDown.to_string());
    };
    if s.modelo() != modelo || !matches!(s.estado().await, Estado::Pronto) {
        return Err(lr_providers::EndpointError::StrataDown.to_string());
    }
    Ok(ResolvedEndpoint {
        provider: ProviderId::Strata,
        base_url: format!("http://127.0.0.1:{}", s.porta()),
        api_key: Some(s.chave().to_string()),
        headers: Vec::new(),
    })
}

/// O modelo do Strata no ar, para os agentes.
#[derive(Debug, Clone)]
pub struct NoAr {
    /// Base OpenAI-compatível, com `/v1`.
    pub url: String,
    pub chave: String,
    pub modelo: String,
    pub janela: Option<u32>,
}

/// A fonte dos agentes: o modelo no ar, pronto.
pub async fn fonte(state: &AppState) -> Option<NoAr> {
    let mut guard = state.strata.lock().await;
    let s = guard.as_mut()?;
    if !matches!(s.estado().await, Estado::Pronto) {
        return None;
    }
    let st = s.status().await;
    let janela = st
        .as_ref()
        .and_then(|v| v["context"]["native"].as_u64())
        .and_then(|n| u32::try_from(n).ok());
    Some(NoAr {
        url: s.url(),
        chave: s.chave().to_string(),
        modelo: s.modelo().to_string(),
        janela,
    })
}

// ------------------------------------------------------------ desinstalar ---

/// Apaga o programa e os motores. Com `modelos`, também os modelos baixados.
#[tauri::command]
pub async fn strata_desinstalar(
    app: AppHandle,
    state: State<'_, AppState>,
    modelos: bool,
) -> CmdResult<()> {
    parar(&app, &state).await;
    if state.strata_baixando.load(Ordering::SeqCst) {
        let _ = strata_cancelar(state.clone()).await;
    }
    let _op = state.strata_operacao.lock().await;
    let raiz = layout(&state).raiz().to_path_buf();
    let dados = layout(&state).dados().to_path_buf();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        if raiz.exists() {
            lr_fetch::remove_dir_all_retrying(&raiz)?;
        }
        if modelos && dados.exists() {
            lr_fetch::remove_dir_all_retrying(&dados)?;
        }
        Ok(())
    })
    .await
    .map_err(err_str)?
    .map_err(err_str)?;
    crate::catalogo::agendar(&app);
    Ok(())
}

#[tauri::command]
pub async fn strata_auto_update(state: State<'_, AppState>, ligado: bool) -> CmdResult<()> {
    let mut cfg = crate::commands_providers::load_config(&state);
    cfg.strata.auto_update = ligado;
    state
        .store
        .set_setting(crate::commands_providers::SETTING, &cfg.to_json())
        .map_err(err_str)
}

#[cfg(test)]
mod tests {
    use super::placa_serve;
    use lr_types::{GpuInfo, GpuVendor};

    fn gpu(vendor: GpuVendor, is_integrated: bool) -> GpuInfo {
        GpuInfo {
            name: String::new(),
            vendor,
            vram_total_bytes: 0,
            is_integrated,
            driver_version: None,
            cuda_compute: None,
            bandwidth_bytes_s: None,
        }
    }

    #[test]
    fn a_placa_decide_se_o_strata_aparece() {
        assert!(placa_serve(&[gpu(GpuVendor::Nvidia, false)]));
        assert!(placa_serve(&[gpu(GpuVendor::Amd, true)]));
        assert!(placa_serve(&[gpu(GpuVendor::Intel, false)]));
        assert!(placa_serve(&[
            gpu(GpuVendor::Intel, true),
            gpu(GpuVendor::Nvidia, false)
        ]));
        assert!(!placa_serve(&[gpu(GpuVendor::Intel, true)]));
        assert!(!placa_serve(&[gpu(GpuVendor::Other, false)]));
        // Detecção vazia não esconde o Strata.
        assert!(placa_serve(&[]));
    }

    #[test]
    fn a_marca_de_nao_varrer_e_a_mesma_nos_dois_crates() {
        assert_eq!(
            lr_strata::layout::MARCA_NAO_VARRER,
            lr_models::MARCA_NAO_VARRER
        );
    }
}
