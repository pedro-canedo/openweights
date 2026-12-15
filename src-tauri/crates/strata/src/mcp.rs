//! O `tools/strata_mcp.py` do Control, por stdio (JSON-RPC, uma mensagem por
//! linha). É a mesma API sem tela que o app desktop do Strata usa para o
//! catálogo, o plano, a instalação de modelo e a remoção.
//!
//! Cada chamada abre o processo, pede e fecha: são poucas, e um processo
//! parado não segura nada. O download de um modelo roda num job do próprio
//! Strata, que segue depois que este processo fecha; o progresso vem de outra
//! chamada (`strata_install` com `progress_only`).

use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::Layout;
use crate::ambiente::Modo;
use crate::control::Control;

/// Prazo de uma conversa inteira. O `strata_status` com hardware leva uns
/// segundos; o `strata_scan` com sha256 lê o modelo todo.
const PRAZO: Duration = Duration::from_secs(600);

/// Chama uma ferramenta e devolve o `structuredContent`. Um `isError` vira
/// `Err` com a frase do Strata.
pub async fn chamar(
    layout: &Layout,
    control: &Control,
    porta_do_modelo: u16,
    ferramenta: &str,
    argumentos: Value,
) -> Result<Value, String> {
    tokio::time::timeout(
        PRAZO,
        conversar(layout, control, porta_do_modelo, ferramenta, argumentos),
    )
    .await
    .map_err(|_| format!("o Strata não respondeu a {ferramenta} a tempo"))?
}

async fn conversar(
    layout: &Layout,
    control: &Control,
    porta_do_modelo: u16,
    ferramenta: &str,
    argumentos: Value,
) -> Result<Value, String> {
    let mut cmd = tokio::process::Command::new(&control.python);
    // `--root`: a pasta fixa dos run configs; `--src`: o Control de agora.
    cmd.arg(control.mcp())
        .arg("--root")
        .arg(layout.instalacao())
        .arg("--src")
        .arg(&control.dir)
        .current_dir(&control.dir);
    crate::ambiente::montar(layout, &control.dir, &Modo::Instalador { porta_do_modelo })
        .aplicar(&mut cmd);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    lr_proc::prepare(&mut cmd);
    let mut filho = lr_proc::spawn_supervised(&mut cmd).map_err(|e| format!("Strata: {e}"))?;
    let mut entrada = filho.stdin.take().ok_or("Strata sem stdin")?;
    let mut saida = BufReader::new(filho.stdout.take().ok_or("Strata sem stdout")?).lines();

    let mensagens = [
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "openweights", "version": env!("CARGO_PKG_VERSION")},
        }}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": ferramenta, "arguments": argumentos}}),
    ];
    let mut texto = String::new();
    for m in &mensagens {
        texto.push_str(&m.to_string());
        texto.push('\n');
    }
    entrada
        .write_all(texto.as_bytes())
        .await
        .map_err(|e| format!("Strata: {e}"))?;
    entrada.flush().await.map_err(|e| format!("Strata: {e}"))?;

    let resposta = loop {
        let Some(linha) = saida
            .next_line()
            .await
            .map_err(|e| format!("Strata: {e}"))?
        else {
            return Err("o Strata fechou sem responder".into());
        };
        let Ok(msg) = serde_json::from_str::<Value>(&linha) else {
            continue;
        };
        match msg["id"].as_u64() {
            Some(0) if msg.get("error").is_some() => return Err(erro_rpc(&msg)),
            Some(1) => break msg,
            _ => {}
        }
    };
    drop(entrada);
    let _ = tokio::time::timeout(Duration::from_secs(5), filho.wait()).await;
    resultado(&resposta)
}

/// A mesma conversa, sem tokio e com prazo curto: para o fechamento do app,
/// quando o runtime já pode estar indo embora (cancelar o download).
pub fn chamar_blocking(
    layout: &Layout,
    control: &Control,
    ferramenta: &str,
    argumentos: Value,
    prazo: Duration,
) -> Result<Value, String> {
    use std::io::{BufRead, Write};
    let mut cmd = std::process::Command::new(&control.python);
    cmd.arg(control.mcp())
        .arg("--root")
        .arg(layout.instalacao())
        .arg("--src")
        .arg(&control.dir)
        .current_dir(&control.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::ambiente::montar(
        layout,
        &control.dir,
        &Modo::Instalador {
            porta_do_modelo: 18555,
        },
    )
    .aplicar_std(&mut cmd);
    lr_proc::host_env_std(&mut cmd);
    lr_proc::no_window_std(&mut cmd);
    let mut filho = cmd.spawn().map_err(|e| format!("Strata: {e}"))?;
    let mut entrada = filho.stdin.take().ok_or("Strata sem stdin")?;
    let saida = filho.stdout.take().ok_or("Strata sem stdout")?;
    let pedido = [
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "openweights", "version": env!("CARGO_PKG_VERSION")},
        }}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": ferramenta, "arguments": argumentos}}),
    ]
    .iter()
    .map(|m| format!("{m}\n"))
    .collect::<String>();
    entrada
        .write_all(pedido.as_bytes())
        .map_err(|e| format!("Strata: {e}"))?;
    drop(entrada);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for linha in std::io::BufReader::new(saida).lines().map_while(Result::ok) {
            if let Ok(msg) = serde_json::from_str::<Value>(&linha)
                && msg["id"].as_u64() == Some(1)
            {
                let _ = tx.send(msg);
                return;
            }
        }
    });
    let resposta = rx.recv_timeout(prazo);
    let _ = filho.kill();
    let _ = filho.wait();
    resultado(&resposta.map_err(|_| format!("o Strata não respondeu a {ferramenta} a tempo"))?)
}

fn erro_rpc(msg: &Value) -> String {
    format!(
        "Strata: {}",
        msg["error"]["message"]
            .as_str()
            .unwrap_or("erro desconhecido")
    )
}

/// O resultado de um `tools/call`: o conteúdo estruturado, ou o erro dele.
pub fn resultado(msg: &Value) -> Result<Value, String> {
    if msg.get("error").is_some() {
        return Err(erro_rpc(msg));
    }
    let r = &msg["result"];
    let conteudo = r.get("structuredContent").cloned().or_else(|| {
        r["content"]
            .as_array()
            .and_then(|c| c.iter().find_map(|p| p["text"].as_str()))
            .and_then(|t| serde_json::from_str(t).ok())
    });
    if r["isError"] == true {
        let frase = conteudo
            .as_ref()
            .and_then(|c| c["error"].as_str().map(str::to_string))
            .or_else(|| {
                r["content"]
                    .as_array()
                    .and_then(|c| c.iter().find_map(|p| p["text"].as_str()))
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "o Strata recusou sem dizer por quê".into());
        return Err(frase);
    }
    conteudo.ok_or_else(|| "o Strata respondeu vazio".into())
}

// ------------------------------------------------------------ a API ---

/// As chamadas que o app faz, sempre com a pasta de dados do OpenWeights.
///
/// Sem `data_dir`, o instalador do Strata usa a pasta de dados que lembrar ou
/// `<raiz>/../Strata-data` — dentro da pasta do app, longe do disco que a
/// pessoa escolheu para os modelos.
pub struct Strata<'a> {
    pub layout: &'a Layout,
    pub control: &'a Control,
    /// A porta que o instalador escreve no run config (o app troca na hora
    /// de servir, mas o Strata exige uma).
    pub porta_do_modelo: u16,
}

impl Strata<'_> {
    async fn chamar(&self, ferramenta: &str, argumentos: Value) -> Result<Value, String> {
        chamar(
            self.layout,
            self.control,
            self.porta_do_modelo,
            ferramenta,
            argumentos,
        )
        .await
    }

    fn dados(&self) -> String {
        self.layout.dados().to_string_lossy().into_owned()
    }

    /// Hardware, recomendação, instalados e o job em andamento.
    pub async fn status(&self) -> Result<Status, String> {
        let v = self.chamar("strata_status", json!({})).await?;
        serde_json::from_value(v).map_err(|e| format!("Strata: status ilegível: {e}"))
    }

    pub async fn catalogo(&self) -> Result<Catalogo, String> {
        let v = self.chamar("strata_models", json!({})).await?;
        serde_json::from_value(v).map_err(|e| format!("Strata: catálogo ilegível: {e}"))
    }

    /// O plano de instalação (tamanho, disco, tempo), sem fazer nada.
    pub async fn plano(&self, pedido: &Pedido) -> Result<Value, String> {
        self.chamar("strata_install", pedido.argumentos(&self.dados(), false))
            .await
    }

    /// Começa o job que baixa e prepara o modelo. Ele segue sozinho; o
    /// andamento vem de [`Self::andamento`].
    pub async fn instalar(&self, pedido: &Pedido) -> Result<Value, String> {
        self.chamar("strata_install", pedido.argumentos(&self.dados(), true))
            .await
    }

    pub async fn andamento(&self) -> Result<Option<Andamento>, String> {
        let v = self
            .chamar("strata_install", json!({"progress_only": true}))
            .await?;
        Ok(andamento_de(&v))
    }

    /// Cancela o job de instalação. Os arquivos já baixados ficam (`.part`):
    /// instalar de novo retoma de onde parou.
    pub async fn cancelar(&self) -> Result<Value, String> {
        self.chamar("strata_install", json!({"cancel": true})).await
    }

    /// O que o Strata reconhece numa pasta ou arquivo que a pessoa já tem
    /// (um GGUF do Qwen3.6, por exemplo), sem baixar nada.
    pub async fn examinar(&self, caminho: &str) -> Result<Value, String> {
        self.chamar("strata_scan", json!({"path": caminho})).await
    }

    /// Sem `confirmar`, só o plano (o que sai e quanto libera).
    pub async fn remover(&self, modelo: &str, confirmar: bool) -> Result<Value, String> {
        self.chamar(
            "strata_remove",
            json!({"model": modelo, "confirm": confirmar}),
        )
        .await
    }
}

/// O que instalar: a família e o nome do tamanho como o catálogo mostra.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pedido {
    pub familia: String,
    /// O nome que o catálogo dá ao tamanho (`SQ-10`), não o id.
    pub modelo: String,
    pub contexto: Option<u64>,
}

impl Pedido {
    pub fn argumentos(&self, data_dir: &str, confirmar: bool) -> Value {
        let mut a = json!({
            "family": self.familia,
            "model": self.modelo,
            "data_dir": data_dir,
        });
        if let Some(c) = self.contexto {
            a["context"] = json!(c);
        }
        if confirmar {
            a["confirm"] = json!(true);
        }
        a
    }
}

/// `strata_status`, no que o app usa.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Status {
    pub summary: String,
    pub installed: Instalados,
    pub hardware: Value,
    pub recommendation: Value,
    pub install: Value,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Instalados {
    pub data_folder: String,
    pub models: Vec<Instalado>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Instalado {
    /// O id (`inkling-2-mini-sq-10`): o nome do modelo na API.
    pub model: String,
    /// O run config, relativo à pasta da instalação.
    pub config: String,
    pub context: Option<u64>,
    pub images: Option<String>,
    /// Arquivos completos e preparados: dá para servir.
    pub ready: bool,
    pub missing_files: Vec<Value>,
    pub disk_bytes: u64,
    pub last_used: Option<String>,
}

impl Instalado {
    /// Lê imagens?
    pub fn imagens(&self) -> bool {
        matches!(self.images.as_deref(), Some("on" | "yes" | "true"))
    }
}

// ------------------------------------------------------------ catálogo ---

/// `strata_models`: as famílias e os tamanhos, com o veredito do Strata
/// para este computador.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Catalogo {
    pub families: Vec<Familia>,
    pub contexts: Vec<u64>,
    pub recommendation: Option<Value>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Familia {
    pub family: String,
    pub title: String,
    pub about: String,
    pub experimental: bool,
    pub images: bool,
    pub sizes: Vec<Tamanho>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Tamanho {
    /// O nome que o `strata_install` aceita (`SQ-10`, `IQ3_S`…).
    pub model: String,
    /// O id do modelo instalado (`inkling-2-mini-sq-10`).
    pub id: String,
    pub about: String,
    pub download_gb: Option<f64>,
    pub ram_needed_gb: Option<f64>,
    pub experimental: bool,
    pub images: bool,
    /// `fits`, `may run slower` ou outra frase do Strata.
    pub on_this_pc: String,
    pub installed: bool,
    /// O resto, como veio: o detalhe de cada família (`qwen4`, `inkling`,
    /// `hy4`, `ling32`…), com o tamanho que a regra de memória do Strata
    /// recomenda e os avisos dele. A tela lê dali o selo "Recomendado".
    #[serde(flatten)]
    pub detalhes: serde_json::Map<String, Value>,
}

/// O veredito de um tamanho, como a tela o mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cabe {
    Cabe,
    MaisLento,
    NaoCabe,
}

impl Tamanho {
    pub fn cabe(&self) -> Cabe {
        let f = self.on_this_pc.to_ascii_lowercase();
        if f == "fits" {
            Cabe::Cabe
        } else if f.contains("slower") || f.contains("tight") {
            Cabe::MaisLento
        } else {
            Cabe::NaoCabe
        }
    }
}

// --------------------------------------------------------- instalação ---

/// `strata_install` com `progress_only`: como vai o job que baixa o modelo.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Andamento {
    pub running: bool,
    pub family: String,
    pub model: String,
    pub step: String,
    pub label: String,
    pub phase: String,
    /// `running`, `done`, `failed`, `cancelled`…
    pub result: String,
    pub download: Option<Download>,
    pub last_lines: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Download {
    pub done_gb: f64,
    pub total_gb: f64,
    pub percent: f64,
}

impl Andamento {
    /// Quanto do download já veio, de 0 a 100.
    ///
    /// Vale o `download.percent` do Strata; a linha de log
    /// (`Inkling-2-Mini-SQ-15.strata: 2.20 / 14.35 GB (15%)`) só completa
    /// quando o número estruturado ainda não chegou (fases sem `download`).
    pub fn percentual(&self) -> f64 {
        let estruturado = self.download.as_ref().map_or(0.0, |d| d.percent);
        let do_log = self
            .last_lines
            .iter()
            .rev()
            .find_map(|l| percentual_da_linha(l))
            .unwrap_or(0.0);
        estruturado.max(do_log).clamp(0.0, 100.0)
    }
}

/// O `(69%)` do fim de uma linha de download do Strata.
fn percentual_da_linha(linha: &str) -> Option<f64> {
    let l = linha.trim_end();
    let dentro = l.strip_suffix("%)")?;
    let inicio = dentro.rfind('(')?;
    let n: f64 = dentro[inicio + 1..].trim().parse().ok()?;
    (l.contains(" GB") || l.contains(" MB")).then_some(n)
}

/// O andamento dentro da resposta do `strata_install`, se houver job.
pub fn andamento_de(resposta: &Value) -> Option<Andamento> {
    resposta
        .get("install")
        .filter(|v| v.is_object())
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_catalogo_real_e_os_vereditos() {
        let c: Catalogo =
            serde_json::from_str(include_str!("../tests/fixtures/strata-models.json")).unwrap();
        assert!(c.families.len() >= 10);
        let inkling = c
            .families
            .iter()
            .find(|f| f.family == "inkling-2-mini")
            .unwrap();
        let sq10 = inkling.sizes.iter().find(|s| s.model == "SQ-10").unwrap();
        assert_eq!(sq10.id, "inkling-2-mini-sq-10");
        assert_eq!(sq10.cabe(), Cabe::Cabe);
        let q8 = c
            .families
            .iter()
            .flat_map(|f| &f.sizes)
            .find(|s| s.id == "unsloth-q8_0")
            .unwrap();
        assert_eq!(q8.cabe(), Cabe::MaisLento);
    }

    #[test]
    fn o_detalhe_da_familia_chega_a_tela() {
        let c: Catalogo =
            serde_json::from_str(include_str!("../tests/fixtures/strata-models.json")).unwrap();
        let balanced = c
            .families
            .iter()
            .flat_map(|f| &f.sizes)
            .find(|s| s.model == "Balanced")
            .unwrap();
        assert_eq!(balanced.detalhes["qwen4"]["recommended"], true);
        // E sai de novo para o front do mesmo jeito (flatten na ida e na volta).
        let saida = serde_json::to_value(balanced).unwrap();
        assert_eq!(saida["qwen4"]["recommended"], true);
        assert_eq!(saida["on_this_pc"], "fits");
    }

    #[test]
    fn erro_da_ferramenta_vira_a_frase_do_strata() {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "result": {
            "isError": true,
            "structuredContent": {"error": "model must be one of: SQ-10"},
            "content": [{"type": "text", "text": "x"}],
        }});
        assert_eq!(resultado(&msg).unwrap_err(), "model must be one of: SQ-10");
        let ok = json!({"id": 1, "result": {"content": [{"type": "text", "text": "{\"a\": 1}"}]}});
        assert_eq!(resultado(&ok).unwrap()["a"], 1);
    }

    #[test]
    fn o_pedido_sempre_leva_a_pasta_de_dados() {
        let p = Pedido {
            familia: "inkling-2-mini".into(),
            modelo: "SQ-10".into(),
            contexto: None,
        };
        let plano = p.argumentos("D:/modelos/Strata", false);
        assert_eq!(plano["data_dir"], "D:/modelos/Strata");
        assert!(plano.get("confirm").is_none() && plano.get("context").is_none());
        let vai = Pedido {
            contexto: Some(65536),
            ..p
        }
        .argumentos("D:/modelos/Strata", true);
        assert_eq!(vai["confirm"], true);
        assert_eq!(vai["context"], 65536);
    }

    #[test]
    fn le_os_instalados_do_status_real() {
        let s: Status =
            serde_json::from_str(include_str!("../tests/fixtures/strata-status.json")).unwrap();
        let m = &s.installed.models[0];
        assert_eq!(m.model, "inkling-2-mini-sq-10");
        assert_eq!(m.config, "strata-inkling-2-mini-sq-10.json");
        assert!(m.ready && m.imagens());
        assert_eq!(m.context, Some(131072));
    }

    #[test]
    fn le_o_andamento_real() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/fixtures/install-progress.json")).unwrap();
        let a = andamento_de(&v).unwrap();
        assert!(a.running);
        assert_eq!(a.phase, "download");
        assert!(a.download.as_ref().unwrap().total_gb > 10.0);
        assert!(a.percentual() > 0.0);
        let mut b = a.clone();
        b.download = None;
        b.last_lines
            .push("  Inkling-2-Mini-SQ-10.strata:   7.32 / 10.47 GB (69%)".into());
        assert_eq!(b.percentual(), 69.0);
        assert_eq!(percentual_da_linha("passo (3%)"), None);
        assert!(andamento_de(&json!({"summary": "no install"})).is_none());
    }
}
