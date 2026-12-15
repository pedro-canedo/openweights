//! O pacote Control do Strata: instalar do feed, achar o mais novo, e
//! atualizar Control e motor com o próprio `strata update`.
//!
//! Há dois lugares de onde um Control pode vir, como no app do Strata:
//!
//! - `<strata>/control/<versão>/`, o que o app baixou do feed na primeira vez;
//! - `<components>/control/<pasta>/`, apontado por `active.json`, o que o
//!   `strata update` instalou depois.
//!
//! Vale o de versão mais nova que esteja inteiro. Assim uma atualização feita
//! pelo `strata update` nunca é perdida, e uma reinstalação do zero nunca fica
//! presa numa versão velha.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::Layout;
use crate::ambiente::{self, Modo};
use crate::feed::{self, Pacote};

#[derive(Debug, thiserror::Error)]
pub enum ErroDoControl {
    #[error("o Strata não tem versão para este computador ({0})")]
    SemPacote(String),
    #[error("{0}")]
    Feed(String),
    #[error("download do Strata falhou: {0}")]
    Download(String),
    #[error("o pacote do Strata não confere: {0}")]
    Verificacao(String),
    #[error("o Strata baixado não abriu: {0}")]
    Fumaca(String),
    #[error("{0}")]
    Atualizacao(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Um Control inteiro no disco.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub dir: PathBuf,
    pub versao: String,
    pub python: PathBuf,
}

impl Control {
    pub fn cli(&self) -> PathBuf {
        self.dir.join("strata.py")
    }

    pub fn mcp(&self) -> PathBuf {
        self.dir.join("tools").join("strata_mcp.py")
    }

    /// Um comando `python strata.py …` com o ambiente do modo.
    pub fn comando(&self, layout: &Layout, modo: &Modo) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.python);
        cmd.arg(self.cli()).current_dir(&self.dir);
        ambiente::montar(layout, &self.dir, modo).aplicar(&mut cmd);
        // Dentro de um AppImage, devolve o ambiente do sistema ao filho; o
        // que o `aplicar` definiu ou tirou fica como está.
        lr_proc::host_env(&mut cmd);
        cmd
    }
}

pub fn python_de(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("python").join("python.exe")
    } else {
        dir.join("python").join("bin").join("python3")
    }
}

/// O Control em `dir`, se estiver inteiro.
pub fn ler(dir: &Path) -> Option<Control> {
    let python = python_de(dir);
    if !(python.is_file()
        && dir.join("strata.py").is_file()
        && dir.join("strata_control").is_dir()
        && dir.join("tools").join("strata_mcp.py").is_file())
    {
        return None;
    }
    #[derive(Deserialize)]
    struct Bundle {
        version: String,
    }
    let versao = std::fs::read(dir.join("BUNDLE.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Bundle>(strip_bom(&b)).ok())
        .map(|b| b.version)
        .or_else(|| {
            std::fs::read_to_string(dir.join("VERSION"))
                .ok()
                .map(|v| v.trim().to_string())
        })?;
    Some(Control {
        dir: dir.to_path_buf(),
        versao,
        python,
    })
}

/// O Control mais novo entre os que o app baixou e o que o `strata update`
/// instalou.
pub fn encontrar(layout: &Layout) -> Option<Control> {
    let mut candidatos: Vec<PathBuf> = std::fs::read_dir(layout.controls())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    if let Some(dir) = atualizado(layout) {
        candidatos.push(dir);
    }
    candidatos
        .iter()
        .filter_map(|d| ler(d))
        .max_by(|a, b| chave_de_versao(&a.versao).cmp(&chave_de_versao(&b.versao)))
}

/// `<components>/control/active.json`: o Control que o `strata update`
/// instalou e já testou.
fn atualizado(layout: &Layout) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Ponteiro {
        folder: String,
    }
    let base = layout.componentes().join("control");
    let b = std::fs::read(base.join("active.json")).ok()?;
    let p: Ponteiro = serde_json::from_slice(strip_bom(&b)).ok()?;
    let seguro = !p.folder.is_empty()
        && p.folder
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c));
    seguro.then(|| base.join(p.folder))
}

fn chave_de_versao(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)
}

/// Progresso, para a tela. Serve tanto à instalação do Control quanto ao
/// `strata update` (motor e Control novos).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Evento {
    /// Uma etapa nova, com a frase do Strata (em inglês) para o log.
    Fase { fase: String, mensagem: String },
    Progresso {
        rotulo: String,
        feitos: u64,
        total: u64,
    },
}

/// Baixa o Control desta plataforma do feed, confere tamanho e sha256,
/// descompacta, abre uma vez (`strata --version`) e só então o publica.
pub async fn instalar(
    layout: &Layout,
    on_event: &(dyn Fn(Evento) + Send + Sync),
) -> Result<Control, ErroDoControl> {
    let plataforma = feed::plataforma().ok_or_else(|| {
        ErroDoControl::SemPacote(format!(
            "{}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    })?;
    ambiente::criar_pastas(layout)?;
    let cliente = lr_fetch::client("OpenWeights-strata")
        .map_err(|e| ErroDoControl::Download(e.to_string()))?;
    on_event(Evento::Fase {
        fase: "feed".into(),
        mensagem: "Reading the signed update feed".into(),
    });
    let f = feed::buscar(&cliente, plataforma, &layout.estado_do_feed())
        .await
        .map_err(ErroDoControl::Feed)?;
    let pacote = f
        .control_para(plataforma)
        .ok_or_else(|| ErroDoControl::SemPacote(plataforma.into()))?
        .clone();
    if let Some(c) = encontrar(layout)
        && chave_de_versao(&c.versao) >= chave_de_versao(&f.control.version)
    {
        return Ok(c);
    }
    instalar_pacote(layout, &cliente, &f.control.version, &pacote, on_event).await
}

async fn instalar_pacote(
    layout: &Layout,
    cliente: &reqwest::Client,
    versao: &str,
    pacote: &Pacote,
    on_event: &(dyn Fn(Evento) + Send + Sync),
) -> Result<Control, ErroDoControl> {
    let url = feed::url_do_pacote(&pacote.url)
        .ok_or_else(|| ErroDoControl::Verificacao(format!("endereço recusado: {}", pacote.url)))?;
    let nome = url.rsplit('/').next().unwrap_or("control.zip").to_string();
    std::fs::create_dir_all(layout.controls())?;
    let sessao = lr_fetch::Session::new(layout.raiz())?;
    let arquivo = sessao.path().join(&nome);
    let rotulo = format!("Strata {versao}");
    let progresso = |feitos, total| {
        on_event(Evento::Progresso {
            rotulo: rotulo.clone(),
            feitos,
            total,
        })
    };
    lr_fetch::download_to(cliente, &url, &arquivo, &progresso)
        .await
        .map_err(|e| ErroDoControl::Download(e.to_string()))?;

    on_event(Evento::Fase {
        fase: "verify".into(),
        mensagem: "Checking the package".into(),
    });
    let obtido = std::fs::metadata(&arquivo)?.len();
    if obtido != pacote.size {
        return Err(ErroDoControl::Verificacao(format!(
            "tamanho {obtido}, o feed diz {}",
            pacote.size
        )));
    }
    lr_fetch::verify_sha256_strict(&arquivo, &nome, &pacote.sha256.to_ascii_lowercase())
        .await
        .map_err(|e| ErroDoControl::Verificacao(e.to_string()))?;

    on_event(Evento::Fase {
        fase: "unpack".into(),
        mensagem: format!("Unpacking Strata {versao}"),
    });
    let extraido = sessao.path().join("extraido");
    lr_fetch::extract_archive_async(arquivo, nome, extraido.clone()).await?;
    let raiz = lr_fetch::find_dir_containing(&extraido, "strata.py")
        .ok_or_else(|| ErroDoControl::Verificacao("o pacote não tem strata.py".into()))?;
    let control =
        ler(&raiz).ok_or_else(|| ErroDoControl::Verificacao("o pacote está incompleto".into()))?;

    on_event(Evento::Fase {
        fase: "test".into(),
        mensagem: format!("Test-starting Strata {versao}"),
    });
    fumaca(layout, &control).await?;

    let destino = layout.controls().join(seguro(&control.versao));
    lr_fetch::install_atomically(&raiz, &destino)?;
    podar(layout, &destino);
    on_event(Evento::Fase {
        fase: "done".into(),
        mensagem: format!("Strata {versao} is installed"),
    });
    ler(&destino)
        .ok_or_else(|| ErroDoControl::Verificacao("o Strata sumiu depois de instalado".into()))
}

/// `strata --version` responde? Pega pacote corrompido de um jeito que o
/// sha256 não pega (antivírus que apagou a DLL do Python, por exemplo).
async fn fumaca(layout: &Layout, control: &Control) -> Result<(), ErroDoControl> {
    let mut cmd = control.comando(layout, &Modo::Control);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    lr_proc::no_window(&mut cmd);
    let saida = tokio::time::timeout(Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| ErroDoControl::Fumaca("não respondeu em 60 s".into()))?
        .map_err(|e| ErroDoControl::Fumaca(e.to_string()))?;
    let texto = String::from_utf8_lossy(&saida.stdout);
    if saida.status.success() && texto.contains("strata") {
        Ok(())
    } else {
        Err(ErroDoControl::Fumaca(format!(
            "{} {}",
            texto.trim(),
            String::from_utf8_lossy(&saida.stderr).trim()
        )))
    }
}

fn seguro(versao: &str) -> String {
    versao
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-+".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Deixa só o Control recém-instalado e o anterior (para voltar atrás).
fn podar(layout: &Layout, manter: &Path) {
    let mut outros: Vec<Control> = std::fs::read_dir(layout.controls())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p != manter)
        .filter_map(|p| ler(&p))
        .collect();
    outros.sort_by_key(|c| std::cmp::Reverse(chave_de_versao(&c.versao)));
    for velho in outros.into_iter().skip(1) {
        if let Err(e) = lr_fetch::remove_dir_all_retrying(&velho.dir) {
            log::warn!("Strata: não deu para apagar {}: {e}", velho.dir.display());
        }
    }
}

/// O que o `strata update --check` diz desta máquina: motor que serve para a
/// placa, Control novo, e por que outros motores não servem.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Verificacao {
    pub ok: bool,
    pub engine: serde_json::Value,
    pub control: serde_json::Value,
    pub hardware: serde_json::Value,
}

impl Verificacao {
    /// Há motor do Strata para esta placa?
    pub fn tem_motor(&self) -> bool {
        !self.engine["offered"].is_null() || !self.engine["installed"].is_null()
    }

    /// O motor já está instalado e é o oferecido?
    pub fn motor_em_dia(&self) -> bool {
        matches!(
            self.engine["status"].as_str(),
            Some("current" | "up-to-date" | "installed")
        ) || (!self.engine["installed"].is_null() && self.engine["offered"].is_null())
    }

    /// Bytes a baixar entre motor e Control.
    pub fn a_baixar(&self) -> u64 {
        let motor = if self.motor_em_dia() {
            0
        } else {
            self.engine["download_bytes"].as_u64().unwrap_or(0)
        };
        let control = match self.control["status"].as_str() {
            Some("current") | None => 0,
            _ => self.control["download_bytes"].as_u64().unwrap_or(0),
        };
        motor + control
    }

    /// Por que não há motor: o primeiro motivo que o Strata dá.
    pub fn motivo(&self) -> Option<String> {
        self.engine["problem"]
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                (!self.tem_motor()).then(|| {
                    self.engine["reasons"]
                        .as_array()
                        .and_then(|r| r.last())
                        .and_then(|r| r.as_str())
                        .unwrap_or("no engine for this computer")
                        .to_string()
                })
            })
    }
}

/// `strata update --check --output json --want-engine`: lê o feed (com as
/// chaves do próprio Strata) e diz o que mudaria. Não instala nada.
pub async fn verificar(layout: &Layout, control: &Control) -> Result<Verificacao, ErroDoControl> {
    let mut cmd = control.comando(layout, &Modo::Atualizar);
    cmd.args(["update", "--check", "--output", "json", "--want-engine"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    lr_proc::no_window(&mut cmd);
    let saida = tokio::time::timeout(Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| ErroDoControl::Atualizacao("o Strata não respondeu em 2 minutos".into()))?
        .map_err(|e| ErroDoControl::Atualizacao(e.to_string()))?;
    let json = ultimo_json(&String::from_utf8_lossy(&saida.stdout)).ok_or_else(|| {
        ErroDoControl::Atualizacao(format!(
            "resposta ilegível do Strata: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ))
    })?;
    conferir_schema(&json)?;
    if json["ok"] != true {
        return Err(ErroDoControl::Atualizacao(mensagem_de_erro(&json)));
    }
    serde_json::from_value(json).map_err(|e| ErroDoControl::Atualizacao(e.to_string()))
}

/// `strata update --output jsonl --want-engine`: instala o motor da placa e,
/// sem `so_motor`, também o Control mais novo. Só esta etapa vai à rede.
pub async fn atualizar(
    layout: &Layout,
    control: &Control,
    so_motor: bool,
    on_event: &(dyn Fn(Evento) + Send + Sync),
) -> Result<serde_json::Value, ErroDoControl> {
    let mut cmd = control.comando(layout, &Modo::Atualizar);
    cmd.args(["update", "--output", "jsonl", "--want-engine", "--yes"]);
    if so_motor {
        cmd.arg("--no-control");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    lr_proc::prepare(&mut cmd);
    let mut filho = lr_proc::spawn_supervised(&mut cmd)
        .map_err(|e| ErroDoControl::Atualizacao(e.to_string()))?;
    let _job = lr_proc::attach_job(&filho);
    let saida = filho
        .stdout
        .take()
        .ok_or_else(|| ErroDoControl::Atualizacao("sem stdout".into()))?;
    // O stderr precisa ser lido: com o cano cheio o Strata travaria.
    let queixas = filho.stderr.take().map(|erro| {
        tokio::spawn(async move {
            let mut ultimas = std::collections::VecDeque::new();
            let mut linhas = BufReader::new(erro).lines();
            while let Ok(Some(l)) = linhas.next_line().await {
                if ultimas.len() == 8 {
                    ultimas.pop_front();
                }
                ultimas.push_back(l);
            }
            ultimas.into_iter().collect::<Vec<_>>().join("\n")
        })
    });
    let ler = async {
        let mut linhas = BufReader::new(saida).lines();
        let mut ultimo = None;
        while let Some(linha) = linhas.next_line().await? {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&linha) else {
                continue;
            };
            if let Some(e) = evento_de(&v) {
                on_event(e);
            } else if v.get("ok").is_some() {
                ultimo = Some(v);
            }
        }
        Ok::<_, std::io::Error>(ultimo)
    };
    // Motor de 500 MB numa conexão lenta: um teto generoso, só contra travar.
    let ultimo = tokio::time::timeout(Duration::from_secs(4 * 3600), ler)
        .await
        .map_err(|_| {
            ErroDoControl::Atualizacao("a atualização do Strata não terminou em 4 horas".into())
        })??;
    let status = filho.wait().await?;
    let stderr = match queixas {
        Some(t) => t.await.unwrap_or_default(),
        None => String::new(),
    };
    let resultado = ultimo.ok_or_else(|| {
        ErroDoControl::Atualizacao(format!(
            "o Strata saiu ({status}) sem dizer o resultado: {}",
            stderr.trim()
        ))
    })?;
    conferir_schema(&resultado)?;
    if resultado["ok"] != true {
        return Err(ErroDoControl::Atualizacao(mensagem_de_erro(&resultado)));
    }
    Ok(resultado)
}

/// Uma linha do JSONL do `strata update` como evento da tela.
pub fn evento_de(v: &serde_json::Value) -> Option<Evento> {
    match v["event"].as_str()? {
        "phase" => Some(Evento::Fase {
            fase: v["phase"].as_str().unwrap_or_default().to_string(),
            mensagem: v["message"].as_str().unwrap_or_default().to_string(),
        }),
        "progress" => Some(Evento::Progresso {
            rotulo: v["label"].as_str().unwrap_or_default().to_string(),
            feitos: v["done"].as_u64().unwrap_or(0),
            total: v["total"].as_u64().unwrap_or(0),
        }),
        _ => None,
    }
}

fn conferir_schema(v: &serde_json::Value) -> Result<(), ErroDoControl> {
    match v["schema_version"].as_u64() {
        Some(feed::SCHEMA) | None => Ok(()),
        Some(n) => Err(ErroDoControl::Atualizacao(format!(
            "o Strata respondeu num formato novo ({n}); atualize o OpenWeights"
        ))),
    }
}

fn mensagem_de_erro(v: &serde_json::Value) -> String {
    v["error"]["message"]
        .as_str()
        .or_else(|| v["error"].as_str())
        .or_else(|| {
            v["results"]
                .as_array()
                .and_then(|r| r.iter().find(|x| x["status"] == "failed"))
                .and_then(|x| x["error"].as_str())
        })
        .unwrap_or("o Strata recusou sem dizer por quê")
        .to_string()
}

/// O último objeto JSON de uma saída (o Strata pode escrever avisos antes).
pub fn ultimo_json(texto: &str) -> Option<serde_json::Value> {
    if let Ok(v) = serde_json::from_str(texto.trim()) {
        return Some(v);
    }
    texto
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok())
        .filter(serde_json::Value::is_object)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control_falso(dir: &Path, versao: &str) {
        std::fs::create_dir_all(dir.join("strata_control")).unwrap();
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        let py = python_de(dir);
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, b"").unwrap();
        std::fs::write(dir.join("strata.py"), b"").unwrap();
        std::fs::write(dir.join("tools/strata_mcp.py"), b"").unwrap();
        std::fs::write(
            dir.join("BUNDLE.json"),
            format!("\u{feff}{{\"version\": \"{versao}\"}}"),
        )
        .unwrap();
    }

    #[test]
    fn vale_o_mais_novo_entre_o_baixado_e_o_atualizado() {
        let t = tempfile::tempdir().unwrap();
        let l = Layout::new(t.path(), t.path());
        control_falso(&l.controls().join("0.1.80"), "0.1.80");
        control_falso(&l.controls().join("0.1.9"), "0.1.9");
        assert_eq!(encontrar(&l).unwrap().versao, "0.1.80");

        let atualizado = l.componentes().join("control").join("0.1.81-windows");
        control_falso(&atualizado, "0.1.81");
        std::fs::write(
            l.componentes().join("control/active.json"),
            r#"{"folder": "0.1.81-windows", "version": "0.1.81"}"#,
        )
        .unwrap();
        assert_eq!(encontrar(&l).unwrap().dir, atualizado);

        // Um ponteiro que tenta sair da pasta é ignorado.
        std::fs::write(
            l.componentes().join("control/active.json"),
            r#"{"folder": "../../fora"}"#,
        )
        .unwrap();
        assert_eq!(encontrar(&l).unwrap().versao, "0.1.80");
    }

    #[test]
    fn incompleto_nao_conta() {
        let t = tempfile::tempdir().unwrap();
        let l = Layout::new(t.path(), t.path());
        let d = l.controls().join("0.1.80");
        control_falso(&d, "0.1.80");
        std::fs::remove_file(d.join("tools/strata_mcp.py")).unwrap();
        assert!(encontrar(&l).is_none());
    }

    #[test]
    fn le_o_jsonl_e_a_verificacao_reais() {
        let jsonl = include_str!("../tests/fixtures/update.jsonl");
        let eventos: Vec<Evento> = jsonl
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .filter_map(|v| evento_de(&v))
            .collect();
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Progresso { total, .. } if *total > 500_000_000))
        );
        assert!(
            eventos
                .iter()
                .any(|e| matches!(e, Evento::Fase { fase, .. } if fase == "done"))
        );

        let v: Verificacao =
            serde_json::from_str(include_str!("../tests/fixtures/update-check.json")).unwrap();
        assert!(v.ok && v.tem_motor() && !v.motor_em_dia());
        assert_eq!(v.a_baixar(), 513_439_435);
        assert_eq!(v.hardware["backend"], "cuda");
        assert_eq!(v.motivo(), None);
    }

    #[test]
    fn ultimo_json_ignora_avisos_antes() {
        let v = ultimo_json("aviso\n{\"ok\": true}\n").unwrap();
        assert_eq!(v["ok"], true);
        assert!(ultimo_json("nada").is_none());
        assert!(chave_de_versao("0.1.80") > chave_de_versao("0.1.9"));
    }
}
