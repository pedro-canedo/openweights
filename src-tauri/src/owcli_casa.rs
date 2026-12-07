//! Os bancos SQLite da casa do OwCLI (`~/.owcli`): quem os abre e como
//! se recuperar quando a abertura falha.
//!
//! Cada processo do OwCLI — a TUI de uma aba, ou o `app-server` que o app sobe
//! para ler o histórico — abre os mesmos bancos (`state_5.sqlite`,
//! `memories_1.sqlite`…) e, ao abrir, recupera o WAL deles. No Windows, dois
//! processos fazendo isso no mesmo instante esbarram: um arquivo mapeado por
//! um não pode ser truncado pelo outro, e o segundo morre com
//! `disk I/O error` (código 1546, `SQLITE_IOERR_TRUNCATE`). O Codex traduz
//! isso como "its local database appears to be damaged" — mas os bancos estão
//! íntegros. Acontecia toda vez que uma aba nova abria: a tela relê o
//! histórico logo em seguida, e o `app-server` subia junto com a TUI.
//!
//! Daí as duas peças:
//!
//! - [`abertura`]: uma trava para a abertura. A aba a segura por
//!   [`PRAZO_DA_ABERTURA`] depois de subir; o `app-server`, até responder ao
//!   `initialize`. Depois disso o SQLite cuida do acesso simultâneo.
//! - [`reparar`]: se mesmo assim uma aba sair na abertura com erro de banco,
//!   o app confere cada banco. Íntegro fica como está (a aba é só reaberta);
//!   danificado de verdade vai para a quarentena — renomeado, nunca apagado —
//!   e o OwCLI cria um novo na próxima abertura.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Mutex, OwnedMutexGuard};

/// Quanto a aba nova segura a trava: a TUI abre os bancos logo no começo,
/// antes de desenhar a primeira tela.
pub const PRAZO_DA_ABERTURA: Duration = Duration::from_secs(4);

fn trava() -> Arc<Mutex<()>> {
    static TRAVA: OnceLock<Arc<Mutex<()>>> = OnceLock::new();
    Arc::clone(TRAVA.get_or_init(|| Arc::new(Mutex::new(()))))
}

/// A vez de abrir os bancos da casa. Solte quando o processo já os abriu.
pub async fn abertura() -> OwnedMutexGuard<()> {
    trava().lock_owned().await
}

/// Segura a vez por [`PRAZO_DA_ABERTURA`] sem prender quem chamou.
pub fn soltar_depois(vez: OwnedMutexGuard<()>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PRAZO_DA_ABERTURA).await;
        drop(vez);
    });
}

/// O que o OwCLI escreve quando não consegue abrir os bancos da casa.
pub fn falhou_no_banco(saida: &str) -> bool {
    const SINAIS: &[&str] = &[
        "local database appears to be damaged",
        "failed to initialize sqlite local db",
        "failed to initialize state runtime",
    ];
    SINAIS.iter().any(|s| saida.contains(s))
}

/// O que [`reparar`] encontrou e fez.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Reparo {
    /// Bancos íntegros.
    pub integros: Vec<String>,
    /// Bancos danificados, movidos para `<nome>.danificado-<data>`.
    pub quarentena: Vec<String>,
    /// Bancos que não deu para conferir ou mover (aberto por outro
    /// programa, sem permissão): ficaram como estavam.
    pub falhas: Vec<String>,
}

/// Confere cada `*.sqlite` da casa e põe em quarentena só o que está
/// danificado de verdade (`quick_check` diferente de `ok`, ou o SQLite dizendo
/// que o arquivo não é banco ou está corrompido). Erro de outro tipo — banco
/// ocupado, disco — não é motivo para mexer em nada.
pub fn reparar(casa: &Path) -> Reparo {
    let mut reparo = Reparo::default();
    let Ok(entradas) = std::fs::read_dir(casa) else {
        return reparo;
    };
    let mut bancos: Vec<_> = entradas
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sqlite") && p.is_file())
        .collect();
    bancos.sort();
    let sufixo = format!("danificado-{}", carimbo());
    for banco in bancos {
        let nome = banco
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match conferir_copia(&banco) {
            Estado::Integro => reparo.integros.push(nome),
            Estado::Indeterminado(e) => {
                log::warn!("OwCLI: não deu para conferir {nome}: {e}");
                reparo.falhas.push(nome);
            }
            Estado::Danificado(motivo) => {
                log::warn!("OwCLI: {nome} danificado ({motivo}); vai para a quarentena");
                match quarentena(&banco, &sufixo) {
                    Ok(()) => reparo.quarentena.push(nome),
                    Err(e) => {
                        log::warn!("OwCLI: não deu para mover {nome}: {e}");
                        reparo.falhas.push(nome);
                    }
                }
            }
        }
    }
    reparo
}

enum Estado {
    Integro,
    Danificado(String),
    Indeterminado(String),
}

/// Confere uma cópia do banco (com o `-wal` e o `-shm`), nunca o original:
/// abrir um banco danificado já faz o SQLite descartar o `-wal` dele — as
/// últimas escritas, justamente o que a quarentena tem de guardar.
fn conferir_copia(banco: &Path) -> Estado {
    let Some(nome) = banco.file_name() else {
        return Estado::Indeterminado("sem nome".into());
    };
    let pasta = std::env::temp_dir().join(format!(
        "ow-owcli-conferir-{}-{}",
        std::process::id(),
        CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let copiar = || -> std::io::Result<std::path::PathBuf> {
        std::fs::create_dir_all(&pasta)?;
        let copia = pasta.join(nome);
        std::fs::copy(banco, &copia)?;
        for extra in ["-wal", "-shm"] {
            let mut de = banco.as_os_str().to_os_string();
            de.push(extra);
            let de = std::path::PathBuf::from(de);
            if de.exists() {
                let mut para = copia.as_os_str().to_os_string();
                para.push(extra);
                std::fs::copy(&de, std::path::PathBuf::from(para))?;
            }
        }
        Ok(copia)
    };
    let estado = match copiar() {
        Ok(copia) => conferir(&copia),
        Err(e) => Estado::Indeterminado(format!("cópia: {e}")),
    };
    let _ = std::fs::remove_dir_all(&pasta);
    estado
}

static CONTADOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn conferir(banco: &Path) -> Estado {
    use rusqlite::{Connection, ErrorCode, OpenFlags};
    let danificado = |e: &rusqlite::Error| {
        matches!(
            e.sqlite_error_code(),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        )
    };
    let conexao = match Connection::open_with_flags(
        banco,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(c) => c,
        Err(e) if danificado(&e) => return Estado::Danificado(e.to_string()),
        Err(e) => return Estado::Indeterminado(e.to_string()),
    };
    let _ = conexao.busy_timeout(Duration::from_secs(5));
    match conexao.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)) {
        Ok(r) if r == "ok" => Estado::Integro,
        Ok(r) => Estado::Danificado(r),
        Err(e) if danificado(&e) => Estado::Danificado(e.to_string()),
        Err(e) => Estado::Indeterminado(e.to_string()),
    }
}

/// Renomeia o banco e o `-wal`/`-shm` dele. O `-wal` vai junto porque pode
/// ter as últimas escritas: quem quiser recuperar algo precisa dos dois.
fn quarentena(banco: &Path, sufixo: &str) -> std::io::Result<()> {
    let com = |extra: &str| {
        let mut s = banco.as_os_str().to_os_string();
        s.push(extra);
        std::path::PathBuf::from(s)
    };
    std::fs::rename(banco, com(&format!(".{sufixo}")))?;
    for extra in ["-wal", "-shm"] {
        let p = com(extra);
        if p.exists() {
            let _ = std::fs::rename(&p, com(&format!("{extra}.{sufixo}")));
        }
    }
    Ok(())
}

/// `AAAAMMDD-HHMMSS` em UTC, para o nome da quarentena.
fn carimbo() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (dias, resto) = (s / 86_400, s % 86_400);
    let (a, m, d) = civil(dias as i64);
    format!(
        "{a:04}{m:02}{d:02}-{:02}{:02}{:02}",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

/// Dias desde 1970-01-01 → (ano, mês, dia), pelo algoritmo de Howard Hinnant.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_a_mensagem_do_codex() {
        let saida = "Codex couldn't start because its local database appears to be damaged.\r\n\
                     ERROR: failed to initialize sqlite local db at C:\\x\\state_5.sqlite";
        assert!(falhou_no_banco(saida));
        assert!(!falhou_no_banco("OwCLI v0.174.0\r\nmodel: local:qwen"));
    }

    #[test]
    fn data_civil() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_428), (2025, 12, 6));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }

    #[test]
    fn integro_fica_e_danificado_vai_para_a_quarentena_com_o_wal() {
        let casa = std::env::temp_dir().join(format!("ow-casa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&casa);
        std::fs::create_dir_all(&casa).unwrap();

        let bom = casa.join("state_5.sqlite");
        let c = rusqlite::Connection::open(&bom).unwrap();
        c.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES (1);")
            .unwrap();
        drop(c);

        let ruim = casa.join("memories_1.sqlite");
        std::fs::write(&ruim, vec![0xAB; 8192]).unwrap();
        std::fs::write(casa.join("memories_1.sqlite-wal"), b"wal").unwrap();
        // O que não é banco fica fora da conta.
        std::fs::write(casa.join("config.toml"), b"x = 1").unwrap();

        let r = reparar(&casa);
        assert_eq!(r.integros, vec!["state_5.sqlite".to_string()]);
        assert_eq!(r.quarentena, vec!["memories_1.sqlite".to_string()]);
        assert!(r.falhas.is_empty(), "{r:?}");

        assert!(bom.exists());
        assert!(!ruim.exists());
        let nomes: Vec<String> = std::fs::read_dir(&casa)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            nomes
                .iter()
                .any(|n| n.starts_with("memories_1.sqlite.danificado-")),
            "{nomes:?}"
        );
        assert!(
            nomes
                .iter()
                .any(|n| n.starts_with("memories_1.sqlite-wal.danificado-")),
            "{nomes:?}"
        );
        let _ = std::fs::remove_dir_all(&casa);
    }
}
