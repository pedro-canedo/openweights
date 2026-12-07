//! O histórico do OwCLI, pelo `app-server` dele.
//!
//! O OwCLI grava cada conversa na casa dele (`OWCLI_HOME/sessions`), venha
//! ela da tela do app ou do `owcli` do terminal do sistema. Quem lê é o
//! próprio OwCLI: `owcli app-server` fala JSON-RPC, uma mensagem por linha,
//! pelo stdio. Cada consulta sobe o processo, faz `initialize`, os pedidos e
//! fecha o stdin, e o processo sai sozinho. São 0,1 s, então não compensa
//! manter um servidor vivo nem cuidar do ciclo de vida dele.
//!
//! O `app-server` não conversa com modelo: funciona com o gateway desligado.
//!
//! Excluir é em dois tempos, para caber um "Desfazer": `thread/archive` tira
//! a conversa da lista (e ela vai para `archived_sessions`), `thread/delete`
//! apaga de vez — inclusive a arquivada. `thread/unarchive` desfaz.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

/// Teto de uma consulta inteira (subir, conversar, sair).
const PRAZO: Duration = Duration::from_secs(10);
/// Quantas conversas a lista mostra.
const LIMITE: usize = 200;
/// O máximo que o `app-server` devolve por página (`THREAD_LIST_MAX_LIMIT`).
const POR_PAGINA: usize = 100;
/// Teto da varredura de pastas antes de apagar uma: 50 páginas. Quem tem
/// mais conversas que isso fica com a pasta (nunca se apaga no escuro).
const PAGINAS_DA_VARREDURA: usize = 50;

/// Uma conversa gravada do OwCLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessaoPassada {
    pub id: String,
    /// O nome dado pela pessoa, ou o começo da primeira mensagem.
    pub titulo: String,
    pub renomeada: bool,
    pub pasta: String,
    pub modelo: Option<String>,
    /// Segundos desde a época.
    pub atualizada_em: i64,
    /// A lista só traz as não arquivadas; o campo existe para a tela não
    /// precisar adivinhar.
    pub arquivada: bool,
}

/// Uma sessão com o `programa app-server`: os pedidos vão um a um, e cada
/// um espera a sua resposta (a seguinte pode depender dela, como o cursor
/// da próxima página).
struct Sessao {
    filho: Child,
    entrada: ChildStdin,
    saida: Lines<BufReader<ChildStdout>>,
    proximo: u64,
}

impl Sessao {
    async fn abrir(programa: &Path, args: &[&str], casa: &Path) -> Result<Self, String> {
        // A vez de abrir os bancos da casa, até o `initialize` responder (ver
        // `owcli_casa`): subir junto com a TUI de uma aba nova derrubava a aba.
        let _vez = crate::owcli_casa::abertura().await;
        let mut cmd = tokio::process::Command::new(programa);
        cmd.args(args)
            .env("OWCLI_HOME", casa)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        lr_proc::prepare(&mut cmd);
        let mut filho = lr_proc::spawn_supervised(&mut cmd).map_err(|e| format!("OwCLI: {e}"))?;
        let entrada = filho.stdin.take().ok_or("OwCLI sem stdin")?;
        let saida = BufReader::new(filho.stdout.take().ok_or("OwCLI sem stdout")?).lines();
        let mut s = Sessao {
            filho,
            entrada,
            saida,
            proximo: 1,
        };
        s.enviar(&[
            json!({
                "jsonrpc": "2.0",
                "id": 0,
                "method": "initialize",
                "params": { "clientInfo": {
                    "name": "openweights",
                    "title": "OpenWeights",
                    "version": env!("CARGO_PKG_VERSION"),
                } },
            }),
            json!({ "jsonrpc": "2.0", "method": "initialized" }),
        ])
        .await?;
        // Com a resposta do `initialize`, os bancos já estão abertos.
        s.esperar(0).await?;
        Ok(s)
    }

    async fn enviar(&mut self, linhas: &[Value]) -> Result<(), String> {
        let mut texto = String::new();
        for l in linhas {
            texto.push_str(&l.to_string());
            texto.push('\n');
        }
        self.entrada
            .write_all(texto.as_bytes())
            .await
            .map_err(|e| format!("OwCLI: {e}"))?;
        self.entrada
            .flush()
            .await
            .map_err(|e| format!("OwCLI: {e}"))
    }

    /// O `result` do pedido. As respostas vêm entremeadas de notificações.
    async fn pedir(&mut self, metodo: &str, params: Value) -> Result<Value, String> {
        let id = self.proximo;
        self.proximo += 1;
        self.enviar(&[json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params })])
            .await?;
        self.esperar(id).await
    }

    /// O `result` da resposta `id`, pulando notificações e respostas a
    /// pedidos anteriores; o erro de qualquer resposta para tudo.
    async fn esperar(&mut self, id: u64) -> Result<Value, String> {
        loop {
            let Some(linha) = self
                .saida
                .next_line()
                .await
                .map_err(|e| format!("OwCLI: {e}"))?
            else {
                return Err("o OwCLI fechou sem responder".to_string());
            };
            let Ok(msg) = serde_json::from_str::<Value>(&linha) else {
                continue;
            };
            let Some(de) = msg.get("id").and_then(Value::as_u64) else {
                continue; // notificação
            };
            if let Some(erro) = msg.get("error") {
                let texto = erro["message"].as_str().unwrap_or("erro desconhecido");
                return Err(format!("OwCLI: {texto}"));
            }
            if de == id {
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    /// Sem stdin, o app-server termina sozinho.
    async fn fechar(mut self) {
        drop(self.entrada);
        let _ = tokio::time::timeout(Duration::from_secs(2), self.filho.wait()).await;
    }
}

/// Uma conversa JSON-RPC curta com `programa app-server`: devolve o
/// `result` de cada pedido, na ordem.
pub async fn conversar(
    programa: &Path,
    args: &[&str],
    casa: &Path,
    pedidos: &[(&str, Value)],
) -> Result<Vec<Value>, String> {
    tokio::time::timeout(PRAZO, async {
        let mut s = Sessao::abrir(programa, args, casa).await?;
        let mut resultados = Vec::with_capacity(pedidos.len());
        for (metodo, params) in pedidos {
            resultados.push(s.pedir(metodo, params.clone()).await?);
        }
        s.fechar().await;
        Ok(resultados)
    })
    .await
    .map_err(|_| "o OwCLI não respondeu a tempo".to_string())?
}

/// O primeiro trecho da primeira mensagem, numa linha só.
fn resumo(preview: &str) -> String {
    const MAX: usize = 80;
    let linha = preview.split_whitespace().collect::<Vec<_>>().join(" ");
    if linha.chars().count() <= MAX {
        return linha;
    }
    let mut curto: String = linha.chars().take(MAX - 1).collect();
    curto.push('…');
    curto
}

/// Uma conversa (`Thread` do protocolo). `None` se não tem id, ou se não tem
/// mensagem nenhuma — não há o que retomar.
pub fn sessao_de(t: &Value, arquivada: bool) -> Option<SessaoPassada> {
    let id = t["id"].as_str()?.to_string();
    let nome = t["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
    let titulo = match nome {
        Some(n) => n.to_string(),
        None => resumo(t["preview"].as_str().unwrap_or_default()),
    };
    if titulo.is_empty() {
        return None;
    }
    Some(SessaoPassada {
        id,
        titulo,
        renomeada: nome.is_some(),
        pasta: t["cwd"].as_str().unwrap_or_default().to_string(),
        modelo: t["model"].as_str().map(str::to_string),
        atualizada_em: t["updatedAt"].as_i64().unwrap_or_default(),
        arquivada,
    })
}

/// As conversas de uma resposta do `thread/list`.
#[cfg(test)]
pub fn sessoes_de(resposta: &Value) -> Vec<SessaoPassada> {
    let Some(lista) = resposta["data"].as_array() else {
        return Vec::new();
    };
    lista.iter().filter_map(|t| sessao_de(t, false)).collect()
}

/// Todas as origens de conversa do protocolo (`ThreadSourceKind`). Sem
/// filtro, o `thread/list` só traz as interativas e as da fonte padrão.
const TODAS_AS_ORIGENS: &[&str] = &[
    "cli",
    "vscode",
    "exec",
    "appServer",
    "subAgent",
    "subAgentReview",
    "subAgentCompact",
    "subAgentThreadSpawn",
    "subAgentOther",
    "unknown",
];

/// Páginas do `thread/list` até `ate` conversas ou `paginas` páginas,
/// seguindo o `nextCursor`. Devolve as conversas cruas e se ficou algo de
/// fora. Com `tudo`, entram as de qualquer fonte e origem (subagentes
/// inclusive): é a varredura de quem vai apagar uma pasta.
async fn paginar(
    s: &mut Sessao,
    arquivadas: bool,
    tudo: bool,
    ate: usize,
    paginas: usize,
) -> Result<(Vec<Value>, bool), String> {
    let mut todas = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..paginas {
        let falta = ate.saturating_sub(todas.len()).min(POR_PAGINA);
        if falta == 0 {
            return Ok((todas, true));
        }
        let mut params = json!({
            "limit": falta,
            "sortKey": "updated_at",
            "archived": arquivadas,
        });
        if let Some(c) = &cursor {
            params["cursor"] = json!(c);
        }
        if tudo {
            params["modelProviders"] = json!([]);
            params["sourceKinds"] = json!(TODAS_AS_ORIGENS);
        }
        let r = s.pedir("thread/list", params).await?;
        todas.extend(r["data"].as_array().cloned().unwrap_or_default());
        match r["nextCursor"].as_str() {
            Some(c) if !c.is_empty() && cursor.as_deref() != Some(c) => cursor = Some(c.into()),
            _ => return Ok((todas, false)),
        }
    }
    Ok((todas, true))
}

/// As conversas gravadas, a mais recente primeiro (até [`LIMITE`]).
pub async fn listar(programa: &Path, casa: &Path) -> Result<Vec<SessaoPassada>, String> {
    tokio::time::timeout(PRAZO, async {
        let mut s = Sessao::abrir(programa, &["app-server"], casa).await?;
        let (cruas, _) = paginar(&mut s, false, false, LIMITE, LIMITE.div_ceil(POR_PAGINA)).await?;
        s.fechar().await;
        Ok(cruas.iter().filter_map(|t| sessao_de(t, false)).collect())
    })
    .await
    .map_err(|_| "o OwCLI não respondeu a tempo".to_string())?
}

pub async fn renomear(programa: &Path, casa: &Path, id: &str, nome: &str) -> Result<(), String> {
    conversar(
        programa,
        &["app-server"],
        casa,
        &[(
            "thread/name/set",
            json!({ "threadId": id, "name": nome.trim() }),
        )],
    )
    .await
    .map(|_| ())
}

/// O erro do `app-server` para uma conversa que não existe: "no rollout
/// found…" (`archive`, `delete`), "no archived rollout found…"
/// (`unarchive`, quando ela não está arquivada) e "thread not loaded"
/// (`read`).
pub fn erro_de_inexistente(erro: &str) -> bool {
    erro.contains("rollout found for thread id") || erro.contains("thread not loaded")
}

/// O erro do `app-server` para uma conversa que outro processo está
/// escrevendo (a trava de escrita do OwCLI): uma aba que a retomou pelo
/// `/resume`, ou o `owcli` do terminal do sistema.
pub fn erro_de_aba_aberta(erro: &str) -> bool {
    erro.contains("already has an active writer")
}

/// Onde e quando uma conversa nasceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origem {
    pub pasta: String,
    /// Segundos desde a época.
    pub criada_em: i64,
}

/// A pasta e a data de uma conversa, arquivada ou não. `None` se ela não
/// existe mais.
pub async fn origem(programa: &Path, casa: &Path, id: &str) -> Result<Option<Origem>, String> {
    match conversar(
        programa,
        &["app-server"],
        casa,
        &[("thread/read", json!({ "threadId": id }))],
    )
    .await
    {
        Ok(r) => {
            let t = &r[0]["thread"];
            Ok(Some(Origem {
                pasta: t["cwd"].as_str().unwrap_or_default().to_string(),
                criada_em: t["createdAt"].as_i64().unwrap_or_default(),
            }))
        }
        Err(e) if erro_de_inexistente(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Tira a conversa da lista (o primeiro tempo do excluir).
pub async fn arquivar(programa: &Path, casa: &Path, id: &str) -> Result<(), String> {
    conversar(
        programa,
        &["app-server"],
        casa,
        &[("thread/archive", json!({ "threadId": id }))],
    )
    .await
    .map(|_| ())
}

/// Devolve a conversa arquivada à lista (o "Desfazer").
pub async fn desarquivar(
    programa: &Path,
    casa: &Path,
    id: &str,
) -> Result<Option<SessaoPassada>, String> {
    let r = conversar(
        programa,
        &["app-server"],
        casa,
        &[("thread/unarchive", json!({ "threadId": id }))],
    )
    .await?;
    Ok(sessao_de(&r[0]["thread"], false))
}

/// Apaga a conversa de vez (arquivada ou não) e devolve as pastas de todas
/// as que sobraram, arquivadas inclusive — quem decide se a pasta da
/// excluída pode ir embora precisa saber se alguma outra ainda a usa.
/// `None` no lugar das pastas quando a varredura não coube no teto: aí
/// ninguém deve apagar pasta nenhuma.
pub async fn excluir(
    programa: &Path,
    casa: &Path,
    id: &str,
) -> Result<Option<Vec<String>>, String> {
    excluir_e_varrer(programa, &["app-server"], casa, id).await
}

/// O `thread/delete` tem o prazo de uma consulta, e o erro dele sobe. A
/// varredura vem depois, com prazo próprio: o que der errado nela (erro ou
/// tempo) não desfaz o delete que já aconteceu — vira `None`, e a pasta fica.
async fn excluir_e_varrer(
    programa: &Path,
    args: &[&str],
    casa: &Path,
    id: &str,
) -> Result<Option<Vec<String>>, String> {
    let mut s = tokio::time::timeout(PRAZO, async {
        let mut s = Sessao::abrir(programa, args, casa).await?;
        s.pedir("thread/delete", json!({ "threadId": id })).await?;
        Ok::<_, String>(s)
    })
    .await
    .map_err(|_| "o OwCLI não respondeu a tempo".to_string())??;
    let pastas = match tokio::time::timeout(PRAZO * 3, pastas_de_todas(&mut s)).await {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            log::warn!("OwCLI: {id} foi excluída, mas a varredura das pastas falhou: {e}");
            None
        }
        Err(_) => {
            log::warn!("OwCLI: {id} foi excluída, mas a varredura das pastas não terminou a tempo");
            None
        }
    };
    s.fechar().await;
    Ok(pastas)
}

/// As pastas de todas as conversas, arquivadas inclusive; `None` se passou
/// do teto.
async fn pastas_de_todas(s: &mut Sessao) -> Result<Option<Vec<String>>, String> {
    let mut pastas = Vec::new();
    let mut completa = true;
    for arquivadas in [false, true] {
        let (cruas, cortou) = paginar(
            s,
            arquivadas,
            true,
            PAGINAS_DA_VARREDURA * POR_PAGINA,
            PAGINAS_DA_VARREDURA,
        )
        .await?;
        completa &= !cortou;
        pastas.extend(
            cruas
                .iter()
                .filter_map(|t| t["cwd"].as_str().map(str::to_string)),
        );
    }
    Ok(completa.then_some(pastas))
}

/// Os ids das conversas arquivadas, de qualquer fonte e origem. `None`
/// quando a varredura não coube no teto: aí não se sabe quais estão.
pub async fn arquivadas(
    programa: &Path,
    casa: &Path,
) -> Result<Option<std::collections::HashSet<String>>, String> {
    tokio::time::timeout(PRAZO * 3, async {
        let mut s = Sessao::abrir(programa, &["app-server"], casa).await?;
        let (cruas, cortou) = paginar(
            &mut s,
            true,
            true,
            PAGINAS_DA_VARREDURA * POR_PAGINA,
            PAGINAS_DA_VARREDURA,
        )
        .await?;
        s.fechar().await;
        Ok((!cortou).then(|| {
            cruas
                .iter()
                .filter_map(|t| t["id"].as_str().map(str::to_string))
                .collect()
        }))
    })
    .await
    .map_err(|_| "o OwCLI não respondeu a tempo".to_string())?
}

/// Um id de conversa que pode ir para a linha de comando sem virar opção.
pub fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lista_usa_o_nome_ou_o_comeco_da_primeira_mensagem() {
        let r = json!({ "data": [
            { "id": "a1", "name": "Refatorar o parser", "preview": "oi", "cwd": "/p/api",
              "model": "local:qwen", "updatedAt": 20 },
            { "id": "b2", "name": null, "preview": "  Conserte\no teste   que falha ",
              "cwd": "/p/web", "updatedAt": 10 },
            { "id": "c3", "name": "  ", "preview": "", "cwd": "/p", "updatedAt": 5 },
        ] });
        let s = sessoes_de(&r);
        assert_eq!(s.len(), 2, "sem mensagem não entra");
        assert_eq!(s[0].titulo, "Refatorar o parser");
        assert!(s[0].renomeada);
        assert_eq!(s[0].modelo.as_deref(), Some("local:qwen"));
        assert_eq!(s[1].titulo, "Conserte o teste que falha");
        assert!(!s[1].renomeada);
        assert_eq!(s[1].pasta, "/p/web");
        assert_eq!(s[1].atualizada_em, 10);
        assert!(!s[1].arquivada);
    }

    #[test]
    fn a_primeira_mensagem_longa_e_cortada() {
        let longa = "palavra ".repeat(30);
        let t = resumo(&longa);
        assert_eq!(t.chars().count(), 80);
        assert!(t.ends_with('…'));
    }

    #[test]
    fn so_id_de_conversa_vai_para_a_linha_de_comando() {
        assert!(id_valido("01a0e747-cde3-79e1-bd44-168d74d9976c"));
        assert!(!id_valido("--sandbox"));
        assert!(!id_valido("a b"));
        assert!(!id_valido(""));
        assert!(!id_valido("../x"));
    }

    #[test]
    fn os_erros_de_conversa_que_nao_existe() {
        assert!(erro_de_inexistente(
            "OwCLI: no rollout found for thread id 019a"
        ));
        assert!(erro_de_inexistente(
            "OwCLI: no archived rollout found for thread id 019a"
        ));
        assert!(erro_de_inexistente("OwCLI: thread not loaded: 019a"));
        assert!(!erro_de_inexistente("o OwCLI não respondeu a tempo"));
        assert!(erro_de_aba_aberta(
            "OwCLI: thread 019a already has an active writer"
        ));
        assert!(!erro_de_aba_aberta(
            "OwCLI: no rollout found for thread id 019a"
        ));
    }

    /// Um app-server de mentira que apaga e depois falha na lista: a
    /// conversa já foi, então não é erro — só não se sabe das pastas.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_varredura_que_falha_depois_do_delete_nao_vira_erro() {
        let dir = std::env::temp_dir().join(format!("owcli-del-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = r#"read a; read b; echo '{"id":0,"result":{}}'
read c; echo '{"id":1,"result":{}}'
read d; echo '{"id":2,"error":{"message":"a lista falhou"}}'
read e"#;
        let r = excluir_e_varrer(Path::new("sh"), &["-c", script], &dir, "x1")
            .await
            .unwrap();
        assert_eq!(r, None);

        let script = r#"read a; read b; echo '{"id":0,"result":{}}'
read c; echo '{"id":1,"error":{"message":"o delete falhou"}}'
read d"#;
        let erro = excluir_e_varrer(Path::new("sh"), &["-c", script], &dir, "x1")
            .await
            .unwrap_err();
        assert!(erro.contains("o delete falhou"), "{erro}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Um app-server de mentira: responde ao `initialize`, solta uma
    /// notificação e responde ao pedido; sai quando o stdin fecha.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_conversa_ignora_notificacoes_e_devolve_o_resultado() {
        let dir = std::env::temp_dir().join(format!("owcli-hist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = r#"read a; echo '{"id":0,"result":{}}'; read b; read c
echo '{"method":"remoteControl/status/changed","params":{}}'
echo '{"id":1,"result":{"data":[{"id":"x1","preview":"oi","cwd":"/p","updatedAt":3}]}}'
read d"#;
        let r = conversar(
            Path::new("sh"),
            &["-c", script],
            &dir,
            &[("thread/list", json!({}))],
        )
        .await
        .unwrap();
        let s = sessoes_de(&r[0]);
        assert_eq!(s[0].id, "x1");
        assert_eq!(s[0].titulo, "oi");

        let erro = conversar(
            Path::new("sh"),
            &["-c", r#"read a; echo '{"id":0,"result":{}}'; read b; read c; echo '{"id":1,"error":{"message":"thread not found"}}'"#],
            &dir,
            &[("thread/name/set", json!({}))],
        )
        .await
        .unwrap_err();
        assert!(erro.contains("thread not found"), "{erro}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Um app-server de mentira com duas páginas: a segunda só vem com o
    /// cursor da primeira.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_lista_segue_o_cursor() {
        let dir = std::env::temp_dir().join(format!("owcli-pag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = r#"read a; read b; echo '{"id":0,"result":{}}'
read c; echo '{"id":1,"result":{"data":[{"id":"a","preview":"um","cwd":"/p","updatedAt":2}],"nextCursor":"k1"}}'
read d; case "$d" in *'"cursor":"k1"'*) echo '{"id":2,"result":{"data":[{"id":"b","preview":"dois","cwd":"/q","updatedAt":1}],"nextCursor":null}}';; *) echo '{"id":2,"error":{"message":"sem cursor"}}';; esac
read e"#;
        let s = listar_com(Path::new("sh"), &["-c", script], &dir)
            .await
            .unwrap();
        let ids: Vec<&str> = s.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    async fn listar_com(
        programa: &Path,
        args: &[&str],
        casa: &Path,
    ) -> Result<Vec<SessaoPassada>, String> {
        let mut s = Sessao::abrir(programa, args, casa).await?;
        let (cruas, _) = paginar(&mut s, false, false, LIMITE, 2).await?;
        s.fechar().await;
        Ok(cruas.iter().filter_map(|t| sessao_de(t, false)).collect())
    }
}
