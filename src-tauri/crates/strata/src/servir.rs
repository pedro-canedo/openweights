//! `strata serve` em primeiro plano, filho de um Job Object.
//!
//! O app do Strata sobe o modelo com `strata launch`/`strata_start`, que
//! deixam um processo destacado (`CREATE_BREAKAWAY_FROM_JOB`) vivo depois que
//! quem o subiu fecha — e segurando a placa inteira. Aqui não: o `serve` roda
//! em primeiro plano, no Job do app, e fechar o app (ou matá-lo) leva o
//! servidor e o motor juntos.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::Layout;
use crate::ambiente::Modo;
use crate::control::Control;

/// Linhas de log guardadas para a tela ("ver log").
const LINHAS: usize = 400;

/// Quem mais quer ver cada linha do servidor (o log central do app).
pub type Espelho = Arc<dyn Fn(&str) + Send + Sync>;

/// Em que pé está o servidor, para a tela.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Estado {
    Carregando {
        segundos: u64,
        etapa: Option<String>,
    },
    Pronto,
    Falhou {
        motivo: String,
    },
}

/// Um evento do JSONL do `serve --output jsonl`.
#[derive(Clone, Debug, PartialEq)]
pub enum Ciclo {
    Iniciando,
    Pronto,
    Parou { motivo: Option<String> },
    Outro,
}

pub fn ciclo_de(v: &serde_json::Value) -> Option<Ciclo> {
    let e = v["event"].as_str()?;
    Some(match e {
        "starting" => Ciclo::Iniciando,
        "ready" => Ciclo::Pronto,
        // `failed` traz `exit_code` e, quando o Strata sabe dizer, `error`.
        // Porta ocupada não traz frase: ela sai no stderr.
        "failed" | "stopped" => Ciclo::Parou {
            motivo: v["error"]["message"]
                .as_str()
                .or_else(|| v["error"].as_str())
                .or_else(|| v["message"].as_str())
                .or_else(|| v["reason"].as_str())
                .map(str::to_string),
        },
        _ => Ciclo::Outro,
    })
}

#[derive(Default)]
struct Compartilhado {
    log: VecDeque<String>,
    pronto: bool,
    falha: Option<String>,
    etapa: Option<String>,
}

/// O processo do `strata serve` em execução.
pub struct Servidor {
    filho: Option<tokio::process::Child>,
    job: Option<lr_proc::JobGuard>,
    porta: u16,
    chave: String,
    modelo: String,
    run_config: PathBuf,
    inicio: Instant,
    estado: Arc<Mutex<Compartilhado>>,
    http: reqwest::Client,
}

/// Uma chave nova para cada subida: só o app e os agentes que ele aponta
/// para o Strata a conhecem.
pub fn gerar_chave() -> String {
    let mut b = [0u8; 24];
    if getrandom::fill(&mut b).is_err() {
        // Sem fonte de entropia não dá para ter chave secreta; o servidor
        // escuta só em 127.0.0.1, então segue com uma derivada do relógio.
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        b[..16].copy_from_slice(&t.to_le_bytes());
    }
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("ow-strata-{hex}")
}

impl Servidor {
    /// Sobe `strata serve` para o `run_config` (do modelo `modelo`) em
    /// `127.0.0.1:porta`.
    pub fn iniciar(
        layout: &Layout,
        control: &Control,
        modelo: &str,
        run_config: &Path,
        porta: u16,
        chave: String,
        espelho: Option<Espelho>,
    ) -> std::io::Result<Self> {
        if let Err(e) = alinhar_run_config(run_config, &control.dir) {
            log::warn!("Strata: não deu para ajustar {}: {e}", run_config.display());
        }
        let pronto = layout.logs().join(format!("serve-{porta}.ready.json"));
        let _ = std::fs::remove_file(&pronto);
        std::fs::create_dir_all(layout.logs())?;

        let mut cmd = control.comando(
            layout,
            &Modo::Servir {
                chave: chave.clone(),
            },
        );
        cmd.arg("serve")
            .arg("--config")
            .arg(run_config)
            .args(["--host", "127.0.0.1", "--port", &porta.to_string()])
            .args(["--output", "jsonl", "--shutdown-timeout", "5"])
            .arg("--ready-file")
            .arg(&pronto)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        lr_proc::prepare(&mut cmd);
        let mut filho = lr_proc::spawn_supervised(&mut cmd)?;
        let job = lr_proc::attach_job(&filho);
        let estado = Arc::new(Mutex::new(Compartilhado::default()));

        if let Some(saida) = filho.stdout.take() {
            let estado = estado.clone();
            let espelho = espelho.clone();
            tokio::spawn(async move {
                let mut linhas = BufReader::new(saida).lines();
                while let Ok(Some(linha)) = linhas.next_line().await {
                    if let Some(f) = &espelho {
                        f(&linha);
                    }
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&linha) else {
                        anotar(&estado, linha);
                        continue;
                    };
                    let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
                    match ciclo_de(&v) {
                        Some(Ciclo::Pronto) => e.pronto = true,
                        Some(Ciclo::Parou { motivo }) => {
                            e.pronto = false;
                            if let Some(m) = motivo {
                                e.falha = Some(m);
                            }
                        }
                        _ => {}
                    }
                }
            });
        }
        if let Some(erro) = filho.stderr.take() {
            let estado = estado.clone();
            tokio::spawn(async move {
                let mut linhas = BufReader::new(erro).lines();
                while let Ok(Some(linha)) = linhas.next_line().await {
                    if let Some(f) = &espelho {
                        f(&linha);
                    }
                    {
                        let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(etapa) = etapa_da_linha(&linha) {
                            e.etapa = Some(etapa);
                        }
                    }
                    anotar(&estado, linha);
                }
            });
        }

        Ok(Self {
            filho: Some(filho),
            job,
            porta,
            chave,
            modelo: modelo.to_string(),
            run_config: run_config.to_path_buf(),
            inicio: Instant::now(),
            estado,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap_or_default(),
        })
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    pub fn chave(&self) -> &str {
        &self.chave
    }

    /// O id do modelo no ar (`inkling-2-mini-sq-10`).
    pub fn modelo(&self) -> &str {
        &self.modelo
    }

    pub fn pid(&self) -> Option<u32> {
        self.filho.as_ref().and_then(tokio::process::Child::id)
    }

    pub fn run_config(&self) -> &Path {
        &self.run_config
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.porta)
    }

    pub fn log(&self) -> Vec<String> {
        let e = self.estado.lock().unwrap_or_else(|p| p.into_inner());
        e.log.iter().cloned().collect()
    }

    /// O processo ainda está vivo?
    pub fn vivo(&mut self) -> bool {
        self.filho
            .as_mut()
            .is_some_and(|f| matches!(f.try_wait(), Ok(None)))
    }

    /// O estado de agora. O `/health` só responde 200 com o modelo carregado.
    pub async fn estado(&mut self) -> Estado {
        if !self.vivo() {
            let e = self.estado.lock().unwrap_or_else(|p| p.into_inner());
            let motivo = e
                .falha
                .clone()
                .or_else(|| ultima_queixa(&e.log))
                .unwrap_or_else(|| "o Strata parou".into());
            return Estado::Falhou { motivo };
        }
        let pronto = self.estado.lock().map(|e| e.pronto).unwrap_or(false) || self.saudavel().await;
        if pronto {
            if let Ok(mut e) = self.estado.lock() {
                e.pronto = true;
            }
            return Estado::Pronto;
        }
        let etapa = self.estado.lock().ok().and_then(|e| e.etapa.clone());
        Estado::Carregando {
            segundos: self.inicio.elapsed().as_secs(),
            etapa,
        }
    }

    async fn saudavel(&self) -> bool {
        if !lr_proc::port_in_use(self.porta) {
            return false;
        }
        // 200 com `"loaded": true`: o modelo está na memória, não só a porta.
        let Ok(r) = self
            .http
            .get(format!("http://127.0.0.1:{}/health", self.porta))
            .send()
            .await
        else {
            return false;
        };
        r.status().is_success()
            && r.json::<serde_json::Value>()
                .await
                .is_ok_and(|v| v["loaded"] != false)
    }

    /// `/v1/status` do Strata (modelo, contexto, memória), com a chave.
    pub async fn status(&self) -> Option<serde_json::Value> {
        self.http
            .get(format!("{}/status", self.url()))
            .bearer_auth(&self.chave)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()
    }

    /// Mata o servidor e tudo o que ele subiu. O Strata devolve a placa na
    /// hora: não há estado a salvar que valha esperar.
    pub fn parar_blocking(&mut self) {
        let pid = self.filho.as_ref().and_then(tokio::process::Child::id);
        if let Some(job) = self.job.take() {
            lr_proc::terminate_job(&job);
        }
        if let Some(pid) = pid {
            lr_proc::kill_process_tree(pid);
        }
        if let Some(mut filho) = self.filho.take() {
            let _ = filho.start_kill();
            lr_proc::reap_child(&mut filho);
        }
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.parar_blocking();
    }
}

/// Ajusta o run config para o app usar o modelo.
///
/// - O `cwd` aponta para o Control de agora. O instalador grava nele a pasta
///   do Control que o escreveu, e o servidor sobe o motor com esse `cwd`;
///   depois de uma atualização do Strata o Control antigo some, e o modelo
///   não subiria mais.
/// - `cors_origins` inclui `"*"`. O chat do app é uma página (o webview), e
///   sem os cabeçalhos CORS o pedido dela ao `/v1` morre como "Failed to
///   fetch". Listar a origem do app não serve: no macOS e no Linux ela é
///   `tauri://localhost`, que o Strata recusa (só aceita http/https) e para de
///   subir. O `"*"` só vale com chave de API — o app sempre sobe o servidor
///   com uma chave aleatória, e só em 127.0.0.1.
///
/// O resto do arquivo fica como está (o Strata guarda nele o que aprendeu do
/// modelo).
pub fn alinhar_run_config(run_config: &Path, control: &Path) -> std::io::Result<bool> {
    let bruto = std::fs::read(run_config)?;
    let texto =
        String::from_utf8_lossy(bruto.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bruto)).into_owned();
    let mut v: serde_json::Value = serde_json::from_str(&texto).map_err(std::io::Error::other)?;
    let atual = control.to_string_lossy().into_owned();
    let mut mudou = false;
    if v["cwd"].as_str() != Some(atual.as_str()) {
        v["cwd"] = serde_json::Value::String(atual);
        mudou = true;
    }
    if let Some(origens) = com_qualquer_origem(&v["cors_origins"]) {
        v["cors_origins"] = origens;
        mudou = true;
    }
    if !mudou {
        return Ok(false);
    }
    let tmp = run_config.with_extension("json.ow-tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(&v).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&tmp, run_config)?;
    Ok(true)
}

/// O `cors_origins` com `"*"`, ou `None` se ele já tem. Mantém o que a pessoa
/// tenha posto ali.
fn com_qualquer_origem(atual: &serde_json::Value) -> Option<serde_json::Value> {
    use serde_json::Value;
    let mut lista: Vec<Value> = match atual {
        Value::Array(v) => v.clone(),
        Value::String(s) if !s.trim().is_empty() => vec![Value::String(s.clone())],
        _ => Vec::new(),
    };
    if lista.iter().any(|x| x.as_str().map(str::trim) == Some("*")) {
        return None;
    }
    lista.push(Value::String("*".into()));
    Some(Value::Array(lista))
}

fn anotar(estado: &Mutex<Compartilhado>, linha: String) {
    let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
    if e.log.len() >= LINHAS {
        e.log.pop_front();
    }
    e.log.push_back(linha);
}

/// A etapa da carga, das linhas que o Strata escreve para gente
/// (`[strata] starting the engine: reading the model's weights ...`).
pub fn etapa_da_linha(linha: &str) -> Option<String> {
    let l = linha.trim();
    let l = l.strip_prefix("[strata]").map(str::trim).unwrap_or(l);
    let minusculo = l.to_ascii_lowercase();
    let e = [
        "loading",
        "starting",
        "reading",
        "warming",
        "calibrat",
        "tuning",
        "preparing",
    ]
    .iter()
    .any(|p| minusculo.starts_with(p));
    e.then(|| l.trim_end_matches(['.', ' ']).to_string())
}

/// A última linha que parece erro, para explicar uma parada.
fn ultima_queixa(log: &VecDeque<String>) -> Option<String> {
    log.iter()
        .rev()
        .find(|l| {
            let m = l.to_ascii_lowercase();
            m.contains("error")
                || m.contains("[x]")
                || m.contains("failed")
                || m.contains("out of memory")
        })
        .map(|l| l.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_o_ciclo_do_jsonl() {
        assert_eq!(
            ciclo_de(&json!({"schema_version": 1, "event": "starting", "pid": 1})),
            Some(Ciclo::Iniciando)
        );
        assert_eq!(ciclo_de(&json!({"event": "ready"})), Some(Ciclo::Pronto));
        assert_eq!(
            ciclo_de(&json!({"event": "failed", "error": {"message": "sem VRAM"}})),
            Some(Ciclo::Parou {
                motivo: Some("sem VRAM".into())
            })
        );
        assert_eq!(ciclo_de(&json!({"x": 1})), None);
    }

    #[test]
    fn os_jsonl_reais_do_serve() {
        let ciclos = |t: &str| -> Vec<Ciclo> {
            t.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .filter_map(|v| ciclo_de(&v))
                .collect()
        };
        assert_eq!(
            ciclos(include_str!("../tests/fixtures/serve-ok.jsonl")),
            vec![Ciclo::Iniciando, Ciclo::Pronto]
        );
        assert_eq!(
            ciclos(include_str!("../tests/fixtures/serve-porta-ocupada.jsonl")),
            vec![Ciclo::Iniciando, Ciclo::Parou { motivo: None }]
        );
        assert_eq!(
            ciclos(include_str!("../tests/fixtures/serve-config-ruim.jsonl")),
            vec![Ciclo::Parou {
                motivo: Some("cannot read run config (JSONDecodeError)".into())
            }]
        );
        let log: VecDeque<String> = ["strata.py: error: port 18631 is already in use - is Strata (or another server) already running?".to_string()].into();
        assert!(ultima_queixa(&log).unwrap().contains("already in use"));
    }

    #[test]
    fn etapas_e_queixas() {
        assert_eq!(
            etapa_da_linha("[strata] starting the engine: reading the model's weights ..."),
            Some("starting the engine: reading the model's weights".into())
        );
        assert_eq!(
            etapa_da_linha("[strata] conversation cache on disk: 8 GB"),
            None
        );
        let log: VecDeque<String> = [
            "ok".to_string(),
            "  [X] the engine failed".into(),
            "fim".into(),
        ]
        .into();
        assert_eq!(ultima_queixa(&log).unwrap(), "[X] the engine failed");
    }

    #[test]
    fn o_run_config_segue_o_control_novo() {
        let t = tempfile::tempdir().unwrap();
        let cfg = t.path().join("strata-x.json");
        std::fs::write(
            &cfg,
            "\u{feff}{\"exe\": \"component:strata\", \"cwd\": \"C:/velho\", \"state_epoch\": 3}",
        )
        .unwrap();
        let novo = t.path().join("control").join("0.1.81");
        assert!(alinhar_run_config(&cfg, &novo).unwrap());
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg).unwrap()).unwrap();
        assert_eq!(v["cwd"], novo.to_string_lossy().as_ref());
        assert_eq!(v["state_epoch"], 3);
        assert_eq!(v["cors_origins"], serde_json::json!(["*"]));
        assert!(!alinhar_run_config(&cfg, &novo).unwrap());
    }

    #[test]
    fn o_chat_do_app_passa_pelo_cors_sem_perder_as_origens_da_pessoa() {
        let t = tempfile::tempdir().unwrap();
        let control = t.path().join("control");
        let cfg = t.path().join("strata-x.json");
        std::fs::write(
            &cfg,
            format!(
                "{{\"cwd\": {}, \"cors_origins\": \"https://chat.example.com\"}}",
                serde_json::Value::String(control.to_string_lossy().into_owned())
            ),
        )
        .unwrap();
        assert!(alinhar_run_config(&cfg, &control).unwrap());
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&cfg).unwrap()).unwrap();
        assert_eq!(
            v["cors_origins"],
            serde_json::json!(["https://chat.example.com", "*"])
        );
        // Já com "*", nada muda.
        assert!(!alinhar_run_config(&cfg, &control).unwrap());
    }

    #[test]
    fn a_chave_e_nova_a_cada_vez() {
        let (a, b) = (gerar_chave(), gerar_chave());
        assert_ne!(a, b);
        assert!(a.starts_with("ow-strata-") && a.len() > 40);
    }
}
