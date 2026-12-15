//! Comandos Tauri expostos ao frontend. Glue fina: a lógica mora nos crates.

use crate::state::AppState;
use lr_advisor as advisor;
use lr_models::{DownloadRequest, DownloadStatus, ModelSummary, SortBy};
use lr_types::HardwareProfile;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncBufReadExt;

type CmdResult<T> = Result<T, String>;

fn err_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Instante atual em milissegundos desde a época — o carimbo `measured_at`
/// das medições de desempenho usa esta régua.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ------------------------------------------------------------ hardware ---

#[tauri::command]
pub fn hardware_profile(state: State<'_, AppState>) -> HardwareProfile {
    state.profile.clone()
}

#[tauri::command]
pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub data_dir: String,
    pub models_dir: String,
}

#[tauri::command]
pub fn app_paths(state: State<'_, AppState>) -> AppPaths {
    AppPaths {
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        models_dir: state.models_dir.to_string_lossy().into_owned(),
    }
}

// ------------------------------------------------------------- runtime ---

#[tauri::command]
pub fn runtime_status(state: State<'_, AppState>) -> lr_runtime::RuntimeState {
    let variant = lr_runtime::select_variant(&state.profile);
    state.runtime_mgr.state(variant)
}

/// Baixa/instala o runtime ideal (com fallback CUDA→Vulkan→CPU), emitindo
/// eventos `runtime` com o progresso.
#[tauri::command]
pub async fn runtime_ensure(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<lr_runtime::RuntimeState> {
    state
        .runtime_mgr
        .ensure_best(&state.profile, move |ev| {
            let _ = app.emit("runtime", &ev);
        })
        .await
        .map_err(err_str)
}

/// O motor da PrismML (modelos Bonsai 2): instalado ou não, a variante, e
/// quanto a instalação baixa. Com `model`, responde para O ARQUIVO dele — um
/// `PQ2_0` pede o CUDA 12.8 no Linux mesmo com o Vulkan instalado.
#[tauri::command]
pub async fn runtime_prism_status(
    state: State<'_, AppState>,
    model: Option<String>,
) -> CmdResult<lr_runtime::prism::PrismStatus> {
    // Com modelo, lê o disco (a biblioteca e a tabela de tensores do GGUF):
    // fora da thread principal, que num comando síncrono é a do webview — e
    // a biblioteca pergunta uma vez por cartão Bonsai.
    let mgr = state.runtime_mgr.clone();
    let profile = state.profile.clone();
    let models_dir = state.models_dir.clone();
    tokio::task::spawn_blocking(move || {
        let pq2 = model
            .as_deref()
            .map(|m| m.trim_end_matches(VISION_SUFFIX))
            .and_then(|nome| caminho_na_biblioteca(&models_dir, nome))
            .is_some_and(|p| tem_pq2(&lr_models::read_local_meta(&p)));
        mgr.prism_status(&profile, pq2)
    })
    .await
    .map_err(err_str)
}

/// Baixa/instala o motor da PrismML, emitindo eventos `runtime-prism` com o
/// progresso — canal separado do `runtime` para o card do motor oficial não
/// confundir uma instalação com a outra.
#[tauri::command]
pub async fn runtime_prism_ensure(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<lr_runtime::RuntimeState> {
    use lr_runtime::{RuntimeError, RuntimeEvent};
    if !lr_runtime::prism::supported(&state.profile) {
        return Err("prism-runtime-incompatible".into());
    }
    // O `Failed` da primeira tentativa fica retido: se ela for refeita, a
    // tela não pisca um erro que já está sendo resolvido.
    let emitir = |reter_falha: bool| {
        let app = app.clone();
        move |ev: RuntimeEvent| {
            if !(reter_falha && matches!(ev, RuntimeEvent::Failed { .. })) {
                let _ = app.emit("runtime-prism", &ev);
            }
        }
    };
    // A melhor variante que a máquina aguenta, com reserva no Linux (CUDA
    // 12.8 → Vulkan → CPU); no Windows e no macOS, a de sempre.
    let r = match state
        .runtime_mgr
        .ensure_prism_best(&state.profile, emitir(true))
        .await
    {
        // A placa não respondeu à prova do CUDA — e o suspeito mais provável
        // é o próprio app: o chat pede o motor ANTES de trocar de modelo, com
        // o anterior ainda na VRAM. Com o motor parado (só se nada estiver
        // sendo atendido nem medido), a prova se refaz em segundos, sem
        // baixar de novo — os bytes conferidos ficaram guardados. O servidor
        // volta em seguida, já no executável novo se o CUDA chegou: clientes
        // da API contam com ele.
        Err(RuntimeError::GpuUnavailable(motivo))
            if motor_de_pe(&state).await
                && !crate::commands_tuning::medindo()
                && crate::comparison::assert_idle(&state).await.is_ok() =>
        {
            log::info!("prova do CUDA sem a placa livre ({motivo}); parando o motor e refazendo");
            stop_engine(&app, &state).await?;
            let r = state
                .runtime_mgr
                .ensure_prism_best(&state.profile, emitir(false))
                .await;
            if let Err(e) = start_engine(&app, &state).await {
                log::warn!("o motor não voltou depois da prova do CUDA: {e}");
            }
            r
        }
        Err(e) => {
            emitir(false)(RuntimeEvent::Failed {
                message: mensagem_da_instalacao(&e),
            });
            Err(e)
        }
        ok => ok,
    };
    r.map_err(|e| mensagem_da_instalacao(&e))
}

/// O que a tela recebe de uma instalação do motor da PrismML que não deu
/// certo. O cancelamento vira um código, que ela trata como "parou".
fn mensagem_da_instalacao(e: &lr_runtime::RuntimeError) -> String {
    match e {
        lr_runtime::RuntimeError::Cancelled => lr_runtime::prism::CANCELLED.to_string(),
        e => e.to_string(),
    }
}

/// Há um `llama-server` do app de pé.
async fn motor_de_pe(state: &AppState) -> bool {
    state
        .server
        .lock()
        .await
        .as_ref()
        .is_some_and(|s| s.is_spawned())
}

/// Desiste da instalação do motor da PrismML em curso — a disparada pelo
/// download de um Bonsai inclusive. O que já foi baixado sai com a sessão.
#[tauri::command]
pub fn runtime_prism_cancel(state: State<'_, AppState>) {
    state.runtime_mgr.cancel_prism_install();
}

/// Esquece que a versão CUDA do motor da PrismML reprovou nesta máquina; a
/// tela chama a instalação logo em seguida, que a tenta de novo.
#[tauri::command]
pub fn runtime_prism_retry_cuda(state: State<'_, AppState>) {
    state.runtime_mgr.forget_cuda128_failure();
}

/// Verificação funcional do motor: o que está no disco, se ele executa e se
/// é a build que esta versão do app espera.
///
/// Roda `llama-server --version` de verdade — é o único jeito de separar
/// "os arquivos estão lá" de "o motor funciona", e a diferença entre os dois
/// é um pacote CUDA sem as DLLs do cudart ao lado.
#[tauri::command]
pub async fn runtime_check(state: State<'_, AppState>) -> CmdResult<lr_runtime::EngineCheck> {
    let variant = lr_runtime::select_variant(&state.profile);
    Ok(lr_runtime::check(&state.data_dir, variant, &pastas_do_prism(&state).await).await)
}

/// Apaga as builds do motor que o app não usa mais. A que está em uso nunca
/// entra na conta — nem a pasta de onde o servidor de pé está rodando.
#[tauri::command]
pub async fn runtime_prune(state: State<'_, AppState>) -> CmdResult<lr_runtime::PruneResult> {
    let variant = lr_runtime::select_variant(&state.profile);
    let manter = pastas_do_prism(&state).await;
    Ok(lr_runtime::prune(&state.data_dir, variant, &manter))
}

/// As pastas do motor da PrismML que a verificação reporta e a limpeza
/// preserva: a resolvida primeiro (a que sobe agora; com o CUDA 12.8
/// instalado, o Vulkan do fork vira recuperável), o CUDA 12.8 instalado
/// mesmo quando esta sessão não o resolve, e a pasta de onde o servidor de
/// pé está rodando — logo depois de o CUDA chegar ela ainda é a do Vulkan,
/// e apagá-la derrubaria as próximas cargas de modelo do Router.
async fn pastas_do_prism(state: &AppState) -> Vec<std::path::PathBuf> {
    let mut pastas = state.runtime_mgr.prism_dirs_to_keep(&state.profile);
    let em_execucao = state
        .server
        .lock()
        .await
        .as_ref()
        .filter(|s| s.is_spawned())
        .and_then(|s| {
            s.config()
                .exe_path
                .parent()
                .map(std::path::Path::to_path_buf)
        });
    if let Some(dir) = em_execucao
        && !pastas.contains(&dir)
    {
        pastas.push(dir);
    }
    pastas
}

// -------------------------------------------------------------- modelos ---

#[tauri::command]
pub async fn models_search(
    state: State<'_, AppState>,
    query: String,
    sort: Option<String>,
) -> CmdResult<Vec<ModelSummaryView>> {
    let sort = match sort.as_deref() {
        Some("downloads") => SortBy::Downloads,
        Some("likes") => SortBy::Likes,
        Some("updated") => SortBy::Updated,
        _ => SortBy::Trending,
    };
    // `hf_pronto` e não `state.hf`: a sessão do login expira em horas, e o
    // cliente guardado carrega o token de quando a janela abriu. Sem renovar,
    // o Hub responde 401 e a tela inteira vira "algo deu errado" — um
    // catálogo público escondido atrás de uma sessão vencida.
    let modelos = hf_pronto(&state)
        .await
        .search(&query, sort, 30)
        .await
        .map_err(err_str)?;
    let budget = advisor::MemoryBudget::from_profile(&state.profile)
        .with_extra_vram(state.cluster.remote_vram_now());
    Ok(modelos
        .into_iter()
        .map(|summary| ModelSummaryView {
            fit: selo_da_lista(&budget, summary.params_total),
            summary,
        })
        .collect())
}

/// Um modelo da busca, com o que dá para dizer sobre esta máquina sem abrir
/// o repositório.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSummaryView {
    #[serde(flatten)]
    pub summary: ModelSummary,
    /// Só os extremos que a estimativa acerta: ver [`selo_da_lista`].
    pub fit: Option<advisor::FitVerdict>,
}

/// O selo da lista: a versão de ~4,5 bits por peso (a faixa do Q4_K_M),
/// estimada pelos parâmetros. Sem a geometria do modelo a conta é a de um
/// denso: num MoE ela erra o meio — diria "parcial" onde o detalhe, com a
/// geometria, diz "especialistas na RAM" —, mas não os extremos. Se o
/// arquivo inteiro cabe na GPU, cabe; se não cabe nem na RAM com a VRAM,
/// não roda. Só esses dois viram selo; o meio fica para o detalhe.
fn selo_da_lista(
    budget: &advisor::MemoryBudget,
    params: Option<u64>,
) -> Option<advisor::FitVerdict> {
    let params = params.filter(|p| *p > 0)?;
    let meta = advisor::ModelMeta::estimate_from_params(params, 8192);
    let arquivo = params.saturating_mul(9) / 16;
    match advisor::evaluate(budget, &meta, arquivo).verdict {
        v @ (advisor::FitVerdict::FullGpu { .. } | advisor::FitVerdict::WontFit) => Some(v),
        _ => None,
    }
}

/// As fotos de perfil dos autores da lista, por nome — só as que existem.
///
/// Vem em lote porque a tela pergunta em lote: uma busca traz 30 modelos e
/// costuma repetir autores, e um comando por linha seria uma rajada de IPC
/// para responder a mesma coisa várias vezes. O que já foi consultado sai do
/// cache do estado; o resto vai à rede em paralelo, com no máximo seis
/// consultas ao Hub ao mesmo tempo — o suficiente para a lista se preencher
/// de uma vez sem parecer um robô batendo na API.
#[tauri::command]
pub async fn models_author_avatars(
    state: State<'_, AppState>,
    authors: Vec<String>,
) -> CmdResult<std::collections::HashMap<String, String>> {
    let mut fotos: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut faltando: Vec<String> = Vec::new();
    {
        let cache = state.author_avatars.lock().await;
        for autor in authors.iter().filter(|a| !a.trim().is_empty()) {
            match cache.get(autor) {
                Some(Some(url)) => {
                    fotos.insert(autor.clone(), url.clone());
                }
                Some(None) => {}
                None => {
                    if !faltando.contains(autor) {
                        faltando.push(autor.clone());
                    }
                }
            }
        }
    }
    if faltando.is_empty() {
        return Ok(fotos);
    }

    let cliente = state.hf.lock().await.clone();
    let vagas = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
    let tarefas: Vec<_> = faltando
        .into_iter()
        .map(|autor| {
            let cliente = cliente.clone();
            let vagas = std::sync::Arc::clone(&vagas);
            tokio::spawn(async move {
                let _vaga = vagas.acquire().await;
                let url = cliente.author_avatar(&autor).await;
                (autor, url)
            })
        })
        .collect();

    let mut cache = state.author_avatars.lock().await;
    for tarefa in tarefas {
        let Ok((autor, url)) = tarefa.await else {
            continue;
        };
        if let Some(u) = &url {
            fotos.insert(autor.clone(), u.clone());
        }
        cache.insert(autor, url);
    }
    Ok(fotos)
}

/// O que o servidor está fazendo AGORA — para a barra de status.
///
/// Junta as três perguntas que ficavam três telas adiante: qual modelo está
/// de pé, quanto da janela já está ocupado e a que velocidade ele responde.
/// A velocidade vem do contador cumulativo de tokens decodificados, dividida
/// pelo tempo entre duas leituras: é o único número instantâneo honesto, já
/// que os medidores de taxa do llama.cpp zeram a cada consulta.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerLive {
    pub running: bool,
    /// Modelo carregado, quando há um.
    pub model: Option<String>,
    /// Tokens já ocupados na janela do slot em uso.
    pub ctx_used: Option<u32>,
    pub ctx_total: Option<u32>,
    /// Alguém está gerando agora?
    pub generating: bool,
    /// Tokens por segundo entre esta leitura e a anterior.
    pub tokens_per_sec: Option<f64>,
}

#[tauri::command]
pub async fn server_live(state: State<'_, AppState>) -> CmdResult<ServerLive> {
    let cfg = {
        let guard = state.server.lock().await;
        match guard.as_ref() {
            Some(srv) if srv.is_spawned() => srv.config().clone(),
            _ => return Ok(ServerLive::default()),
        }
    };
    let srv = lr_engine::LlamaServer::new(cfg);

    // `/slots` é do servidor, não de um modelo: perguntar não acorda quem
    // está dormindo (ao contrário do `/metrics?model=…`).
    let slots = srv.slots().await.unwrap_or_default();
    let ativo = slots
        .iter()
        .find(|s| s.is_processing)
        .or_else(|| slots.iter().max_by_key(|s| s.n_prompt_tokens));
    let generating = slots.iter().any(|s| s.is_processing);

    let model = srv
        .models_status()
        .await
        .ok()
        .and_then(|ms| {
            ms.into_iter()
                .find(|m| m.state == "loaded" && !m.id.ends_with(VISION_SUFFIX))
        })
        .map(|m| m.id);

    // A taxa só é calculável enquanto alguém gera; parado, o contador não
    // anda e a divisão daria zero — que é diferente de "não sei".
    let tokens_per_sec = if generating {
        taxa_instantanea(&state, &srv).await
    } else {
        state.decode_mark.lock().await.take();
        None
    };

    Ok(ServerLive {
        running: true,
        model,
        ctx_used: ativo.map(|s| s.n_prompt_tokens),
        ctx_total: ativo.map(|s| s.n_ctx),
        generating,
        tokens_per_sec,
    })
}

/// Tokens por segundo entre duas leituras do contador cumulativo.
async fn taxa_instantanea(state: &AppState, srv: &lr_engine::LlamaServer) -> Option<f64> {
    let agora = std::time::Instant::now();
    let total = srv.decoded_total().await.ok()??;
    let mut marca = state.decode_mark.lock().await;
    let taxa = match *marca {
        Some((antes, quando)) if total >= antes => {
            let dt = agora.duration_since(quando).as_secs_f64();
            (dt > 0.2).then(|| (total - antes) as f64 / dt)
        }
        _ => None,
    };
    *marca = Some((total, agora));
    taxa
}

/// O cartão do modelo em Markdown, para a tela de descoberta.
///
/// Vem por comando (e não por `fetch` da interface) para reusar o token do
/// Hub que o app já guarda: sem ele, um repositório privado ou com licença a
/// aceitar responderia 401 e a tela mostraria "sem descrição" para um modelo
/// que tem uma.
#[tauri::command]
pub async fn models_readme(state: State<'_, AppState>, repo_id: String) -> CmdResult<String> {
    hf_pronto(&state)
        .await
        .readme(&repo_id)
        .await
        .map_err(err_str)
}

/// O veredito de acesso a um repositório restrito, do jeito que a tela usa.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessReport {
    access: lr_models::HfAccess,
    /// A conta dona do token. Só é consultada quando o acesso NÃO saiu
    /// liberado — é ela que responde a pergunta seguinte, "aceitar a licença
    /// com qual conta?", e não faz sentido gastar uma ida à rede para
    /// respondê-la quando não há nada a resolver.
    who: Option<lr_models::HfIdentity>,
}

/// Se esta conta já pode baixar deste repositório.
///
/// A tela precisa disto porque o aceite da licença acontece FORA do app: a
/// pessoa clica em "Abrir no Hugging Face", aceita no navegador e volta. O
/// Hub grava a permissão no perfil de quem aceitou, e daqui o app só consegue
/// se apresentar como esse perfil pelo token — não há cookie de navegador a
/// herdar. O que este comando faz é fechar esse ciclo: depois de aceitar, uma
/// chamada diz se o portão abriu, sem precisar tentar um download de 70 GB
/// para descobrir.
#[tauri::command]
pub async fn models_access(
    state: State<'_, AppState>,
    repo_id: String,
    file: Option<String>,
) -> CmdResult<AccessReport> {
    let hf = hf_pronto(&state).await;
    let access = hf
        .access(&repo_id, file.as_deref())
        .await
        .map_err(err_str)?;
    let who = if access == lr_models::HfAccess::Granted {
        None
    } else {
        match hf.whoami().await {
            Ok(lr_models::HfWhoami::Ok(id)) => Some(id),
            // Quem é o dono do token é contexto, não o veredito: se essa
            // consulta falhar, o veredito acima continua valendo.
            _ => None,
        }
    };
    Ok(AccessReport { access, who })
}

/// A chave onde mora a sessão OAuth inteira (token, renovação e registro).
const SESSAO_HF: &str = "hf_oauth";

/// Garante um token válido antes de falar com o Hub.
///
/// A sessão do login expira em horas; um download de dezenas de GB dura mais
/// que isso. Sem esta renovação, o app pediria login de novo no meio — e a
/// pessoa descobriria pelo download parado. Quem entrou colando token à mão
/// não tem sessão nenhuma aqui e passa direto: aquele token não expira.
pub(crate) async fn hf_pronto(state: &AppState) -> lr_models::HfClient {
    let salva: Option<lr_models::HfSession> = state
        .store
        .get_setting(SESSAO_HF)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok());
    let Some(sessao) = salva.filter(|s| s.expirando(now_ms())) else {
        return state.hf.lock().await.clone();
    };
    match lr_models::oauth_refresh(&state.http, &sessao).await {
        Ok(nova) => {
            guardar_sessao(state, &nova).await;
            state.hf.lock().await.clone()
        }
        // Renovação recusada (sessão revogada no site, por exemplo) não é
        // motivo para travar a tela: o token velho ainda pode responder, e se
        // não responder o veredito de acesso já sabe dizer "token recusado".
        Err(e) => {
            log::warn!("renovação da sessão do Hugging Face falhou: {e}");
            state.hf.lock().await.clone()
        }
    }
}

/// Grava a sessão e passa o token novo a quem fala com o Hub.
async fn guardar_sessao(state: &AppState, sessao: &lr_models::HfSession) {
    if let Ok(json) = serde_json::to_string(sessao) {
        let _ = state.store.set_setting(SESSAO_HF, &json);
    }
    let _ = state.store.set_setting("hf_token", &sessao.access_token);
    *state.hf.lock().await = lr_models::HfClient::new(Some(sessao.access_token.clone()));
}

/// Entrar com a conta do Hugging Face, sem copiar e colar token.
///
/// O app se registra sozinho no Hub na primeira vez (registro dinâmico de
/// cliente, que o Hub abre a qualquer aplicativo), abre a página de
/// autorização no navegador — onde a pessoa provavelmente já está logada — e
/// espera a volta numa porta local. Só o consentimento é humano.
#[tauri::command]
pub async fn hf_login(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<lr_models::HfWhoami> {
    let registrado: Option<lr_models::OauthClient> = state
        .store
        .get_setting("hf_oauth_client")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok());

    let login = lr_models::Login::start(&state.http, registrado)
        .await
        .map_err(err_str)?;
    // O registro é guardado antes da espera: se a pessoa desistir agora, o
    // próximo login reaproveita este cadastro em vez de criar outro.
    if let Ok(json) = serde_json::to_string(login.client()) {
        let _ = state.store.set_setting("hf_oauth_client", &json);
    }

    crate::externo::abrir_url(&app, login.url())?;

    let sessao = login
        .finish(&state.http, std::time::Duration::from_secs(300))
        .await
        .map_err(err_str)?;
    guardar_sessao(&state, &sessao).await;

    let hf = state.hf.lock().await.clone();
    hf.whoami().await.map_err(err_str)
}

/// Desconectar: o token sai do app, e nada mais fala pelo dono dele.
///
/// O registro do aplicativo fica: ele não é credencial de ninguém, e mantê-lo
/// poupa um cadastro no próximo login.
#[tauri::command]
pub async fn hf_logout(state: State<'_, AppState>) -> CmdResult<()> {
    state.store.set_setting(SESSAO_HF, "").map_err(err_str)?;
    state.store.set_setting("hf_token", "").map_err(err_str)?;
    *state.hf.lock().await = lr_models::HfClient::new(None);
    Ok(())
}

/// De quem é o token gravado — a validação que a tela de Configurações faz.
#[tauri::command]
pub async fn hf_whoami(state: State<'_, AppState>) -> CmdResult<lr_models::HfWhoami> {
    let hf = hf_pronto(&state).await;
    hf.whoami().await.map_err(err_str)
}

/// O que a gaveta de quantizações precisa saber.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuantsView {
    pub quants: Vec<QuantView>,
    /// Janela usada na estimativa (já limitada ao teto do modelo).
    pub ctx_len: u32,
    /// Janela máxima que o modelo foi treinado para aguentar, quando o
    /// repositório publica isso.
    pub model_ctx_max: Option<u32>,
    /// Tamanho do projetor de visão, quando o repositório tem um. Ele não é
    /// uma quantização — é acessório, e custa memória à parte.
    pub vision_projector_bytes: Option<u64>,
    /// Fator de correção aplicado, quando há histórico que o sustente.
    pub calibrated: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuantView {
    pub artifact_name: String,
    pub files: Vec<String>,
    pub total_bytes: u64,
    /// Já está inteiro na biblioteca: a tela oferece conversar, não baixar.
    pub in_library: bool,
    /// O nome com que a biblioteca (e o Chat) o conhece depois de baixado.
    pub local_name: Option<String>,
    #[serde(flatten)]
    pub option: advisor::QuantOption,
}

/// Chave onde ficam os pares (estimado, medido) que calibram a aritmética.
const CALIBRATION_SETTING: &str = "advisor_calibration";
/// Quantos pares guardar. O suficiente para uma mediana estável, pouco o
/// bastante para caber num setting sem virar banco de dados disfarçado.
const CALIBRATION_MAX: usize = 20;

fn calibration(state: &AppState) -> advisor::Calibration {
    let pares: Vec<(u64, u64)> = state
        .store
        .get_setting(CALIBRATION_SETTING)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    advisor::Calibration::from_pairs(&pares)
}

/// Guarda mais um par para a calibração das estimativas futuras.
pub(crate) fn record_calibration(state: &AppState, estimado: u64, medido: u64) {
    if estimado == 0 || medido == 0 {
        return;
    }
    let mut pares: Vec<(u64, u64)> = state
        .store
        .get_setting(CALIBRATION_SETTING)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    pares.push((estimado, medido));
    if pares.len() > CALIBRATION_MAX {
        let sobra = pares.len() - CALIBRATION_MAX;
        pares.drain(0..sobra);
    }
    if let Ok(json) = serde_json::to_string(&pares) {
        let _ = state.store.set_setting(CALIBRATION_SETTING, &json);
    }
}

/// Lista as quantizações de um repo com veredito de compatibilidade
/// (badges verde/amarelo/cinza/vermelho) para o hardware desta máquina.
#[tauri::command]
pub async fn models_quants(
    state: State<'_, AppState>,
    repo_id: String,
    params_total: Option<u64>,
    ctx_len: Option<u32>,
) -> CmdResult<QuantsView> {
    // Um cliente renovado uma vez, reusado nas quatro consultas desta tela.
    let hf = hf_pronto(&state).await;
    let files = hf.repo_files(&repo_id).await.map_err(err_str)?;
    let artifacts = lr_models::group_artifacts(&files);
    let projetores = lr_models::vision_projectors(&files);

    // A geometria do modelo vem do próprio Hugging Face quando ele a publica;
    // adivinhar por faixa de parâmetros era o que sobrava, não o que queríamos.
    let publicado = hf.gguf_meta(&repo_id).await.ok().flatten();
    let params = params_total
        .or_else(|| publicado.as_ref().and_then(|m| m.params_total))
        .unwrap_or(8_000_000_000);
    // Pedir 256k a um modelo treinado em 32k degrada a resposta em silêncio.
    let teto_do_modelo = publicado
        .as_ref()
        .and_then(|m| m.context_length)
        .and_then(|c| u32::try_from(c).ok())
        .filter(|c| *c > 0);
    let janela = ctx_len
        .unwrap_or(8192)
        .min(teto_do_modelo.unwrap_or(u32::MAX));

    let budget = advisor::MemoryBudget::from_profile(&state.profile)
        .with_extra_vram(state.cluster.remote_vram_now());
    // A forma do modelo, quando o Hub a publica. Sem ela a conta continua
    // sendo a tabela por faixa de parâmetros — que descreve modelos densos e
    // não tem o que dizer sobre mistura de especialistas, e por isso pintava
    // de "não cabe" um arquivo que a máquina roda bem com os especialistas
    // na RAM.
    let geo = match publicado.as_ref() {
        Some(m) if !m.tags.is_empty() => hf
            .base_config(&m.tags)
            .await
            .map(|c| geometria_do_config(&c))
            .unwrap_or_default(),
        _ => advisor::Geometry::default(),
    };
    let meta = advisor::ModelMeta::from_geometry(params, janela, &geo);
    let qfiles: Vec<advisor::QuantFile> = artifacts
        .iter()
        .map(|a| advisor::QuantFile {
            filename: a.name.clone(),
            size_bytes: a.total_bytes,
        })
        .collect();
    let mut options = advisor::evaluate_files(&budget, &meta, &qfiles);

    // A correção só entra quando há histórico que a sustente; sem isso a
    // estimativa vai crua, e a tela diz que é estimativa.
    let calib = calibration(&state);
    if calib.is_meaningful() {
        for o in &mut options {
            o.est_total_bytes = calib.apply(o.est_total_bytes);
        }
    }

    Ok(QuantsView {
        quants: artifacts
            .into_iter()
            .zip(options)
            .map(|(a, option)| QuantView {
                in_library: lr_models::artifact_on_disk(&state.models_dir, &repo_id, &a.files),
                local_name: lr_models::local_name(&a.files),
                artifact_name: a.name,
                files: a.files.iter().map(|f| f.path.clone()).collect(),
                total_bytes: a.total_bytes,
                option,
            })
            .collect(),
        ctx_len: janela,
        model_ctx_max: teto_do_modelo,
        vision_projector_bytes: projetores.first().map(|f| f.size_bytes),
        calibrated: calib.is_meaningful().then_some(calib.factor),
    })
}

// ------------------------------------------------------------ downloads ---

#[tauri::command]
pub async fn download_start(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_id: String,
    artifact_name: String,
) -> CmdResult<String> {
    // Um clique baixa o modelo E o motor que ele exige. Pelo nome, aqui: o
    // cabeçalho só existe depois do download. A instalação corre em
    // paralelo e em segundo plano (sobrevive a trocar de tela); se falhar,
    // o download não sofre e a biblioteca oferece o botão depois. Um `PQ2_0`
    // leva o CUDA 12.8 junto mesmo com o Vulkan instalado (no Linux, onde
    // ele é possível): no Vulkan esse formato roda na CPU.
    if advisor::quant::requires_prism(&artifact_name)
        && state
            .runtime_mgr
            .installs_with_download(&state.profile, &artifact_name)
    {
        let mgr = state.runtime_mgr.clone();
        let profile = state.profile.clone();
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = mgr
                .ensure_prism_best(&profile, move |ev| {
                    let _ = app2.emit("runtime-prism", &ev);
                })
                .await
            {
                log::warn!("motor da PrismML não instalou junto do download: {e}");
            }
        });
    }
    enfileirar_download(&state, &repo_id, &artifact_name).await
}

/// Enfileira o download de um artefato do Hub. Compartilhado com o decisor
/// local, que baixa o próprio modelo pelo mesmo caminho (e aparece no mesmo
/// painel).
pub(crate) async fn enfileirar_download(
    state: &AppState,
    repo_id: &str,
    artifact_name: &str,
) -> CmdResult<String> {
    // Renova a sessão antes de listar e de baixar: quem entrou com a conta
    // tem um token com hora para morrer, e um download começa agora e termina
    // em horas.
    let hf = hf_pronto(state).await;
    let files = hf.repo_files(repo_id).await.map_err(err_str)?;
    let artifact = lr_models::group_artifacts(&files)
        .into_iter()
        .find(|a| a.name == artifact_name)
        .ok_or_else(|| format!("artefato não encontrado: {artifact_name}"))?;

    checar_espaco(state, repo_id, artifact_name, &artifact.files).await?;
    let token = state.store.get_setting("hf_token").ok().flatten();
    state
        .downloads
        .enqueue(DownloadRequest {
            repo_id: repo_id.to_string(),
            artifact_name: artifact_name.to_string(),
            files: artifact.files,
            token,
        })
        .await
        .map_err(err_str)
}

/// A folga que um download nunca come: o disco cheio até o último byte
/// trava o sistema inteiro, não só o download.
const RESERVA_DE_DISCO: u64 = 1 << 30;

/// Cabe no disco? O que falta deste download (os arquivos que ainda não
/// estão inteiros, menos o que um job pausado já recebeu), mais o que falta
/// aos outros downloads em andamento, mais a folga. Recusa com
/// `disk-space:<precisa>:<livres>` — a tela traduz. Sem saber o espaço livre
/// (o sistema não diz), segue: a checagem não pode travar quem baixa.
async fn checar_espaco(
    state: &AppState,
    repo_id: &str,
    artifact_name: &str,
    files: &[lr_models::RepoFile],
) -> CmdResult<()> {
    let Some(livres) = lr_fetch::available_space(&state.models_dir) else {
        return Ok(());
    };
    let faltam: u64 = files
        .iter()
        .filter(|f| {
            !lr_models::artifact_on_disk(&state.models_dir, repo_id, std::slice::from_ref(f))
        })
        .map(|f| f.size_bytes)
        .sum();
    let id = lr_models::download_id(repo_id, artifact_name);
    let lista = state.downloads.list().await;
    let recebido = lista
        .iter()
        .find(|s| s.id == id)
        .map_or(0, |s| s.received_bytes);
    let outros: u64 = lista
        .iter()
        .filter(|s| {
            s.id != id
                && matches!(
                    s.state,
                    lr_models::DownloadState::Queued | lr_models::DownloadState::Running
                )
        })
        .map(|s| s.total_bytes.saturating_sub(s.received_bytes))
        .sum();
    match falta_espaco(faltam.saturating_sub(recebido), outros, livres) {
        Some(precisa) => Err(format!("disk-space:{precisa}:{livres}")),
        None => Ok(()),
    }
}

/// `Some(precisa)` quando o download, somado aos outros em andamento e à
/// folga, não cabe no espaço livre.
fn falta_espaco(deste: u64, outros: u64, livres: u64) -> Option<u64> {
    if deste == 0 {
        return None;
    }
    let precisa = deste
        .saturating_add(outros)
        .saturating_add(RESERVA_DE_DISCO);
    (precisa > livres).then_some(precisa)
}

#[tauri::command]
pub async fn download_pause(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.downloads.pause(&id).await.map_err(err_str)
}

#[tauri::command]
pub async fn download_resume(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    hf_pronto(&state).await;
    let token = state.store.get_setting("hf_token").ok().flatten();
    state.downloads.resume(&id, token).await.map_err(err_str)
}

#[tauri::command]
pub async fn download_cancel(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.downloads.cancel(&id).await.map_err(err_str)
}

#[tauri::command]
pub async fn downloads_list(state: State<'_, AppState>) -> CmdResult<Vec<DownloadStatus>> {
    Ok(state.downloads.list().await)
}

// ------------------------------------------------------- biblioteca local ---

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelView {
    #[serde(flatten)]
    pub artifact: lr_models::LocalArtifact,
    pub quant_label: String,
    /// O cabeçalho do arquivo usa tipos de tensor que só o motor da PrismML
    /// abre (Bonsai 2). Lido do disco, não do nome: é a prova, não a pista.
    pub requires_prism: bool,
}

#[tauri::command]
pub fn local_models(state: State<'_, AppState>) -> Vec<LocalModelView> {
    lr_models::scan_local(&state.models_dir)
        .into_iter()
        .map(|artifact| LocalModelView {
            quant_label: advisor::quant::parse_label(&artifact.name),
            requires_prism: lr_models::read_local_meta(&artifact.primary_path).exige_prism(),
            artifact,
        })
        .collect()
}

/// Apaga um modelo — e tira-o do Router em execução.
///
/// O INI só é relido no boot, então apagar o arquivo com o servidor de pé
/// deixava uma entrada fantasma: o id continuava no `/v1/models`, o seletor
/// do chat o oferecia, e escolhê-lo dava HTTP 500. Agora o modelo é
/// descarregado na hora e, se o motor está ocioso, ele reinicia para o INI
/// esquecer a entrada; ocupado, o seletor já o esconde por conta própria.
#[tauri::command]
pub async fn model_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_id: String,
    name: String,
) -> CmdResult<()> {
    let arts = lr_models::scan_local(&state.models_dir);
    let art = arts
        .iter()
        .find(|a| a.repo_id == repo_id && a.name == name)
        .ok_or_else(|| format!("modelo não encontrado: {name}"))?;
    for f in &art.files {
        std::fs::remove_file(f).map_err(err_str)?;
    }
    crate::commands_jev::esquecer_capacidades(&state);
    crate::commands_agenticow::agendar_catalogo(&app);

    let rodando = {
        let guard = state.server.lock().await;
        guard.as_ref().is_some_and(|s| s.is_spawned())
    };
    if !rodando {
        return Ok(());
    }
    for id in [name.clone(), format!("{name}{VISION_SUFFIX}")] {
        let _ = crate::commands_flags::router_call(&state, |cfg| async move {
            lr_engine::LlamaServer::new(cfg).unload_model(&id).await
        })
        .await;
    }
    if !crate::comparison::active()
        && crate::comparison::assert_idle(&state).await.is_ok()
        && let Err(e) = restart_engine(&app, &state, false).await
    {
        log::warn!("motor não reiniciou após apagar {name}: {e}");
    }
    Ok(())
}

// -------------------------------------------------------------- servidor ---

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatusView {
    pub running: bool,
    pub base_url: Option<String>,
    pub port: u16,
    pub lan: bool,
    /// O processo está de pé com uma chave de API DIFERENTE da gravada nos
    /// settings — a tela mostra "reinicie para aplicar" a partir daqui, e não
    /// de estado local que se perde ao trocar de aba.
    pub key_stale: bool,
    /// A configuração de agora (flags, variáveis, INI dos modelos) difere da
    /// que o processo de pé usou ao subir: há mudança esperando um reinício.
    /// Sempre `false` parado.
    pub config_stale: bool,
    /// O motor com que o processo subiu (`None` parado). É a resposta a "por
    /// que o `/v1/models` diz build 10709?": o modelo selecionado pediu o
    /// motor da PrismML.
    pub engine: Option<lr_types::tuning::EngineSource>,
    /// A variante do pacote de onde o processo de pé roda, pela pasta do
    /// executável (`None` parado). A faixa do servidor diz "PrismML · CUDA
    /// 12.8" pelo processo, não pela melhor variante instalada: logo depois
    /// de o CUDA chegar, quem ainda está no ar é o Vulkan.
    pub engine_variant: Option<lr_runtime::BackendVariant>,
}

/// A variante de um executável do motor, pela pasta dele.
fn variante_do_exe(exe: &std::path::Path) -> Option<lr_runtime::BackendVariant> {
    exe.parent().and_then(lr_runtime::variant_of_dir)
}

/// O motor do processo em execução, como o `AppState` o registrou.
fn motor_em_execucao(state: &AppState) -> Option<lr_types::tuning::EngineSource> {
    *state.motor_ativo.lock().unwrap_or_else(|e| e.into_inner())
}

const DEFAULT_PORT: u16 = 11711;

/// Preferências do motor que só valem no boot do processo.
struct ServerPrefs {
    port: u16,
    lan: bool,
    api_key: Option<String>,
    models_max: u32,
    parallel: u32,
    /// Flags globais escolhidas na tela de configuração avançada. O destino
    /// de cada uma (argumento de CLI ou seção `[*]` do INI) foi decidido e
    /// gravado no salvamento; aqui só se reproduz — com a denylist filtrada
    /// de novo, porque setting é um lugar editável por fora do app.
    extra_flags: Vec<lr_types::flags::GlobalFlag>,
    /// Variáveis de ambiente do processo do motor, escolhidas na mesma tela.
    /// Filtradas aqui e de novo no `ServerConfig`: setting é arquivo editável
    /// por fora do app.
    env_vars: Vec<(String, String)>,
}

fn server_prefs(state: &AppState) -> ServerPrefs {
    let get = |k: &str| state.store.get_setting(k).ok().flatten();
    ServerPrefs {
        port: get("server_port")
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_PORT),
        lan: get("server_lan").as_deref() == Some("true"),
        api_key: get("server_api_key").filter(|v| !v.is_empty()),
        // Um modelo por vez: o roteador descarrega o menos usado ao bater no
        // teto, então 1 é literalmente "troque o modelo carregado". Com 2, o
        // segundo modelo tentava caber junto do primeiro e a placa recusava.
        models_max: get("server_models_max")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        // Conversas atendidas ao mesmo tempo. Cada uma leva uma fatia da
        // janela de contexto, então 4 significava entregar 8k a quem pediu
        // 32k — e o app anunciava os 32k. Uma conversa por vez é o uso real
        // de um app de desktop; quem quiser mais sobe aqui sabendo o preço.
        parallel: get("server_parallel")
            .and_then(|v| v.parse().ok())
            .filter(|n| *n >= 1)
            .unwrap_or(1),
        extra_flags: get("server_extra_flags")
            .and_then(|v| serde_json::from_str::<Vec<lr_types::flags::GlobalFlag>>(&v).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| {
                let chave = lr_types::flags::normalize_key(&f.key);
                !lr_types::flags::managed_keys().contains(&chave.as_str())
            })
            .collect(),
        env_vars: get("server_env_vars")
            .and_then(|v| serde_json::from_str::<Vec<lr_types::flags::EnvVar>>(&v).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|e| !e.key.trim().is_empty() && !lr_types::flags::env_is_managed(&e.key))
            .map(|e| (e.key.trim().to_string(), e.value))
            .collect(),
    }
}

/// Reparte as flags globais entre a linha de comando e a seção `[*]` do INI.
///
/// Booleans na CLI não levam valor: `true` vira só `--chave`, `false` não
/// vira nada (guardar um "desligado" que é o próprio padrão seria ruído).
fn split_global_flags(
    flags: &[lr_types::flags::GlobalFlag],
) -> (Vec<String>, Vec<(String, String)>) {
    use lr_types::flags::FlagPlacement;
    let mut args = Vec::new();
    let mut star = Vec::new();
    for f in flags {
        let chave = lr_types::flags::normalize_key(&f.key);
        match f.place {
            FlagPlacement::Ini => star.push((chave, f.value.clone())),
            FlagPlacement::Args if f.switch => {
                if matches!(
                    f.value.to_ascii_lowercase().as_str(),
                    "true" | "1" | "on" | ""
                ) {
                    args.push(format!("--{chave}"));
                }
            }
            FlagPlacement::Args => {
                args.push(format!("--{chave}"));
                args.push(f.value.clone());
            }
        }
    }
    (args, star)
}

const CTX_MIN: u32 = 512;
const CTX_MAX: u32 = 262_144;

fn clamp_ctx(n: u32) -> u32 {
    n.clamp(CTX_MIN, CTX_MAX)
}

fn model_stem(name: &str) -> &str {
    name.strip_suffix(".gguf")
        .or_else(|| name.strip_suffix(".GGUF"))
        .unwrap_or(name)
}

/// Perfil de um modelo, tolerando a chave com e sem `.gguf`.
///
/// O nome que a interface manda nem sempre é o nome do arquivo — o seletor do
/// chat usa o id do Router, que às vezes perde a extensão.
pub(crate) fn profile_for(state: &AppState, name: &str) -> Option<lr_types::tuning::ModelProfile> {
    let stem = model_stem(name);
    let with_ext = format!("{stem}.gguf");
    for key in [name, stem, with_ext.as_str()] {
        if let Ok(Some(p)) = state.store.model_profile(key) {
            return Some(p);
        }
    }
    None
}

/// O motor em uso, já resolvido contra o disco.
///
/// A escolha fica gravada, mas o pacote opcional pode sumir entre uma sessão e
/// outra (limpeza de dados, reinstalação, pasta apagada à mão). Ler a
/// preferência sem conferir deixaria o app preso num executável inexistente: o
/// servidor não sobe, o modelo não carrega e não há tela para desfazer. O
/// oficial é o fundo do poço, e é sempre ele quando o opcional não está lá.
pub(crate) fn selected_engine(state: &AppState) -> lr_types::tuning::EngineSource {
    use lr_types::tuning::EngineSource;
    let stored = state.store.get_setting("active_engine").ok().flatten();
    match stored.as_deref() {
        Some("moeCache") if state.runtime_mgr.experimental_state().installed => {
            EngineSource::MoeCache
        }
        Some("prism") if prism_state(state).installed => EngineSource::Prism,
        _ => EngineSource::Official,
    }
}

/// O motor da PrismML desta máquina: a melhor variante instalada da cadeia
/// (o CUDA 12.8 no Linux quando está lá, senão a reserva). É ele que sobe.
pub(crate) fn prism_state(state: &AppState) -> lr_runtime::RuntimeState {
    state.runtime_mgr.prism_state_resolved(&state.profile)
}

/// O arquivo tem tensores `PQ2_0` — o formato que o Vulkan do fork roda na
/// CPU e que, no Linux com NVIDIA, pede o CUDA 12.8.
pub(crate) fn tem_pq2(meta: &lr_models::LocalGgufMeta) -> bool {
    meta.tensor_types.contains(&lr_models::GGML_TYPE_PQ2_0)
}

pub(crate) fn active_runtime(state: &AppState) -> lr_runtime::RuntimeState {
    use lr_types::tuning::EngineSource;
    match selected_engine(state) {
        EngineSource::MoeCache => state.runtime_mgr.experimental_state(),
        EngineSource::Prism => prism_state(state),
        EngineSource::Official => state
            .runtime_mgr
            .state(lr_runtime::select_variant(&state.profile)),
    }
}

pub(crate) fn select_engine(
    state: &AppState,
    engine: lr_types::tuning::EngineSource,
) -> CmdResult<()> {
    use lr_types::tuning::EngineSource;
    let valor = match engine {
        EngineSource::MoeCache => {
            if !lr_runtime::experimental::supported(&state.profile)
                || !state.runtime_mgr.experimental_state().installed
            {
                return Err("optimization-runtime-incompatible".into());
            }
            if state.cluster.measure_args_now().is_some() {
                return Err("optimization-cluster-active".into());
            }
            "moeCache"
        }
        EngineSource::Prism => {
            if !lr_runtime::prism::supported(&state.profile) || !prism_state(state).installed {
                return Err("prism-runtime-incompatible".into());
            }
            // O cluster empresta GPU com o worker do OFICIAL; um host no
            // fork falaria com um worker de outra build.
            if state.cluster.measure_args_now().is_some() {
                return Err("prism-cluster-active".into());
            }
            "prism"
        }
        EngineSource::Official => "official",
    };
    state
        .store
        .set_setting("active_engine", valor)
        .map_err(err_str)
}

/// O motor capaz de MEDIR um arquivo, dado o que ele exige e o que está no
/// disco. Puro, porque é a regra — e a regra é curta: quem não exige a
/// PrismML mede no oficial; quem exige mede nela ou não mede.
///
/// Não é `alvo_do_motor`: aquele responde "com que motor CONVERSAR" e conhece
/// o MoE-cache, que é um braço da própria medição, nunca a base dela.
pub(crate) fn motor_de_medicao(
    exige_prism: bool,
    prism_instalado: bool,
) -> Result<lr_types::tuning::EngineSource, &'static str> {
    match (exige_prism, prism_instalado) {
        (false, _) => Ok(lr_types::tuning::EngineSource::Official),
        (true, true) => Ok(lr_types::tuning::EngineSource::Prism),
        (true, false) => Err("optimization-prism-required"),
    }
}

/// O runtime que consegue abrir este GGUF — e, portanto, medi-lo.
///
/// Toda medição roda um binário do llama.cpp contra o arquivo:
/// `llama-fit-params` para saber se cabe, `llama-bench` para saber quanto
/// rende, um `llama-server` de teste para cada configuração candidata. O
/// binário oficial recusa um Bonsai com "unknown type", então medi-lo com
/// ele é medir um erro — era assim que a otimização falhava sem explicar.
pub(crate) fn runtime_de_medicao(
    state: &AppState,
    gguf: &std::path::Path,
) -> CmdResult<lr_runtime::RuntimeState> {
    let meta = lr_models::read_local_meta(gguf);
    let exige = meta.exige_prism();
    // O motor da PrismML para ESTE arquivo: um `PQ2_0` medido no Vulkan
    // mediria a CPU, então ele pede o CUDA 12.8 onde o CUDA é possível.
    let prism = state
        .runtime_mgr
        .prism_state_for_file(&state.profile, tem_pq2(&meta));
    let runtime = match motor_de_medicao(exige, prism.installed)? {
        lr_types::tuning::EngineSource::Prism => prism,
        _ => state
            .runtime_mgr
            .state(lr_runtime::select_variant(&state.profile)),
    };
    if runtime.installed {
        Ok(runtime)
    } else {
        Err("o runtime do llama.cpp ainda não está instalado".into())
    }
}

/// O modelo local, pelo nome que a UI usa, só abre no motor da PrismML.
///
/// Lê o cabeçalho do arquivo: é a prova, não o nome. Tolera o `.gguf` como
/// `profile_for`, porque o chat às vezes chega sem ele.
/// O GGUF principal de um modelo da biblioteca, pelo nome que a UI usa.
pub(crate) fn caminho_do_modelo(state: &AppState, name: &str) -> Option<std::path::PathBuf> {
    caminho_na_biblioteca(&state.models_dir, name)
}

/// [`caminho_do_modelo`] sem o `AppState` — para quem lê o disco fora da
/// thread do comando.
fn caminho_na_biblioteca(models_dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let stem = model_stem(name);
    lr_models::scan_local(models_dir)
        .into_iter()
        .find(|a| a.name == name || model_stem(&a.name) == stem)
        .map(|a| a.primary_path)
}

/// O que o arquivo de um modelo pede ao motor da PrismML: se ele exige o
/// fork e, exigindo, o estado do fork para ELE — um `PQ2_0` pede o CUDA
/// 12.8 no Linux mesmo com o Vulkan instalado. Uma leitura do cabeçalho só.
pub(crate) fn prism_do_modelo(state: &AppState, name: &str) -> (bool, lr_runtime::RuntimeState) {
    match caminho_do_modelo(state, name) {
        Some(caminho) => {
            let meta = lr_models::read_local_meta(&caminho);
            let prism = state
                .runtime_mgr
                .prism_state_for_file(&state.profile, tem_pq2(&meta));
            (meta.exige_prism(), prism)
        }
        None => (false, prism_state(state)),
    }
}

/// Sufixo do id da entrada que carrega o projetor de visão.
///
/// Visão sob demanda sem recarregar nada na hora: o motor recebe DUAS
/// entradas do mesmo arquivo, uma leve e outra com o projetor, e o roteador
/// troca entre elas quando a conversa passa a ter imagem — que é exatamente o
/// que ele já faz ao trocar de modelo.
pub(crate) const VISION_SUFFIX: &str = " (visão)";

/// As entradas do `router-models.ini`: uma por GGUF local, com o perfil
/// gravado traduzido em chaves, mais a companheira "(visão)" quando o modo é
/// sob demanda. É a MESMA função para gravar e para o preview — divergência
/// entre o que a tela mostra e o que o motor lê seria um bug de mentira.
pub(crate) fn router_preset_entries(state: &AppState) -> Vec<lr_engine::PresetEntry> {
    use lr_types::tuning::VisionMode;

    let mut preset_models: Vec<lr_engine::PresetEntry> = Vec::new();
    // Uma leitura só: `selected_engine` confere o pacote opcional no disco, e
    // repetir isso por modelo transformaria a montagem do preset em dezenas de
    // idas ao sistema de arquivos.
    let engine = selected_engine(state);

    for a in lr_models::scan_local(&state.models_dir) {
        // Entre o scan e a escrita o arquivo pode ter sumido; uma entrada
        // apontando para nada vira HTTP 500 na primeira mensagem.
        if !a.primary_path.is_file() {
            continue;
        }
        let mut perfil = profile_for(state, &a.name);
        // The router has one executable. A MoE-cache profile is never sent
        // to a router that is not the MoE-cache fork (official or PrismML).
        if engine != lr_types::tuning::EngineSource::MoeCache
            && let Some(ref mut p) = perfil
        {
            p.engine = None;
            p.moe_cache_slots = None;
        }
        // O cabeçalho só é aberto quando o perfil depende dele: o `ngl` de
        // "todas as camadas" (o llama.cpp conta a de saída) e o MTP, que num
        // arquivo sem a cabeça derruba a carga inteira.
        if let Some(ref mut p) = perfil
            && (p.ngl.is_some()
                || p.spec
                    .as_ref()
                    .is_some_and(|s| s.contains(lr_types::tuning::SpecType::DraftMtp)))
        {
            let meta = lr_models::read_local_meta(&a.primary_path);
            p.ngl = p
                .ngl
                .map(|n| lr_types::tuning::ngl_para_o_motor(n, meta.n_layers));
            if crate::commands_tuning::sem_mtp_impossivel(p, &meta) {
                log::warn!(
                    "{}: o arquivo não tem cabeça MTP; carregando sem draft-mtp",
                    a.name
                );
            }
        }
        let mut entry = lr_engine::PresetEntry::new(a.name.clone(), a.primary_path.clone());
        if let Some(p) = &perfil {
            for (chave, valor) in p.to_ini_extras() {
                entry = entry.with_extra(chave, valor);
            }
        }
        if let Some(ts) = state.cluster.tensor_split_now()
            && model_needs_cluster_split(state, &a)
        {
            entry = entry.with_extra("tensor-split", ts);
            // Sem ngl+fit=off o `--fit` do llama.cpp briga com o `-ts`.
            if !entry.extras.iter().any(|(k, _)| k == "n-gpu-layers") {
                entry = entry.with_extra("n-gpu-layers", "99");
            }
            if !entry.extras.iter().any(|(k, _)| k == "fit") {
                entry = entry.with_extra("fit", "off");
            }
        }

        let modo = perfil
            .as_ref()
            .and_then(|p| p.vision)
            .unwrap_or(VisionMode::OnDemand);
        let mut visao_companheira = None;
        if let Some(projetor) = &a.vision_projector {
            let caminho = projetor.to_string_lossy().replace('\\', "/");
            match modo {
                VisionMode::Off => {}
                VisionMode::Always => {
                    if !entry.extras.iter().any(|(k, _)| k == "mmproj") {
                        entry = entry.with_extra("mmproj", caminho);
                    }
                }
                VisionMode::OnDemand => {
                    let mut visao = lr_engine::PresetEntry::new(
                        format!("{}{VISION_SUFFIX}", a.name),
                        a.primary_path.clone(),
                    );
                    visao.extras.clone_from(&entry.extras);
                    visao = visao.with_extra("mmproj", caminho);
                    visao_companheira = Some(visao);
                }
            }
        }
        preset_models.push(entry);
        if let Some(visao) = visao_companheira {
            preset_models.push(visao);
        }
    }
    preset_models
}

/// A seção `[*]` do INI: as flags globais herdáveis. Qualquer chave igual na
/// seção do modelo vence — que é o contrato de "padrão do usuário".
pub(crate) fn router_star_section(state: &AppState) -> Vec<(String, String)> {
    let prefs = server_prefs(state);
    let mut star = split_global_flags(&prefs.extra_flags).1;
    // As conversas simultâneas são o padrão herdável da `[*]`; ver
    // `ServerConfig::star_section` para o porquê de não irem na CLI.
    if !star.iter().any(|(k, _)| k == "parallel") {
        star.push(("parallel".into(), prefs.parallel.max(1).to_string()));
    }
    star
}

/// Reescreve `router-models.ini` com o perfil gravado de cada modelo.
fn write_router_preset(state: &AppState) -> Result<std::path::PathBuf, String> {
    let preset_path = state.data_dir.join("router-models.ini");
    let preset_models = router_preset_entries(state);
    let star = router_star_section(state);
    lr_engine::write_models_preset(&preset_path, &star, &preset_models).map_err(err_str)?;
    Ok(preset_path)
}

/// Só reparte pela rede o que não cabe inteiro na GPU desta máquina.
///
/// O orçamento aqui é o LOCAL de propósito (sem a VRAM do peer): a pergunta
/// é "preciso do outro?". As camadas vêm do cabeçalho do GGUF quando ele
/// responde — a tabela por faixa de parâmetros erra feio nos extremos, e um
/// modelo pequeno classificado como "não cabe" iria para a rede à toa.
fn model_needs_cluster_split(state: &AppState, a: &lr_models::LocalArtifact) -> bool {
    let ctx = profile_for(state, &a.name)
        .and_then(|p| p.ctx)
        .unwrap_or(8192);
    let budget = advisor::MemoryBudget::from_profile(&state.profile);
    let cabecalho = lr_models::read_local_meta(&a.primary_path);
    let mut meta = advisor::ModelMeta::estimate_from_params(params_from_bytes(a.total_bytes), ctx);
    if let Some(n) = cabecalho.n_layers.filter(|n| *n > 0) {
        meta.n_layers = n;
    }
    let r = advisor::evaluate(&budget, &meta, a.total_bytes);
    !matches!(r.verdict, advisor::FitVerdict::FullGpu { .. })
}

/// Traduz o `config.json` do repositório base para a geometria do advisor.
///
/// `num_key_value_heads` some em modelos sem GQA: ali ele é igual ao número
/// de cabeças de atenção, e é assim que a conta o trata.
fn geometria_do_config(c: &lr_models::BaseConfig) -> advisor::Geometry {
    advisor::Geometry {
        n_layers: c.num_hidden_layers,
        n_kv_heads: c.num_key_value_heads.or(c.num_attention_heads),
        n_heads: c.num_attention_heads,
        head_dim: c.head_dim,
        d_model: c.hidden_size,
        n_experts: c.num_experts,
        n_experts_used: c.num_experts_per_tok,
        expert_ffn: c.moe_intermediate_size,
        shared_ffn: c.moe_shared_expert_intermediate_size,
    }
}

/// Parâmetros a partir do tamanho do arquivo, a ~4,8 bits por peso.
///
/// É a média das quantizações que as pessoas de fato baixam (Q4_K_M a Q5_K_M)
/// e só serve para escolher a FAIXA da geometria; quem manda no número de
/// camadas é o cabeçalho.
fn params_from_bytes(total_bytes: u64) -> u64 {
    ((total_bytes as f64) * 8.0 / 4.8) as u64
}

#[tauri::command]
pub async fn server_status(state: State<'_, AppState>) -> CmdResult<ServerStatusView> {
    Ok(current_status_view(&state).await)
}

/// A visão de status que o `server_status` devolve, alcançável de dentro do
/// processo (a tela de carga de modelo também precisa dela).
pub(crate) async fn current_status_view(state: &AppState) -> ServerStatusView {
    // Antes de pegar o lock do servidor: a assinatura fala com o cluster.
    let config_stale = config_desatualizada(state).await;
    let prefs = server_prefs(state);
    let (port, lan) = (prefs.port, prefs.lan);
    let guard = state.server.lock().await;
    match guard.as_ref() {
        // connect_url, não base_url: em modo LAN o bind é 0.0.0.0, que não é
        // conectável pela própria UI (e é bloqueado pelo CSP).
        Some(srv) if srv.is_spawned() => ServerStatusView {
            running: true,
            base_url: Some(srv.config().connect_url()),
            port: srv.config().port,
            lan: srv.config().host != "127.0.0.1",
            key_stale: srv.config().api_key != prefs.api_key,
            config_stale,
            engine: motor_em_execucao(state),
            engine_variant: variante_do_exe(&srv.config().exe_path),
        },
        _ => ServerStatusView {
            running: false,
            base_url: None,
            port,
            lan,
            key_stale: false,
            config_stale: false,
            engine: None,
            engine_variant: None,
        },
    }
}

/// A configuração que o próximo boot usaria — para o preview da tela.
///
/// Duas diferenças deliberadas para o boot de verdade: o executável pode não
/// existir ainda (o preview não spawna nada), e a chave de API sai mascarada
/// — o bloco copiável da tela não pode virar vazamento de segredo.
/// Há mudança de configuração que o processo de pé ainda não usa? Parado, ou
/// sem assinatura de boot (subiu por outro caminho), não há o que comparar.
pub(crate) async fn config_desatualizada(state: &AppState) -> bool {
    let no_boot = *state
        .config_no_boot
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match no_boot {
        Some(boot) => boot != crate::commands_flags::assinatura_da_configuracao(state).await,
        None => false,
    }
}

pub(crate) async fn preview_server_config(state: &AppState) -> lr_engine::ServerConfig {
    let prefs = server_prefs(state);
    let exe = active_runtime(state)
        .server_exe
        .unwrap_or_else(|| std::path::PathBuf::from("llama-server"));
    let mut cfg = lr_engine::ServerConfig::new(exe, state.models_dir.clone(), prefs.port);
    if prefs.lan {
        cfg.host = "0.0.0.0".to_string();
    }
    cfg.api_key = prefs.api_key.map(|_| "•••".to_string());
    cfg.models_max = prefs.models_max;
    cfg.parallel = prefs.parallel;
    cfg.models_preset = Some(state.data_dir.join("router-models.ini"));
    let (flags_de_processo, star) = split_global_flags(&prefs.extra_flags);
    cfg.global_ini_extras = star;
    cfg.extra_args = flags_de_processo;
    cfg.extra_args.extend(state.cluster.host_extra_args().await);
    cfg.env_extra = prefs.env_vars;
    cfg
}

#[tauri::command]
pub async fn server_start(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<ServerStatusView> {
    if crate::comparison::active() {
        return Err("engine-busy:benchmark".into());
    }
    start_engine(&app, &state).await
}

pub(crate) async fn start_engine(app: &AppHandle, state: &AppState) -> CmdResult<ServerStatusView> {
    let _studio_gate = crate::studio::GPU_GATE.lock().await;
    if crate::studio::GPU_RESERVED.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(
            "O Studio está usando a GPU. Aguarde o treinamento terminar ou cancele-o.".into(),
        );
    }
    let motor = selected_engine(state);
    let runtime = active_runtime(state);
    let extra = state.cluster.host_extra_args().await;
    let exe = runtime
        .server_exe
        .ok_or("runtime do llama.cpp ainda não instalado")?;

    let ServerPrefs {
        port,
        lan,
        api_key,
        models_max,
        parallel,
        extra_flags,
        env_vars,
    } = server_prefs(state);

    // Os perfis agênticos entram no INI ao subir; a assinatura tem de vê-los,
    // senão a primeira subida com um modelo novo já nasceria "desatualizada".
    crate::commands_tuning::ensure_agent_profiles(state);
    // Fora do lock do servidor: a assinatura fala com o cluster.
    let assinatura = crate::commands_flags::assinatura_da_configuracao(state).await;
    let config_stale_agora = config_desatualizada(state).await;

    // Spawn + instalação no slot acontecem sob o lock; a espera do /health
    // fica FORA dele para não travar server_status/stop/exit por até 30 s.
    let view = {
        let mut guard = state.server.lock().await;
        if let Some(srv) = guard.as_ref()
            && srv.is_spawned()
        {
            return Ok(ServerStatusView {
                running: true,
                base_url: Some(srv.config().connect_url()),
                port: srv.config().port,
                lan: srv.config().host != "127.0.0.1",
                key_stale: srv.config().api_key != api_key,
                config_stale: config_stale_agora,
                engine: motor_em_execucao(state),
                engine_variant: variante_do_exe(&srv.config().exe_path),
            });
        }

        // Um motor por vez na placa: o Strata conta com ela inteira.
        crate::commands_strata::liberar_para_o_llama(app, state).await;
        let gpu_start = crate::gpu_lease::Guard::new("server-start")?;
        let mut cfg = lr_engine::ServerConfig::new(exe, state.models_dir.clone(), port);
        if lan {
            cfg.host = "0.0.0.0".to_string();
        }
        cfg.api_key = api_key;
        cfg.models_max = models_max;
        cfg.parallel = parallel;
        cfg.env_extra = env_vars;

        // --models-dir do llama.cpp não é recursivo; a biblioteca mora em
        // autor/repo/. O INI registra cada GGUF com o nome que a UI já usa,
        // mais `ctx-size`/`fit` quando o usuário fixou a janela de contexto.
        // Modelo sem perfil ganha o agêntico (janela de 32k) ANTES de o
        // preset ser escrito — o INI só é lido no boot, então este é o único
        // momento em que a garantia pode entrar.
        crate::commands_tuning::ensure_agent_profiles(state);
        cfg.models_preset = Some(write_router_preset(state)?);
        // Flags de processo do usuário primeiro; as do cluster por último —
        // no llama.cpp a última ocorrência vence, e a ordem `--rpc` antes de
        // `-dev` é contrato do próprio arg.cpp.
        let (flags_de_processo, star) = split_global_flags(&extra_flags);
        cfg.global_ini_extras = star;
        cfg.extra_args = flags_de_processo;
        cfg.extra_args.extend(extra);

        let mut srv = lr_engine::LlamaServer::new(cfg);
        srv.spawn().map_err(err_str)?;
        if let Some(pid) = srv.pid() {
            state
                .server_pid
                .store(pid, std::sync::atomic::Ordering::SeqCst);
        }

        // Logs do processo → evento `server-log` (baixa frequência, IPC ok).
        let (stdout, stderr) = srv.take_output();
        if let Some(out) = stdout {
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move {
                let mut lines = tokio::io::BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    crate::logs::registrar(crate::logs::SERVIDOR, &line);
                    let _ = app2.emit("server-log", &line);
                }
            });
        }
        if let Some(err) = stderr {
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move {
                let mut lines = tokio::io::BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    crate::logs::registrar(crate::logs::SERVIDOR, &line);
                    let _ = app2.emit("server-log", &line);
                }
            });
        }

        *state.motor_ativo.lock().unwrap_or_else(|e| e.into_inner()) = Some(motor);
        *state
            .config_no_boot
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(assinatura);
        let view = ServerStatusView {
            running: true,
            base_url: Some(srv.config().connect_url()),
            port: srv.config().port,
            lan,
            // Acabou de subir com as prefs de agora: nada pendente.
            key_stale: false,
            config_stale: false,
            engine: Some(motor),
            engine_variant: variante_do_exe(&srv.config().exe_path),
        };
        crate::gpu_lease::acquire("server")?;
        drop(gpu_start);
        *guard = Some(srv);
        view
    };

    // Espera de readiness com aquisições curtas do lock (health responde
    // rápido: conexão recusada enquanto o processo sobe).
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let health = {
            let guard = state.server.lock().await;
            match guard.as_ref() {
                Some(srv) => srv.health().await,
                // server_stop rodou no meio do start.
                None => return Err("servidor foi parado durante a inicialização".to_string()),
            }
        };
        if health == lr_engine::Health::Ready {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            // Desiste: remove e mata o processo que não ficou pronto.
            if let Some(mut srv) = state.server.lock().await.take() {
                srv.stop().await;
            }
            state
                .server_pid
                .store(0, std::sync::atomic::Ordering::SeqCst);
            *state.motor_ativo.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *state
                .config_no_boot
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            let _ = app.emit(
                "server-status",
                &ServerStatusView {
                    running: false,
                    base_url: None,
                    port,
                    lan,
                    key_stale: false,
                    config_stale: false,
                    engine: None,
                    engine_variant: None,
                },
            );
            crate::gpu_lease::release("server");
            return Err("llama-server não respondeu ao /health em 30s".to_string());
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }

    let _ = app.emit("server-status", &view);
    // O conjunto de modelos pode ter mudado; e com o motor de pé o proxy do
    // Jev tem para onde encaminhar.
    crate::commands_jev::esquecer_capacidades(state);
    // O decisor local sobe ANTES do proxy: o proxy nasce já sabendo a URL dele.
    crate::commands_jev::sincronizar_decisor_local(app, state).await;
    crate::commands_jev::sincronizar_shim(app, state).await;
    // Com o motor de pé, a varredura automática pode perguntar quanto cada
    // configuração custa. Vai em segundo plano: a garantia barata do boot já
    // valeu, e o INI só é relido no próximo start de qualquer jeito.
    crate::commands_tuning::spawn_auto_tune(app, state);
    Ok(view)
}

#[tauri::command]
pub async fn server_stop(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    if crate::comparison::active() {
        return Err("engine-busy:benchmark".into());
    }
    stop_engine(&app, &state).await
}

pub(crate) async fn stop_engine(app: &AppHandle, state: &AppState) -> CmdResult<()> {
    // Scrape final best-effort das estatísticas de serviço: os counters do
    // /metrics morrem com o processo, e sem isto até ~30 s de tráfego não
    // coletado se perderiam. Erros são ignorados (o cliente do coletor tem
    // timeout curto) — parar o servidor é o que importa.
    state.serve_stats.scrape_now(state).await;
    // Um único guard para parar E limpar o slot: dois lock() sequenciais
    // abririam janela para um server_start intercalado ser morto em seguida.
    {
        let mut guard = state.server.lock().await;
        if let Some(srv) = guard.as_mut() {
            srv.stop().await;
        }
        *guard = None;
        crate::gpu_lease::release("server");
    }
    state
        .server_pid
        .store(0, std::sync::atomic::Ordering::SeqCst);
    // Sem motor não há para onde encaminhar: o decisor local e o proxy do
    // Jev descem junto.
    crate::commands_jev::sincronizar_decisor_local(app, state).await;
    crate::commands_jev::sincronizar_shim(app, state).await;
    *state.motor_ativo.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // Parado não há o que comparar (e `server_status` não recalcula a assinatura).
    *state
        .config_no_boot
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    let prefs = server_prefs(state);
    let (port, lan) = (prefs.port, prefs.lan);
    let _ = app.emit(
        "server-status",
        &ServerStatusView {
            running: false,
            base_url: None,
            port,
            lan,
            key_stale: false,
            config_stale: false,
            engine: None,
            engine_variant: None,
        },
    );
    Ok(())
}

/// URLs alternativas quando o acesso pela rede está ligado (bind 0.0.0.0):
/// `http://<ip>:<porta>` para cada IPv4 local de verdade da máquina.
///
/// Existe por um caso real: ferramenta rodando no WSL (ou num container) não
/// alcança o `127.0.0.1` do Windows — precisa do IP da máquina na rede. Com o
/// bind em loopback a lista é vazia: não há o que anunciar.
#[tauri::command]
pub async fn server_lan_urls(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    let port = {
        let guard = state.server.lock().await;
        match guard.as_ref() {
            Some(srv)
                if srv.is_spawned()
                    && (srv.config().host == "0.0.0.0" || srv.config().host == "::") =>
            {
                srv.config().port
            }
            _ => return Ok(Vec::new()),
        }
    };
    Ok(lan_urls(port))
}

/// Enumera os IPv4 locais não-loopback e monta as URLs.
///
/// O crate do cluster não expõe enumeração de interfaces (o mDNS dele faz
/// isso por dentro); o `if-addrs` — que o mdns-sd já traz na árvore — é o
/// helper mínimo. Link-local (169.254.x, o APIPA) fica de fora: é sinal de
/// rede sem DHCP, não um endereço que outro aparelho alcance de propósito.
fn lan_urls(port: u16) -> Vec<String> {
    let mut ips: Vec<std::net::Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|iface| match iface.addr.ip() {
            std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => Some(v4),
            _ => None,
        })
        .collect();
    ips.sort_unstable();
    ips.dedup();
    ips.into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect()
}

/// Quem está usando o motor agora — vazio quer dizer "pode derrubar".
///
/// Já apontou execuções do agente e indexação do projeto; esses usuários
/// saíram do app junto com o modo agente, então hoje não há mais nenhum
/// consumidor interno além da própria conversa aberta. A guarda (e o
/// contrato com a interface) fica: um usuário novo do motor entra aqui.
pub(crate) fn engine_busy_with(_state: &AppState) -> Vec<&'static str> {
    Vec::new()
}

/// Situação do motor para a interface decidir o que oferecer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineBusy {
    /// Vazio hoje: nenhum consumidor interno segura o motor.
    pub busy_with: Vec<&'static str>,
}

#[tauri::command]
pub fn server_busy(state: State<'_, AppState>) -> EngineBusy {
    EngineBusy {
        busy_with: engine_busy_with(&state),
    }
}

/// Para e sobe o motor de novo, de uma vez só.
///
/// Existe porque mudar porta, chave, número de conversas simultâneas ou
/// qualquer ajuste por modelo exige reler os argumentos e o INI, que só são
/// lidos no boot. Era feito em dois passos pela tela do chat, sem saber quem
/// mais estava usando o servidor.
///
/// `force` é a saída para quem sabe o que está fazendo: a interface pergunta
/// antes, dizendo quem vai ser interrompido.
#[tauri::command]
pub async fn server_restart(
    app: AppHandle,
    state: State<'_, AppState>,
    force: Option<bool>,
) -> CmdResult<ServerStatusView> {
    if crate::comparison::active() {
        return Err("engine-busy:benchmark".into());
    }
    restart_engine(&app, &state, force.unwrap_or(false)).await
}

/// Gera uma chave de API nova para o servidor local e a grava.
///
/// `sk-local-` + 40 hex do CSPRNG do sistema — o prefixo diz de onde a chave
/// veio quando ela aparecer na configuração de outro app. NÃO reinicia o
/// servidor: a chave gravada só entra em vigor no próximo boot do processo, e
/// é a tela que oferece o "reiniciar agora" dizendo o que será interrompido.
#[tauri::command]
pub fn server_generate_api_key(state: State<'_, AppState>) -> CmdResult<String> {
    let mut bytes = [0u8; 20];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("sem fonte de aleatoriedade do sistema: {e}"))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let chave = format!("sk-local-{hex}");
    state
        .store
        .set_setting("server_api_key", &chave)
        .map_err(err_str)?;
    Ok(chave)
}

/// O reinício de verdade, alcançável de dentro do processo.
///
/// Recebe `&AppState` em vez do `State` do Tauri porque quem mais precisa
/// dele é código que já tem o estado na mão (aplicar uma configuração, por
/// exemplo) e não um comando vindo da tela.
pub(crate) async fn restart_engine(
    app: &AppHandle,
    state: &AppState,
    force: bool,
) -> CmdResult<ServerStatusView> {
    let ocupado = engine_busy_with(state);
    if !ocupado.is_empty() && !force {
        return Err(format!("engine-busy:{}", ocupado.join(",")));
    }
    stop_engine(app, state).await?;
    start_engine(app, state).await
}

/// `GET /props` do servidor em execução: capacidades do chat template.
///
/// É a ÚNICA fonte de verdade sobre suporte a ferramentas — decidir por nome
/// de modelo dá falso positivo (um harness externo trava pedindo tools que o
/// template não sabe renderizar).
///
/// Duas armadilhas do modo Router, ambas tratadas aqui:
///
/// - **Sem dizer o modelo, quem responde é o roteador**, com um payload que
///   parece "modelo sem nenhuma capacidade". Por isso o `model`.
/// - **Perguntar por um modelo o CARREGA.** Uma tela desenhando um selo não
///   pode despejar o modelo em uso, então só perguntamos pelo nome quando ele
///   já está carregado. Quando não está, volta a resposta do roteador — e
///   `describesModel` falso é o que diz à tela "ainda não sei", em vez de
///   "não suporta".
#[tauri::command]
pub async fn server_props(
    state: State<'_, AppState>,
    model: Option<String>,
) -> CmdResult<lr_engine::ServerProps> {
    // O lock sai de cena antes do HTTP: /props pode demorar e o loop de
    // readiness do server_start disputa o mesmo mutex.
    let (url, api_key) = {
        let guard = state.server.lock().await;
        match guard.as_ref() {
            Some(srv) if srv.is_spawned() => {
                (srv.config().connect_url(), srv.config().api_key.clone())
            }
            _ => return Err("servidor não está rodando".to_string()),
        }
    };
    let client = lr_engine::LlamaClient::new(url).with_optional_api_key(api_key);
    let pedido = model.as_deref().map(str::trim).filter(|m| !m.is_empty());
    let carregado = match pedido {
        Some(m) => client
            .loaded_models()
            .await
            .unwrap_or_default()
            .iter()
            .any(|id| id == m)
            .then_some(m),
        None => None,
    };
    client.props_for(carregado).await.map_err(err_str)
}

/// Grava o perfil de carga e reescreve o INI. Campo a campo, ausente = o
/// llama.cpp decide. A etiqueta vira `manual`: editar na mão deixa de ser
/// "recomendado" mesmo que o resto tenha vindo do ajuste automático.
pub(crate) fn save_profile(
    state: &AppState,
    model: &str,
    mut perfil: lr_types::tuning::ModelProfile,
) -> CmdResult<lr_types::tuning::ModelProfile> {
    if crate::comparison::active() {
        return Err("engine-busy:benchmark".into());
    }
    if let Some(ctx) = perfil.ctx {
        perfil.ctx = Some(clamp_ctx(ctx));
    }
    if let Some(n) = perfil.parallel {
        perfil.parallel = Some(n.clamp(1, 64));
    }
    if let Some(n) = perfil.spec_draft_n_max {
        perfil.spec_draft_n_max = Some(n.clamp(1, 16));
    }
    if let Some(n) = perfil.spec_draft_n_min {
        perfil.spec_draft_n_min = Some(n.min(16));
    }
    if let Some(p) = perfil.spec_draft_p_min {
        perfil.spec_draft_p_min = Some(p.clamp(0.0, 1.0));
    }
    perfil.source = lr_types::tuning::ProfileSource::Manual;
    state
        .store
        .set_model_profile(model, &perfil)
        .map_err(err_str)?;
    write_router_preset(state)?;
    Ok(perfil)
}

/// Perfil de carga gravado para um modelo. `null` = nada escolhido.
#[tauri::command]
pub fn model_get_profile(
    state: State<'_, AppState>,
    model: String,
) -> CmdResult<Option<lr_types::tuning::ModelProfile>> {
    let model = model.trim();
    if model.is_empty() {
        return Err("modelo vazio".into());
    }
    Ok(profile_for(&state, model))
}

/// Grava o perfil inteiro (KV cache, MTP, flash attention, janela, …).
///
/// Vale no próximo carregamento. Quem chama decide se reinicia o motor.
#[tauri::command]
pub fn model_set_profile(
    state: State<'_, AppState>,
    model: String,
    profile: lr_types::tuning::ModelProfile,
) -> CmdResult<lr_types::tuning::ModelProfile> {
    let model = model.trim();
    if model.is_empty() {
        return Err("modelo vazio".into());
    }
    save_profile(&state, model, profile)
}

/// Grava a janela de contexto de um modelo e atualiza o INI do Router.
///
/// `null` volta ao automático (`--fit`). A janela só entra em vigor no
/// próximo carregamento do modelo (reinício do servidor, se já estiver no ar).
#[tauri::command]
pub fn model_set_ctx(
    state: State<'_, AppState>,
    model: String,
    ctx_len: Option<u32>,
) -> CmdResult<Option<u32>> {
    let model = model.trim();
    if model.is_empty() {
        return Err("modelo vazio".into());
    }
    let mut perfil = profile_for(&state, model).unwrap_or_default();
    perfil.ctx = ctx_len.map(clamp_ctx);
    Ok(save_profile(&state, model, perfil)?.ctx)
}

// ---------------------------------------------------------------- chats ---

#[tauri::command]
pub fn chats_list(state: State<'_, AppState>) -> CmdResult<Vec<lr_store::ChatRow>> {
    state.store.list_chats().map_err(err_str)
}

#[tauri::command]
pub fn chat_create(
    state: State<'_, AppState>,
    title: String,
    model_id: Option<String>,
) -> CmdResult<i64> {
    state
        .store
        .create_chat(&title, model_id.as_deref())
        .map_err(err_str)
}

#[tauri::command]
pub fn chat_delete(state: State<'_, AppState>, chat_id: i64) -> CmdResult<()> {
    state.store.delete_chat(chat_id).map_err(err_str)
}

#[tauri::command]
pub fn chat_rename(state: State<'_, AppState>, chat_id: i64, title: String) -> CmdResult<()> {
    state.store.rename_chat(chat_id, &title).map_err(err_str)
}

/// Lembra qual modelo a conversa estava usando (o seletor troca no meio).
#[tauri::command]
pub fn chat_set_model(state: State<'_, AppState>, chat_id: i64, model_id: String) -> CmdResult<()> {
    state
        .store
        .set_chat_model(chat_id, &model_id)
        .map_err(err_str)
}

#[tauri::command]
pub fn chat_set_params(
    state: State<'_, AppState>,
    chat_id: i64,
    params_json: String,
) -> CmdResult<()> {
    state
        .store
        .set_chat_params(chat_id, &params_json)
        .map_err(err_str)
}

#[tauri::command]
pub fn messages_list(
    state: State<'_, AppState>,
    chat_id: i64,
) -> CmdResult<Vec<lr_store::MessageRow>> {
    state.store.list_messages(chat_id).map_err(err_str)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn message_add(
    state: State<'_, AppState>,
    chat_id: i64,
    role: String,
    content: String,
    tokens_per_sec: Option<f64>,
    gen_tokens: Option<i64>,
    gen_ms: Option<i64>,
    model: Option<String>,
    metrics: Option<lr_store::GenerationMetrics>,
) -> CmdResult<i64> {
    // A configuração não vem da tela: ela é lida aqui, do que está gravado
    // para este modelo. Assim o carimbo nunca discorda do que o motor
    // recebeu — e os tokens/s que já gravávamos passam a ter a que
    // configuração pertencem.
    let modelo = model.as_deref().map(str::trim).filter(|m| !m.is_empty());
    let chave = modelo
        .and_then(|m| profile_for(&state, m))
        .and_then(|p| p.key());

    state
        .store
        .add_message_with_metrics(
            chat_id,
            &role,
            &content,
            tokens_per_sec,
            gen_tokens,
            gen_ms,
            modelo,
            chave.as_deref(),
            metrics.as_ref().map(|m| m.run_id.as_str()),
            metrics.as_ref(),
        )
        .map_err(err_str)
}

#[tauri::command]
pub fn message_delete(state: State<'_, AppState>, message_id: i64) -> CmdResult<()> {
    state.store.delete_message(message_id).map_err(err_str)
}

#[tauri::command]
pub fn message_update(
    state: State<'_, AppState>,
    message_id: i64,
    content: String,
) -> CmdResult<()> {
    state
        .store
        .update_message_content(message_id, &content)
        .map_err(err_str)
}

// -------------------------------------------------------------- presets ---

#[tauri::command]
pub fn presets_list(state: State<'_, AppState>) -> CmdResult<Vec<lr_store::PresetRow>> {
    state.store.list_presets().map_err(err_str)
}

#[tauri::command]
pub fn preset_save(state: State<'_, AppState>, name: String, json: String) -> CmdResult<i64> {
    state.store.save_preset(&name, &json).map_err(err_str)
}

#[tauri::command]
pub fn preset_delete(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    state.store.delete_preset(id).map_err(err_str)
}

// ------------------------------------------------------------- settings ---

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>, key: String) -> CmdResult<Option<String>> {
    state.store.get_setting(&key).map_err(err_str)
}

#[tauri::command]
pub async fn settings_set(state: State<'_, AppState>, key: String, value: String) -> CmdResult<()> {
    if crate::comparison::active() && key.starts_with("server_") {
        return Err("engine-busy:benchmark".into());
    }
    state.store.set_setting(&key, &value).map_err(err_str)?;
    if key == "hf_token" {
        let token = (!value.is_empty()).then_some(value);
        *state.hf.lock().await = lr_models::HfClient::new(token);
    }
    Ok(())
}

// ----------------------------------------------------------- workspace ---

#[tauri::command]
pub async fn workspace_pick(window: tauri::WebviewWindow) -> CmdResult<Option<String>> {
    Ok(crate::workspace::pick_folder(Some(window)).await)
}

#[tauri::command]
pub fn workspace_list(
    app: AppHandle,
    root: String,
) -> CmdResult<Vec<crate::workspace::WorkspaceFile>> {
    // Libera a pasta para o protocolo `asset:` antes de devolver a lista.
    //
    // É o que faz a prévia (iframe/img) conseguir abrir o arquivo: sem isto o
    // `convertFileSrc` monta uma URL que o WebView recusa, e a prévia aparece
    // como a página de erro do navegador — nada indica que o problema é
    // permissão. Aqui é o ponto certo porque toda abertura da pasta passa por
    // este comando, inclusive quando ela é restaurada de uma conversa antiga.
    //
    // O escopo é a pasta que a PESSOA escolheu, não o disco: o protocolo
    // asset não serve nada fora do que for permitido aqui.
    if let Err(e) = tauri::Manager::asset_protocol_scope(&app).allow_directory(&root, true) {
        log::warn!("prévia sem acesso a {root}: {e}");
    }
    crate::workspace::list_files(&root).map_err(err_str)
}

#[tauri::command]
pub fn workspace_read(root: String, rel: String) -> CmdResult<String> {
    crate::workspace::read_file(&root, &rel).map_err(err_str)
}

#[tauri::command]
pub fn workspace_write(root: String, rel: String, content: String) -> CmdResult<()> {
    crate::workspace::write_file(&root, &rel, &content).map_err(err_str)
}

#[tauri::command]
pub fn workspace_reveal(root: String, rel: Option<String>) -> CmdResult<()> {
    crate::workspace::reveal(&root, rel.as_deref()).map_err(err_str)
}

#[cfg(test)]
mod testes_motor {
    use super::motor_de_medicao;
    use lr_types::tuning::EngineSource;

    /// Medir é abrir o arquivo. Quem não exige a PrismML mede no oficial;
    /// quem exige e não a tem recebe o erro que a tela vira botão, nunca
    /// uma medição no motor errado.
    #[test]
    fn measuring_uses_the_engine_that_can_open_the_file() {
        assert_eq!(motor_de_medicao(false, false), Ok(EngineSource::Official));
        assert_eq!(motor_de_medicao(false, true), Ok(EngineSource::Official));
        assert_eq!(motor_de_medicao(true, true), Ok(EngineSource::Prism));
        assert_eq!(
            motor_de_medicao(true, false),
            Err("optimization-prism-required")
        );
    }
}

#[cfg(test)]
mod testes_selo {
    use super::selo_da_lista;
    use lr_advisor::{FitVerdict, MemoryBudget};

    #[test]
    fn a_lista_so_mostra_os_extremos() {
        let gb = 1u64 << 30;
        // Uma RTX 3090 com 64 GB de RAM.
        let maquina = MemoryBudget {
            vram_bytes: 24 * gb,
            ram_bytes: 64 * gb,
            unified: false,
        };
        assert!(matches!(
            selo_da_lista(&maquina, Some(8_000_000_000)),
            Some(FitVerdict::FullGpu { .. })
        ));
        assert!(matches!(
            selo_da_lista(&maquina, Some(400_000_000_000)),
            Some(FitVerdict::WontFit)
        ));
        // Um 70B cabe dividido (ou seria MoE): sem selo, o detalhe responde.
        assert_eq!(selo_da_lista(&maquina, Some(70_000_000_000)), None);
        assert_eq!(selo_da_lista(&maquina, None), None);
        assert_eq!(selo_da_lista(&maquina, Some(0)), None);
    }
}

#[cfg(test)]
mod testes_espaco {
    use super::falta_espaco;

    #[test]
    fn o_download_so_comeca_se_couber_com_os_outros_e_a_folga() {
        let gb = 1u64 << 30;
        assert_eq!(falta_espaco(0, 50 * gb, 0), None, "nada a baixar");
        assert_eq!(falta_espaco(10 * gb, 0, 12 * gb), None);
        assert_eq!(
            falta_espaco(10 * gb, 0, 10 * gb + 1),
            Some(11 * gb),
            "sem a folga não cabe"
        );
        assert_eq!(
            falta_espaco(10 * gb, 5 * gb, 12 * gb),
            Some(16 * gb),
            "os outros downloads contam"
        );
    }
}
