//! Comandos dos terminais embutidos (tela do OwCLI).
//!
//! O processo e os bytes são do `lr_pty`; aqui fica a ponte com a webview:
//!
//! - a saída vai por um `Channel` com bytes crus (`InvokeResponseBody::Raw`) —
//!   nunca `Channel<Vec<u8>>`, que o serde transformaria num array JSON de
//!   números. Cada mensagem é `[offset: u64 LE][truncado: u8][dados]`;
//! - título, pasta, "precisa de você" e saída vão pelo evento `terminal`
//!   (emitido pelo `AppState`), que a lista de sessões escuta mesmo com a
//!   tela fechada;
//! - todo comando é `async`: um comando síncrono roda na thread principal, e
//!   escrever num pseudoterminal cheio pode esperar.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

/// A tela que recebe a saída de uma sessão.
struct CanalDaTela(Channel<InvokeResponseBody>);

impl lr_pty::Destino for CanalDaTela {
    fn enviar(&self, bloco: lr_pty::Bloco) -> bool {
        let mut msg = Vec::with_capacity(9 + bloco.dados.len());
        msg.extend_from_slice(&bloco.offset.to_le_bytes());
        msg.push(u8::from(bloco.truncado));
        msg.extend_from_slice(&bloco.dados);
        self.0.send(InvokeResponseBody::Raw(msg)).is_ok()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeShell {
    /// Pasta inicial; sem ela, a pasta pessoal.
    pub pasta: Option<String>,
    pub colunas: u16,
    pub linhas: u16,
}

/// O shell de quem usa a máquina, como login shell: é o perfil que põe o
/// Homebrew, o nvm e o pyenv no `PATH`.
#[cfg(unix)]
fn shell_padrao() -> (OsString, Vec<OsString>) {
    let shell = lr_proc::host_var("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| OsString::from("/bin/bash"));
    (shell, vec![OsString::from("-l")])
}

/// PowerShell 7, senão o do Windows, senão o cmd.
#[cfg(windows)]
fn shell_padrao() -> (OsString, Vec<OsString>) {
    let caminhos = lr_proc::host_var("PATH").unwrap_or_default();
    for exe in ["pwsh.exe", "powershell.exe"] {
        if std::env::split_paths(&caminhos).any(|dir| dir.join(exe).is_file()) {
            return (OsString::from(exe), vec![OsString::from("-NoLogo")]);
        }
    }
    (OsString::from("cmd.exe"), Vec::new())
}

fn nome_do_programa(programa: &OsString) -> String {
    let caminho = PathBuf::from(programa);
    caminho
        .file_stem()
        .unwrap_or(caminho.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn pasta_ou_pessoal(app: &AppHandle, pasta: Option<String>) -> CmdResult<PathBuf> {
    match pasta.filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            let p = PathBuf::from(p);
            if p.is_dir() {
                Ok(p)
            } else {
                Err(format!("a pasta {} não existe", p.display()))
            }
        }
        None => app.path().home_dir().map_err(|e| e.to_string()),
    }
}

// ------------------------------------------------- a pasta do agente ---
//
// O agente escreve na pasta em que abre (`--sandbox workspace-write`). Sem
// pasta escolhida, abrir na pasta pessoal dava a ele a pasta pessoal inteira;
// agora cada conversa avulsa ganha uma pasta só dela, `~/OwCLI/<id>`. Os
// projetos moram em `~/OwCLI/projetos/<nome>`, que nunca casa com o id.

/// A raiz das pastas do agente: `~/OwCLI`. Num build de desenvolvimento,
/// `OW_OWCLI_RAIZ` a troca por uma pasta de teste; no app publicado, não.
pub fn raiz_owcli(app: &AppHandle) -> CmdResult<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(v) = std::env::var_os("OW_OWCLI_RAIZ").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(v));
    }
    app.path()
        .home_dir()
        .map(|h| h.join("OwCLI"))
        .map_err(|e| format!("sem pasta pessoal: {e}"))
}

/// O dia e a hora (UTC) de um instante, como `AAAAMMDD-HHMMSS`. A conta é a
/// do calendário civil (dias desde 1970 → ano, mês, dia), sem crate de datas.
fn carimbo(segundos: u64) -> String {
    let dias = (segundos / 86_400) as i64;
    let resto = segundos % 86_400;
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{ano:04}{mes:02}{dia:02}-{:02}{:02}{:02}",
        resto / 3_600,
        resto / 60 % 60,
        resto % 60
    )
}

/// Um id novo de pasta avulsa: `AAAAMMDD-HHMMSS-xxxx` (4 hex aleatórios).
/// Legível, ordena por data e não colide com `projetos`.
fn novo_id_de_pasta() -> CmdResult<String> {
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut sorte = [0u8; 2];
    getrandom::fill(&mut sorte).map_err(|e| e.to_string())?;
    Ok(format!(
        "{}-{:02x}{:02x}",
        carimbo(agora),
        sorte[0],
        sorte[1]
    ))
}

/// O nome tem a forma exata do id de pasta avulsa.
fn eh_id_de_pasta(nome: &str) -> bool {
    let b = nome.as_bytes();
    b.len() == 20
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && b[16..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// Dois caminhos (já canônicos) apontam para a mesma pasta. No Windows a
/// caixa não conta.
pub fn mesma_pasta(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// `caminho` é uma pasta avulsa do agente: filha direta da `raiz`, com o nome
/// no formato do id. É a ÚNICA porta para o app apagar uma pasta, então
/// recusa o que pode enganar: `..` ou `.` no caminho, a própria pasta ser um
/// link (ou junção), e um pai que só parece a raiz (os dois são
/// canonicalizados, o que também resolve a caixa no Windows). A pasta pode
/// não existir mais (retomar uma conversa cuja pasta sumiu); a raiz, não.
pub fn eh_pasta_avulsa(raiz: &Path, caminho: &Path) -> bool {
    use std::path::Component;
    if caminho
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    let Some(nome) = caminho.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !eh_id_de_pasta(nome) {
        return false;
    }
    match std::fs::symlink_metadata(caminho) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => return false,
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return false,
    }
    let (Some(pai), Ok(raiz)) = (caminho.parent(), std::fs::canonicalize(raiz)) else {
        return false;
    };
    std::fs::canonicalize(pai).is_ok_and(|pai| mesma_pasta(&pai, &raiz))
}

/// A pasta em que o agente abre.
///
/// - Sem pasta: uma pasta avulsa nova em `raiz`, só desta conversa.
/// - Com pasta que existe: ela mesma.
/// - Retomando uma conversa cuja pasta sumiu: se era avulsa, o app a recria;
///   senão, um erro que diz o que fazer. Nunca a pasta pessoal.
pub fn pasta_do_agente(raiz: &Path, pasta: Option<String>, retomar: bool) -> CmdResult<PathBuf> {
    let Some(p) = pasta.filter(|p| !p.trim().is_empty()).map(PathBuf::from) else {
        return criar_pasta_avulsa(raiz);
    };
    // Só caminho completo: um `/home/ana/x` vindo do Linux, no Windows,
    // seria lido a partir do disco atual (`C:\home\ana\x`).
    if p.is_absolute() && p.is_dir() {
        return Ok(p);
    }
    if !retomar {
        return Err(format!("a pasta {} não existe", p.display()));
    }
    if eh_pasta_avulsa_ou_raiz_ausente(raiz, &p) {
        std::fs::create_dir_all(raiz).map_err(|e| format!("{}: {e}", raiz.display()))?;
        match std::fs::create_dir(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
        // Depois de criada, a pasta tem de continuar passando na porta.
        if eh_pasta_avulsa(raiz, &p) {
            return Ok(p);
        }
    }
    Err(format!(
        "owcli-pasta-sumiu: a pasta {} não existe mais; recrie-a ou exclua a conversa.",
        p.display()
    ))
}

/// A regra de `eh_pasta_avulsa` também quando a raiz inteira sumiu (alguém
/// apagou `~/OwCLI`): aí não há o que canonicalizar, e vale a forma do
/// caminho — o pai é a raiz, letra por letra, e o nome é um id.
fn eh_pasta_avulsa_ou_raiz_ausente(raiz: &Path, caminho: &Path) -> bool {
    if raiz.exists() {
        return eh_pasta_avulsa(raiz, caminho);
    }
    use std::path::Component;
    !caminho
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        && caminho
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(eh_id_de_pasta)
        && caminho.parent().is_some_and(|pai| mesma_pasta(pai, raiz))
}

fn criar_pasta_avulsa(raiz: &Path) -> CmdResult<PathBuf> {
    std::fs::create_dir_all(raiz).map_err(|e| format!("{}: {e}", raiz.display()))?;
    // `create_dir` falha se a pasta já existe: duas abas no mesmo segundo
    // nunca dividem a pasta.
    for _ in 0..8 {
        let p = raiz.join(novo_id_de_pasta()?);
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Err("não foi possível criar a pasta da conversa".to_string())
}

/// Apaga `pasta` se for avulsa, estiver vazia e nenhuma aba viva do agente
/// estiver nela. `remove_dir` só apaga pasta vazia, então o que tiver
/// qualquer coisa dentro fica. Uma conversa que rodou nela e não escreveu
/// nada também a perde, e tudo bem: ao continuar, o app recria a avulsa.
pub fn apagar_avulsa_vazia(raiz: &Path, pasta: &Path, em_uso: &[PathBuf]) -> bool {
    let canonica = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    eh_pasta_avulsa(raiz, pasta)
        && !em_uso
            .iter()
            .any(|u| mesma_pasta(&canonica(u), &canonica(pasta)))
        && std::fs::remove_dir(pasta).is_ok()
}

/// As pastas das abas vivas do agente.
fn pastas_em_uso(gerente: &lr_pty::Gerente) -> Vec<PathBuf> {
    let vivas: Vec<lr_pty::SessaoId> = gerente
        .listar()
        .into_iter()
        .filter(|r| r.viva && r.tipo == lr_pty::Tipo::OwCli)
        .map(|r| r.id)
        .collect();
    lancamentos()
        .iter()
        .filter(|(id, _)| vivas.contains(id))
        .map(|(_, l)| l.pasta.clone())
        .collect()
}

/// As avulsas vazias em `raiz` que nenhuma aba usa, mais velhas que
/// `idade`: as que sobraram de abas abertas e fechadas sem conversa (a
/// conversa só é gravada na primeira mensagem), ou de um app que fechou com
/// elas abertas. A idade poupa a avulsa que uma aba acabou de criar e ainda
/// não registrou.
fn varrer_avulsas_vazias(raiz: &Path, em_uso: &[PathBuf], idade: std::time::Duration) -> usize {
    let Ok(entradas) = std::fs::read_dir(raiz) else {
        return 0;
    };
    entradas
        .flatten()
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d >= idade)
        })
        .filter(|e| apagar_avulsa_vazia(raiz, &e.path(), em_uso))
        .count()
}

/// No arranque (e quando a webview recarrega): a faxina das avulsas vazias.
pub async fn limpar_avulsas_vazias(app: &AppHandle) {
    let Ok(raiz) = raiz_owcli(app) else {
        return;
    };
    let gerente = app.state::<AppState>().terminais.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        varrer_avulsas_vazias(&raiz, &pastas_em_uso(&gerente), IDADE_DA_FAXINA)
    })
    .await;
}

/// A avulsa mais nova que isto fica na faxina do arranque.
const IDADE_DA_FAXINA: std::time::Duration = std::time::Duration::from_secs(60);
/// O fechar de uma aba não espera o processo; a pasta vazia sai depois.
const ESPERA_PARA_APAGAR: std::time::Duration = std::time::Duration::from_secs(3);

#[tauri::command]
pub async fn terminal_abrir_shell(
    app: AppHandle,
    state: State<'_, AppState>,
    pedido: PedidoDeShell,
) -> CmdResult<lr_pty::SessaoId> {
    let pasta = pasta_ou_pessoal(&app, pedido.pasta)?;
    let (programa, args) = shell_padrao();
    let titulo = nome_do_programa(&programa);
    let gerente = state.terminais.clone();
    tauri::async_runtime::spawn_blocking(move || {
        gerente.abrir(lr_pty::Pedido {
            programa,
            args,
            pasta,
            env: vec![
                ("TERM_PROGRAM".into(), "OpenWeights".into()),
                (
                    "TERM_PROGRAM_VERSION".into(),
                    env!("CARGO_PKG_VERSION").into(),
                ),
            ],
            colunas: pedido.colunas,
            linhas: pedido.linhas,
            titulo,
            tipo: lr_pty::Tipo::Shell,
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("não foi possível abrir o terminal: {e}"))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeOwcli {
    /// A pasta do projeto ou da conversa retomada; sem ela, uma pasta avulsa
    /// nova em `~/OwCLI`.
    pub pasta: Option<String>,
    pub colunas: u16,
    pub linhas: u16,
    /// `on-request` (padrão), `untrusted` ou `never`.
    pub aprovacao: Option<String>,
    /// `workspace-write` (padrão), `read-only` ou `danger-full-access`.
    pub sandbox: Option<String>,
    /// Id de uma conversa gravada para continuar (`owcli resume <id>`).
    pub retomar: Option<String>,
    /// O modelo, com o prefixo da fonte (`local:…`). Sem ele, vale o da
    /// config do OwCLI ou o padrão do app.
    pub modelo: Option<String>,
}

/// Abre o agente OwCLI numa sessão: liga o gateway e o `openweights.json`
/// (primeira vez) e sobe a TUI na pasta escolhida — nova, ou continuando uma
/// conversa gravada.
#[tauri::command]
pub async fn terminal_abrir_owcli(
    app: AppHandle,
    state: State<'_, AppState>,
    pedido: PedidoDeOwcli,
) -> CmdResult<lr_pty::SessaoId> {
    let exe = crate::commands_owcli::binario(&state.data_dir)?;
    crate::commands_owcli::ativar(&app).await;
    let casa = crate::commands_owcli::casa(&app).ok_or("sem pasta pessoal")?;
    let retomar = match pedido.retomar {
        Some(id) if crate::owcli_historico::id_valido(&id) => Some(id),
        Some(_) => return Err("conversa inválida".to_string()),
        None => None,
    };
    // Sem pasta, uma pasta avulsa só desta conversa. A pasta de uma conversa
    // antiga pode ter sumido: a avulsa é recriada, a outra dá erro — nunca a
    // pasta pessoal, onde o agente poderia escrever em tudo.
    let raiz = raiz_owcli(&app)?;
    let sem_pasta = pedido.pasta.as_deref().is_none_or(|p| p.trim().is_empty());
    let pasta = pasta_do_agente(&raiz, pedido.pasta, retomar.is_some())?;
    // A avulsa que acabou de nascer some se a aba não abrir.
    let criada = sem_pasta.then(|| pasta.clone());
    let aprovacao = match pedido.aprovacao.as_deref() {
        Some(a @ ("untrusted" | "never" | "on-request")) => a.to_string(),
        _ => "on-request".to_string(),
    };
    let sandbox = match pedido.sandbox.as_deref() {
        Some(s @ ("read-only" | "danger-full-access" | "workspace-write")) => s.to_string(),
        _ => "workspace-write".to_string(),
    };
    let modelo = match pedido.modelo {
        Some(m) if crate::commands_owcli::modelo_valido(&m) => Some(m),
        Some(_) => return Err("modelo inválido".to_string()),
        None => None,
    };
    let lancamento = Lancamento {
        retomada: retomar.clone(),
        pasta: pasta.clone(),
    };
    let args = argumentos_do_agente(retomar, modelo, &pasta, &aprovacao, &sandbox);
    // Ninguém mais abre os bancos da casa enquanto esta aba os abre (ver
    // `owcli_casa`): a vez fica com ela por uns segundos depois de subir.
    let vez = crate::owcli_casa::abertura().await;
    let gerente = state.terminais.clone();
    let id = tauri::async_runtime::spawn_blocking(move || {
        gerente.abrir(lr_pty::Pedido {
            programa: exe.into_os_string(),
            args,
            pasta,
            env: vec![
                // A casa explícita também faz um build de desenvolvimento
                // (binário `codex`) entrar no modo OwCLI.
                ("OWCLI_HOME".into(), casa.into_os_string()),
                ("TERM_PROGRAM".into(), "OpenWeights".into()),
                // O xterm.js não fala o protocolo de teclado do kitty; sem
                // isto a TUI espera a resposta da sondagem na abertura.
                ("CODEX_TUI_DISABLE_KEYBOARD_ENHANCEMENT".into(), "1".into()),
            ],
            colunas: pedido.colunas,
            linhas: pedido.linhas,
            titulo: "OwCLI".to_string(),
            tipo: lr_pty::Tipo::OwCli,
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r.map_err(|e| format!("não foi possível abrir o OwCLI: {e}")));
    let id = match id {
        Ok(id) => id,
        Err(e) => {
            if let Some(p) = criada {
                let _ = std::fs::remove_dir(p);
            }
            return Err(e);
        }
    };
    crate::owcli_casa::soltar_depois(vez);
    lancamentos().insert(id, lancamento);
    Ok(id)
}

// --------------------------------------------- as conversas abertas ---
//
// Excluir uma conversa com a aba dela aberta apagaria o arquivo que o agente
// ainda está escrevendo (e talvez a pasta em que ele trabalha). O `lr_pty`
// não sabe o que roda em cada aba; o que importa fica guardado aqui, no
// lançamento.

/// O que uma aba do agente abriu.
#[derive(Debug, Clone)]
struct Lancamento {
    /// A conversa retomada (`owcli resume <id>`), se foi o caso.
    retomada: Option<String>,
    pasta: PathBuf,
}

fn lancamentos()
-> std::sync::MutexGuard<'static, std::collections::HashMap<lr_pty::SessaoId, Lancamento>> {
    static MAPA: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<lr_pty::SessaoId, Lancamento>>,
    > = std::sync::OnceLock::new();
    MAPA.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Uma aba viva do agente pode estar escrevendo na conversa `id`? Ver
/// [`alguma_aba_escreve`].
pub fn conversa_aberta(
    gerente: &lr_pty::Gerente,
    raiz: &Path,
    id: &str,
    origem: &crate::owcli_historico::Origem,
) -> bool {
    let todas = gerente.listar();
    let mut mapa = lancamentos();
    // As abas que saíram da lista não voltam: o mapa não cresce para sempre.
    mapa.retain(|sessao, _| todas.iter().any(|r| r.id == *sessao));
    let abas: Vec<(u64, &Lancamento)> = todas
        .iter()
        .filter(|r| r.viva && r.tipo == lr_pty::Tipo::OwCli)
        .filter_map(|r| mapa.get(&r.id).map(|l| (r.criada_em_ms, l)))
        .collect();
    alguma_aba_escreve(&abas, raiz, id, origem)
}

/// Alguma das abas (`(aberta em ms, lançamento)`) pode estar escrevendo na
/// conversa `id`, que nasceu em `origem.pasta` no instante
/// `origem.criada_em`:
///
/// - a aba retomou essa conversa;
/// - a aba está na mesma pasta avulsa (cada avulsa é de uma sessão só);
/// - a aba está na mesma pasta e começou antes de a conversa nascer — é a
///   conversa nova dela, ou uma que ela abriu com `/new`.
///
/// Uma conversa mais velha que a aba passou a escrever pelo `/resume` da TUI
/// escapa daqui (o app não vê a troca). Quem a protege é a trava de escrita
/// do próprio OwCLI: o `thread/archive` e o `thread/delete` recusam a
/// conversa com escritor vivo ("already has an active writer"), antes de
/// mexer em qualquer arquivo, e o app traduz isso para `owcli-aba-aberta`.
fn alguma_aba_escreve(
    abas: &[(u64, &Lancamento)],
    raiz: &Path,
    id: &str,
    origem: &crate::owcli_historico::Origem,
) -> bool {
    let pasta = Path::new(&origem.pasta);
    let canonica = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let avulsa = eh_pasta_avulsa(raiz, pasta);
    abas.iter().any(|(aberta_em_ms, l)| {
        if l.retomada.as_deref() == Some(id) {
            return true;
        }
        if origem.pasta.is_empty() || !mesma_pasta(&canonica(&l.pasta), &canonica(pasta)) {
            return false;
        }
        // Folga de alguns segundos: o relógio da conversa é em segundos.
        avulsa || origem.criada_em + 5 >= (*aberta_em_ms / 1000) as i64
    })
}

/// A linha de comando do agente numa aba. O `-c` vem antes de tudo (inclusive
/// de `resume`): é opção global.
///
/// `show_raw_agent_reasoning`: os modelos locais pensam antes de responder, às
/// vezes por minutos, e sem isto a TUI só diz "Working". Com ele, o raciocínio
/// aparece à medida que o modelo o escreve — o llama-server manda esses
/// eventos (`response.reasoning_text.delta`) e o agente já sabe mostrá-los.
fn argumentos_do_agente(
    retomar: Option<String>,
    modelo: Option<String>,
    pasta: &std::path::Path,
    aprovacao: &str,
    sandbox: &str,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-c".into(), "show_raw_agent_reasoning=true".into()];
    if let Some(id) = retomar {
        args.extend(["resume".into(), id.into()]);
    }
    if let Some(m) = modelo {
        args.extend(["--model".into(), m.into()]);
    }
    args.extend::<[OsString; 6]>([
        "--cd".into(),
        pasta.as_os_str().to_owned(),
        "--ask-for-approval".into(),
        aprovacao.into(),
        "--sandbox".into(),
        sandbox.into(),
    ]);
    args
}

/// Liga a tela à sessão a partir do byte `desde` (`None`: tudo o que o anel
/// guarda). `false` se a sessão não existe mais.
#[tauri::command]
pub async fn terminal_anexar(
    state: State<'_, AppState>,
    id: lr_pty::SessaoId,
    desde: Option<u64>,
    canal: Channel<InvokeResponseBody>,
) -> CmdResult<bool> {
    Ok(state
        .terminais
        .anexar(id, desde, Box::new(CanalDaTela(canal))))
}

#[tauri::command]
pub async fn terminal_desanexar(state: State<'_, AppState>, id: lr_pty::SessaoId) -> CmdResult<()> {
    state.terminais.desanexar(id);
    Ok(())
}

#[tauri::command]
pub async fn terminal_escrever(
    state: State<'_, AppState>,
    id: lr_pty::SessaoId,
    dados: String,
) -> CmdResult<()> {
    let gerente = state.terminais.clone();
    tauri::async_runtime::spawn_blocking(move || gerente.escrever(id, dados.as_bytes()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn terminal_redimensionar(
    state: State<'_, AppState>,
    id: lr_pty::SessaoId,
    colunas: u16,
    linhas: u16,
) -> CmdResult<()> {
    state.terminais.redimensionar(id, colunas, linhas);
    Ok(())
}

/// A tela desenhou até o byte `ate` (controle de fluxo).
#[tauri::command]
pub async fn terminal_confirmar(
    state: State<'_, AppState>,
    id: lr_pty::SessaoId,
    ate: u64,
) -> CmdResult<()> {
    state.terminais.confirmar(id, ate);
    Ok(())
}

/// Fecha a aba. A do agente leva a pasta avulsa dela se ficou vazia (aberta
/// e fechada sem nada escrito), depois de o processo ter tempo de sair.
#[tauri::command]
pub async fn terminal_fechar(
    app: AppHandle,
    state: State<'_, AppState>,
    id: lr_pty::SessaoId,
) -> CmdResult<()> {
    let pasta = lancamentos().get(&id).map(|l| l.pasta.clone());
    state.terminais.fechar(id);
    if let (Some(pasta), Ok(raiz)) = (pasta, raiz_owcli(&app)) {
        let gerente = state.terminais.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(ESPERA_PARA_APAGAR).await;
            let _ = tauri::async_runtime::spawn_blocking(move || {
                apagar_avulsa_vazia(&raiz, &pasta, &pastas_em_uso(&gerente))
            })
            .await;
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn terminal_visto(state: State<'_, AppState>, id: lr_pty::SessaoId) -> CmdResult<()> {
    state.terminais.visto(id);
    Ok(())
}

#[tauri::command]
pub async fn terminal_listar(state: State<'_, AppState>) -> CmdResult<Vec<lr_pty::Resumo>> {
    Ok(state.terminais.listar())
}

// ------------------------------------------------- área de transferência ---

/// A área de transferência do sistema, para copiar e colar nos terminais.
///
/// No WebKitGTK a API do navegador não é confiável para ler, e colar num
/// terminal é ler. A instância fica viva: no X11 quem copiou continua dono do
/// conteúdo e tem de estar lá para entregá-lo a quem colar.
fn area_de_transferencia() -> CmdResult<std::sync::MutexGuard<'static, arboard::Clipboard>> {
    static AREA: std::sync::OnceLock<Result<std::sync::Mutex<arboard::Clipboard>, String>> =
        std::sync::OnceLock::new();
    let area = AREA
        .get_or_init(|| {
            arboard::Clipboard::new()
                .map(std::sync::Mutex::new)
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| format!("área de transferência indisponível: {e}"))?;
    Ok(area.lock().unwrap_or_else(|e| e.into_inner()))
}

#[tauri::command]
pub async fn area_de_transferencia_ler() -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(|| {
        // Vazia ou com imagem: nada a colar, não é erro.
        Ok(area_de_transferencia()?.get_text().unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn area_de_transferencia_escrever(texto: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        area_de_transferencia()?
            .set_text(texto)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod testes_do_agente {
    use super::argumentos_do_agente;
    use std::path::Path;

    fn texto(v: Vec<std::ffi::OsString>) -> Vec<String> {
        v.into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn o_agente_abre_mostrando_o_raciocinio_antes_de_qualquer_subcomando() {
        let a = texto(argumentos_do_agente(
            Some("019a-x".into()),
            Some("local:m.gguf".into()),
            Path::new("/p"),
            "on-request",
            "workspace-write",
        ));
        assert_eq!(
            &a[..4],
            ["-c", "show_raw_agent_reasoning=true", "resume", "019a-x"]
        );
        assert!(a.windows(2).any(|w| w == ["--model", "local:m.gguf"]));
        assert!(a.windows(2).any(|w| w == ["--cd", "/p"]));
        assert!(a.windows(2).any(|w| w == ["--sandbox", "workspace-write"]));
    }

    #[test]
    fn sem_retomar_nem_modelo_so_o_essencial() {
        let a = texto(argumentos_do_agente(
            None,
            None,
            Path::new("/p"),
            "never",
            "read-only",
        ));
        assert_eq!(&a[..2], ["-c", "show_raw_agent_reasoning=true"]);
        assert!(!a.contains(&"resume".to_string()) && !a.contains(&"--model".to_string()));
    }
}

#[cfg(test)]
mod testes_da_pasta {
    use super::*;

    /// Uma pasta de teste só deste teste, apagada no fim.
    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "ow-pasta-{nome}-{}-{}",
                std::process::id(),
                novo_id_de_pasta().unwrap()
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
    fn o_carimbo_e_o_calendario_civil_em_utc() {
        assert_eq!(carimbo(0), "19700101-000000");
        // 2024-02-29 23:59:59 UTC: ano bissexto.
        assert_eq!(carimbo(1_709_251_199), "20240229-235959");
        assert_eq!(carimbo(1_791_123_373), "20261004-141613");
    }

    #[test]
    fn o_id_gerado_tem_a_forma_que_a_porta_aceita() {
        let id = novo_id_de_pasta().unwrap();
        assert!(eh_id_de_pasta(&id), "{id}");
        for ruim in [
            "projetos",
            "20261004-141613",
            "20261004-141613-ABCD",
            "20261004-141613-abcg",
            "2026100a-141613-abcd",
            "20261004_141613-abcd",
            "20261004-141613-abcde",
        ] {
            assert!(!eh_id_de_pasta(ruim), "{ruim}");
        }
    }

    #[test]
    fn sem_pasta_nasce_uma_pasta_avulsa_nova_e_unica() {
        let t = Temp::nova("nova");
        let raiz = t.0.join("OwCLI");
        let a = pasta_do_agente(&raiz, None, false).unwrap();
        let b = pasta_do_agente(&raiz, Some("  ".into()), false).unwrap();
        assert_ne!(a, b);
        assert!(a.is_dir() && b.is_dir());
        assert_eq!(a.parent(), Some(raiz.as_path()));
        assert!(eh_pasta_avulsa(&raiz, &a));
    }

    #[test]
    fn a_porta_da_pasta_avulsa() {
        let t = Temp::nova("porta");
        let raiz = t.0.join("OwCLI");
        let avulsa = pasta_do_agente(&raiz, None, false).unwrap();
        let nome = avulsa.file_name().unwrap().to_str().unwrap().to_string();
        assert!(eh_pasta_avulsa(&raiz, &avulsa));

        // Caminho de fora da raiz, mesmo com nome de id.
        let fora = t.0.join(&nome);
        std::fs::create_dir_all(&fora).unwrap();
        assert!(!eh_pasta_avulsa(&raiz, &fora));
        // `..` que volta para a mesma pasta continua recusado.
        let volta = raiz.join(&nome).join("..").join(&nome);
        assert!(!eh_pasta_avulsa(&raiz, &volta));
        // Um `.` no meio o `Path` já descarta: é o mesmo caminho.
        let ponto = raiz.join(".").join(&nome);
        assert!(eh_pasta_avulsa(&raiz, &ponto));
        // A pasta dos projetos e o que mora nela.
        let projetos = raiz.join("projetos");
        std::fs::create_dir_all(projetos.join(&nome)).unwrap();
        assert!(!eh_pasta_avulsa(&raiz, &projetos));
        assert!(!eh_pasta_avulsa(&raiz, &projetos.join(&nome)));
        // A própria raiz e um neto com nome de id.
        assert!(!eh_pasta_avulsa(&raiz, &raiz));
        assert!(!eh_pasta_avulsa(&raiz, &avulsa.join(&nome)));
        // Um arquivo com nome de id não é pasta.
        let arquivo = raiz.join("20200101-000000-0000");
        std::fs::write(&arquivo, b"x").unwrap();
        assert!(!eh_pasta_avulsa(&raiz, &arquivo));
        // Uma avulsa que sumiu ainda é avulsa (é o caso de recriar).
        let sumida = raiz.join("20200101-000000-abcd");
        assert!(eh_pasta_avulsa(&raiz, &sumida));
    }

    #[cfg(windows)]
    #[test]
    fn no_windows_a_caixa_nao_conta() {
        let t = Temp::nova("caixa");
        let raiz = t.0.join("OwCLI");
        let avulsa = pasta_do_agente(&raiz, None, false).unwrap();
        let nome = avulsa.file_name().unwrap().to_str().unwrap();
        let outra_caixa = PathBuf::from(raiz.to_string_lossy().to_uppercase()).join(nome);
        assert!(eh_pasta_avulsa(&raiz, &outra_caixa));
        let raiz_em_minusculas = PathBuf::from(raiz.to_string_lossy().to_lowercase());
        assert!(eh_pasta_avulsa(&raiz_em_minusculas, &avulsa));
    }

    /// Um link com nome de id dentro da raiz, apontando para fora, não é
    /// avulsa: apagá-lo apagaria o que ele aponta. Criar link no Windows
    /// pede o modo de desenvolvedor; sem ele, essa parte não tem o que provar.
    #[test]
    fn um_link_com_nome_de_id_nao_e_avulsa() {
        let t = Temp::nova("link");
        let raiz = t.0.join("OwCLI");
        std::fs::create_dir_all(&raiz).unwrap();
        let alvo = t.0.join("importante");
        std::fs::create_dir_all(&alvo).unwrap();
        let link = raiz.join("20200101-000000-beef");
        #[cfg(unix)]
        let criado = std::os::unix::fs::symlink(&alvo, &link);
        #[cfg(windows)]
        let criado = std::os::windows::fs::symlink_dir(&alvo, &link);
        match criado {
            Ok(()) => assert!(!eh_pasta_avulsa(&raiz, &link)),
            Err(e) => eprintln!("sem permissão para criar link ({e}); pulando"),
        }
        // Uma raiz que é link (OwCLI em outro disco) continua valendo.
        let raiz_real = t.0.join("noutro-disco");
        std::fs::create_dir_all(raiz_real.join("20200101-000000-cafe")).unwrap();
        let raiz_link = t.0.join("OwCLI-link");
        #[cfg(unix)]
        let criado = std::os::unix::fs::symlink(&raiz_real, &raiz_link);
        #[cfg(windows)]
        let criado = std::os::windows::fs::symlink_dir(&raiz_real, &raiz_link);
        if criado.is_ok() {
            assert!(eh_pasta_avulsa(
                &raiz_link,
                &raiz_link.join("20200101-000000-cafe")
            ));
        }
    }

    #[test]
    fn retomar_recria_a_avulsa_sumida_e_recusa_a_outra() {
        let t = Temp::nova("retomar");
        let raiz = t.0.join("OwCLI");
        let avulsa = pasta_do_agente(&raiz, None, false).unwrap();
        std::fs::remove_dir(&avulsa).unwrap();
        let de_novo = pasta_do_agente(&raiz, Some(avulsa.to_string_lossy().into()), true).unwrap();
        assert_eq!(de_novo, avulsa);
        assert!(avulsa.is_dir());

        // A pasta de um projeto que sumiu: erro que diz o que fazer, nunca
        // a pasta pessoal.
        let projeto = raiz.join("projetos").join("site");
        let erro =
            pasta_do_agente(&raiz, Some(projeto.to_string_lossy().into()), true).unwrap_err();
        assert!(erro.starts_with("owcli-pasta-sumiu: "), "{erro}");
        assert!(erro.contains("site"), "{erro}");
        assert!(!projeto.exists(), "não recria o que não é avulso");

        // Uma pasta qualquer que sumiu, sem retomar: o erro de sempre.
        let erro =
            pasta_do_agente(&raiz, Some(projeto.to_string_lossy().into()), false).unwrap_err();
        assert!(erro.contains("não existe"), "{erro}");

        // Com `..` no caminho, nem a forma de avulsa salva.
        let nome = avulsa.file_name().unwrap().to_str().unwrap().to_string();
        std::fs::remove_dir(&avulsa).unwrap();
        let torto = raiz.join("x").join("..").join(&nome);
        assert!(pasta_do_agente(&raiz, Some(torto.to_string_lossy().into()), true).is_err());
        assert!(!avulsa.exists());
    }

    #[test]
    fn retomar_recria_ate_a_raiz_inteira_que_sumiu() {
        let t = Temp::nova("raiz-sumiu");
        let raiz = t.0.join("OwCLI");
        let avulsa = raiz.join("20200101-000000-0a0b");
        let p = pasta_do_agente(&raiz, Some(avulsa.to_string_lossy().into()), true).unwrap();
        assert!(p.is_dir() && eh_pasta_avulsa(&raiz, &p));
    }

    #[test]
    fn uma_pasta_que_existe_e_usada_como_esta() {
        let t = Temp::nova("existe");
        let raiz = t.0.join("OwCLI");
        let p = pasta_do_agente(&raiz, Some(t.0.to_string_lossy().into()), false).unwrap();
        assert_eq!(p, t.0);
        assert!(!raiz.exists(), "não cria a raiz à toa");
        // Caminho que não é completo (o de outro sistema, vindo do backup)
        // nunca vira pasta do agente.
        let relativa = if cfg!(windows) {
            "/home/ana"
        } else {
            r"C:\Users\ana"
        };
        assert!(pasta_do_agente(&raiz, Some(relativa.into()), false).is_err());
    }

    #[test]
    fn a_faxina_leva_so_a_avulsa_vazia_sem_aba() {
        let t = Temp::nova("faxina");
        let raiz = t.0.join("OwCLI");
        let vazia = raiz.join("20250103-120000-0001");
        let cheia = raiz.join("20250103-120000-0002");
        let em_uso = raiz.join("20250103-120000-0003");
        let com_subpasta = raiz.join("20250103-120000-0004");
        let projetos = raiz.join("projetos");
        for p in [
            &vazia,
            &cheia,
            &em_uso,
            &com_subpasta.join("src"),
            &projetos,
        ] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(cheia.join("notas.md"), b"oi").unwrap();
        let usadas = [em_uso.clone()];

        // Nova demais: fica toda.
        let hora = std::time::Duration::from_secs(3600);
        assert_eq!(varrer_avulsas_vazias(&raiz, &usadas, hora), 0);
        assert!(vazia.is_dir());

        assert_eq!(
            varrer_avulsas_vazias(&raiz, &usadas, std::time::Duration::ZERO),
            1
        );
        assert!(!vazia.exists());
        for fica in [&cheia, &em_uso, &com_subpasta, &projetos] {
            assert!(fica.is_dir(), "{}", fica.display());
        }
        // Fora da raiz, nunca.
        let fora = t.0.join("20250103-120000-0005");
        std::fs::create_dir_all(&fora).unwrap();
        assert!(!apagar_avulsa_vazia(&raiz, &fora, &[]));
        assert!(fora.is_dir());
    }

    #[test]
    fn a_conversa_aberta_numa_aba_viva() {
        use crate::owcli_historico::Origem;
        let t = Temp::nova("aberta");
        let raiz = t.0.join("OwCLI");
        let avulsa = pasta_do_agente(&raiz, None, false).unwrap();
        let projeto = raiz.join("projetos").join("site");
        std::fs::create_dir_all(&projeto).unwrap();
        let origem = |p: &Path, criada_em: i64| Origem {
            pasta: p.to_string_lossy().into_owned(),
            criada_em,
        };
        let retomou_a = Lancamento {
            retomada: Some("a".into()),
            pasta: projeto.clone(),
        };
        let nova_na_avulsa = Lancamento {
            retomada: None,
            pasta: avulsa.clone(),
        };
        let nova_no_projeto = Lancamento {
            retomada: None,
            pasta: projeto.clone(),
        };

        // Retomada: o id basta, a pasta nem importa.
        assert!(alguma_aba_escreve(
            &[(0, &retomou_a)],
            &raiz,
            "a",
            &origem(&t.0, 0)
        ));
        // Outra conversa do mesmo projeto, nascida antes da aba: livre.
        assert!(!alguma_aba_escreve(
            &[(1_000_000, &retomou_a)],
            &raiz,
            "b",
            &origem(&projeto, 10)
        ));
        // Nascida depois de a aba abrir, na mesma pasta: pode ser o `/new`
        // daquela aba.
        assert!(alguma_aba_escreve(
            &[(1_000_000, &retomou_a)],
            &raiz,
            "b",
            &origem(&projeto, 2_000)
        ));
        assert!(alguma_aba_escreve(
            &[(1_000_000, &nova_no_projeto)],
            &raiz,
            "c",
            &origem(&projeto, 1_000)
        ));
        // A avulsa é de uma sessão só: a mesma pasta basta.
        assert!(alguma_aba_escreve(
            &[(9_999_999_000, &nova_na_avulsa)],
            &raiz,
            "d",
            &origem(&avulsa, 1)
        ));
        // Pasta de outra aba, ou sem pasta: livre.
        assert!(!alguma_aba_escreve(
            &[(0, &nova_na_avulsa)],
            &raiz,
            "e",
            &origem(&projeto, 10)
        ));
        assert!(!alguma_aba_escreve(
            &[(0, &nova_no_projeto)],
            &raiz,
            "f",
            &Origem {
                pasta: String::new(),
                criada_em: 10
            }
        ));
        assert!(!alguma_aba_escreve(&[], &raiz, "a", &origem(&avulsa, 1)));
    }
}
