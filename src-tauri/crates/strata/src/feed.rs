//! O feed assinado do Strata (`strata-feed.json` + `strata-feed.json.sig`).
//!
//! É a raiz da confiança: a assinatura Ed25519 cobre os bytes exatos do
//! arquivo, e o feed traz o sha256 de cada pacote. O app só o usa para o
//! primeiro passo — baixar o Control —, porque daí em diante quem baixa motor e
//! Control novos é o `strata update`, que confere o mesmo feed com as mesmas
//! chaves embutidas nele.
//!
//! A chave pública fica neste código, e não é lida do pacote baixado: ler a
//! chave de dentro do que ela deveria verificar não verificaria nada.

use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};

/// Onde o Strata publica. Sempre a release mais nova (decisão de produto: o
/// Strata solta versão a cada dois ou três dias).
pub const BASE: &str = "https://github.com/Niko1221/Strata/releases/latest/download";

/// As chaves que assinam o feed: `strata_control/update_keys.json` do Strata.
pub const CHAVES: &[(&str, &str)] = &[(
    "5d1bc23abbeffd0d",
    "KjnXZB0T1r3dmBNot8h+c4rTicRtllg1LH9fUlTw4ZY=",
)];

/// O único formato que este app entende.
pub const SCHEMA: u64 = 1;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErroDoFeed {
    #[error("a assinatura do feed do Strata não confere: {0}")]
    Assinatura(String),
    /// O Strata mudou o formato do feed: o OpenWeights precisa de atualização.
    #[error("o feed do Strata está num formato novo ({0}); atualize o OpenWeights")]
    FormatoNovo(u64),
    #[error("o feed do Strata é mais antigo que o já aceito (sequência {veio} < {aceita})")]
    Antigo { veio: u64, aceita: u64 },
    #[error("o feed do Strata venceu em {0}")]
    Vencido(String),
    #[error("o feed do Strata está ilegível: {0}")]
    Ilegivel(String),
}

/// O que o app lê do feed. Campos que ele não usa ficam de fora: o feed
/// cresce a cada release, e um campo novo não pode quebrar a leitura.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Feed {
    pub schema_version: u64,
    pub sequence: u64,
    #[serde(default)]
    pub expires_at: Option<String>,
    pub control: Control,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Control {
    pub version: String,
    pub packages: Vec<Pacote>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Pacote {
    pub platform: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub installed_bytes: u64,
}

#[derive(Deserialize)]
struct Assinatura {
    alg: String,
    key_id: String,
    value: String,
}

/// O nome do Strata para esta máquina, ou `None` onde ele não roda: não há
/// motor de CPU, nem Vulkan, nem macOS Intel.
pub fn plataforma() -> Option<&'static str> {
    plataforma_de(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn plataforma_de(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("windows-x86_64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        _ => None,
    }
}

/// O Linux ARM tem o feed dele; o resto lê o comum.
pub fn nome_do_feed(plataforma: &str) -> &'static str {
    if plataforma == "linux-aarch64" {
        "strata-feed-linux-aarch64.json"
    } else {
        "strata-feed.json"
    }
}

/// Confere a assinatura e só então lê. Depois, as três guardas do próprio
/// Strata: formato conhecido, não vencido, e não mais antigo que o último
/// aceito (um feed velho reapresentado seria um downgrade).
pub fn verificar(
    payload: &[u8],
    assinatura: &[u8],
    chaves: &[(&str, &str)],
    ultima_sequencia: Option<u64>,
    agora_unix: u64,
) -> Result<Feed, ErroDoFeed> {
    let assinatura: Assinatura = serde_json::from_slice(strip_bom(assinatura))
        .map_err(|e| ErroDoFeed::Assinatura(format!("arquivo .sig ilegível: {e}")))?;
    if assinatura.alg != "ed25519" {
        return Err(ErroDoFeed::Assinatura(format!(
            "algoritmo {} desconhecido",
            assinatura.alg
        )));
    }
    let Some((_, publica)) = chaves.iter().find(|(id, _)| *id == assinatura.key_id) else {
        return Err(ErroDoFeed::Assinatura(format!(
            "chave {} desconhecida",
            assinatura.key_id
        )));
    };
    let b64 = base64::engine::general_purpose::STANDARD;
    let publica = b64
        .decode(publica)
        .map_err(|e| ErroDoFeed::Assinatura(format!("chave pública inválida: {e}")))?;
    let valor = b64
        .decode(assinatura.value.trim())
        .map_err(|e| ErroDoFeed::Assinatura(format!("assinatura inválida: {e}")))?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &publica)
        .verify(payload, &valor)
        .map_err(|_| ErroDoFeed::Assinatura("não bate com o conteúdo".into()))?;

    // Assinado: agora sim, o conteúdo merece ser lido. O formato vem antes do
    // resto, para um feed novo não virar "ilegível".
    let bruto: serde_json::Value = serde_json::from_slice(strip_bom(payload))
        .map_err(|e| ErroDoFeed::Ilegivel(e.to_string()))?;
    let schema = bruto["schema_version"].as_u64().unwrap_or(0);
    if schema != SCHEMA {
        return Err(ErroDoFeed::FormatoNovo(schema));
    }
    let feed: Feed =
        serde_json::from_value(bruto).map_err(|e| ErroDoFeed::Ilegivel(e.to_string()))?;
    if let Some(vence) = &feed.expires_at
        && unix_de_iso(vence).is_some_and(|t| t < agora_unix)
    {
        return Err(ErroDoFeed::Vencido(vence.clone()));
    }
    if let Some(aceita) = ultima_sequencia
        && feed.sequence < aceita
    {
        return Err(ErroDoFeed::Antigo {
            veio: feed.sequence,
            aceita,
        });
    }
    Ok(feed)
}

impl Feed {
    /// O pacote do Control para esta plataforma.
    pub fn control_para(&self, plataforma: &str) -> Option<&Pacote> {
        self.control
            .packages
            .iter()
            .find(|p| p.platform == plataforma)
    }
}

/// Endereço absoluto de um pacote. O feed dá o nome do arquivo (relativo à
/// release) ou uma URL do GitHub do Strata; qualquer outra coisa é recusada,
/// mesmo assinada — o app só baixa do Strata.
pub fn url_do_pacote(url: &str) -> Option<String> {
    if !url.contains("://") {
        if url.is_empty() || url.contains('/') || url.contains('\\') || url.contains("..") {
            return None;
        }
        return Some(format!("{BASE}/{url}"));
    }
    let minusculo = url.to_ascii_lowercase();
    minusculo
        .starts_with("https://github.com/niko1221/strata/releases/")
        .then(|| url.to_string())
}

fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)
}

/// `AAAA-MM-DDTHH:MM:SS…Z` em segundos desde a época. Sem `chrono` por um
/// campo só; um formato que não seja esse vira `None` (e não vence nada).
fn unix_de_iso(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (a, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    // Dias desde 1970-01-01 (Howard Hinnant, `days_from_civil`).
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let yoe = a - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let dias = era * 146_097 + doe - 719_468;
    u64::try_from(dias * 86_400 + h * 3600 + mi * 60 + se).ok()
}

/// O que o app lembra do feed entre uma abertura e outra.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Lembrado {
    pub sequencia: Option<u64>,
}

pub fn ler_lembrado(arquivo: &Path) -> Lembrado {
    std::fs::read(arquivo)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn gravar_lembrado(arquivo: &Path, lembrado: &Lembrado) -> std::io::Result<()> {
    if let Some(pai) = arquivo.parent() {
        std::fs::create_dir_all(pai)?;
    }
    let tmp = arquivo.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(lembrado).unwrap_or_default())?;
    std::fs::rename(tmp, arquivo)
}

/// Baixa o feed desta plataforma, confere e devolve, lembrando a sequência.
pub async fn buscar(
    cliente: &reqwest::Client,
    plataforma: &str,
    lembrado_em: &Path,
) -> Result<Feed, String> {
    let nome = nome_do_feed(plataforma);
    let pegar = |url: String| async move {
        let r = cliente
            .get(&url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("o feed do Strata não respondeu: {e}"))?;
        r.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("o feed do Strata não chegou inteiro: {e}"))
    };
    let payload = pegar(format!("{BASE}/{nome}")).await?;
    let assinatura = pegar(format!("{BASE}/{nome}.sig")).await?;
    let mut lembrado = ler_lembrado(lembrado_em);
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let feed = verificar(&payload, &assinatura, CHAVES, lembrado.sequencia, agora)
        .map_err(|e| e.to_string())?;
    if lembrado.sequencia != Some(feed.sequence) {
        lembrado.sequencia = Some(feed.sequence);
        if let Err(e) = gravar_lembrado(lembrado_em, &lembrado) {
            log::warn!("Strata: não deu para lembrar a sequência do feed: {e}");
        }
    }
    Ok(feed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn par() -> (Ed25519KeyPair, String) {
        let par = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        let publica = base64::engine::general_purpose::STANDARD.encode(par.public_key().as_ref());
        (par, publica)
    }

    fn assinar(par: &Ed25519KeyPair, payload: &[u8], key_id: &str) -> Vec<u8> {
        let valor = base64::engine::general_purpose::STANDARD.encode(par.sign(payload).as_ref());
        serde_json::to_vec(&serde_json::json!({"alg": "ed25519", "key_id": key_id, "value": valor}))
            .unwrap()
    }

    fn feed(sequence: u64, schema: u64, expires: Option<&str>) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "schema_version": schema,
            "sequence": sequence,
            "expires_at": expires,
            "channel": "stable",
            "campo_novo": {"ignorado": true},
            "control": {"version": "0.1.80", "packages": [{
                "platform": "windows-x86_64",
                "url": "strata-control-0.1.80-windows-x86_64.zip",
                "sha256": "ab",
                "size": 10,
                "entry": "strata.py",
            }]},
        }))
        .unwrap()
    }

    #[test]
    fn aceita_o_assinado_e_acha_o_control_da_plataforma() {
        let (par, publica) = par();
        let chaves = [("teste", publica.as_str())];
        let p = feed(156, 1, None);
        let f = verificar(&p, &assinar(&par, &p, "teste"), &chaves, Some(150), 0).unwrap();
        assert_eq!(f.sequence, 156);
        assert_eq!(f.control_para("windows-x86_64").unwrap().size, 10);
        assert!(f.control_para("macos-x86_64").is_none());
    }

    #[test]
    fn recusa_adulterado_chave_estranha_antigo_vencido_e_formato_novo() {
        let (par, publica) = par();
        let chaves = [("teste", publica.as_str())];
        let p = feed(156, 1, None);
        let sig = assinar(&par, &p, "teste");

        let mut adulterado = p.clone();
        adulterado[10] ^= 1;
        assert!(matches!(
            verificar(&adulterado, &sig, &chaves, None, 0),
            Err(ErroDoFeed::Assinatura(_))
        ));
        assert!(matches!(
            verificar(&p, &assinar(&par, &p, "outra"), &chaves, None, 0),
            Err(ErroDoFeed::Assinatura(_))
        ));
        assert_eq!(
            verificar(&p, &sig, &chaves, Some(157), 0),
            Err(ErroDoFeed::Antigo {
                veio: 156,
                aceita: 157
            })
        );
        let vencido = feed(156, 1, Some("2026-01-01T00:00:00Z"));
        assert!(matches!(
            verificar(
                &vencido,
                &assinar(&par, &vencido, "teste"),
                &chaves,
                None,
                1_800_000_000
            ),
            Err(ErroDoFeed::Vencido(_))
        ));
        let novo = feed(156, 2, None);
        assert_eq!(
            verificar(&novo, &assinar(&par, &novo, "teste"), &chaves, None, 0),
            Err(ErroDoFeed::FormatoNovo(2))
        );
    }

    #[test]
    fn o_feed_real_de_hoje_confere_com_a_chave_embutida() {
        let p = include_bytes!("../tests/fixtures/strata-feed.json");
        let sig = include_bytes!("../tests/fixtures/strata-feed.json.sig");
        let f = verificar(p, sig, CHAVES, None, 0).unwrap();
        assert!(f.sequence >= 156);
        for plat in ["windows-x86_64", "linux-x86_64", "macos-arm64"] {
            let c = f.control_para(plat).unwrap();
            assert_eq!(c.sha256.len(), 64, "{plat}");
            assert!(url_do_pacote(&c.url).is_some(), "{plat}");
        }
    }

    #[test]
    fn so_baixa_do_github_do_strata() {
        assert_eq!(
            url_do_pacote("strata-control-0.1.80-linux-x86_64.tar.gz").unwrap(),
            format!("{BASE}/strata-control-0.1.80-linux-x86_64.tar.gz")
        );
        assert!(
            url_do_pacote("https://github.com/Niko1221/Strata/releases/download/v0.2.25/x.tar.gz")
                .is_some()
        );
        assert!(url_do_pacote("https://evil.example/x.zip").is_none());
        assert!(url_do_pacote("../x.zip").is_none());
        assert!(url_do_pacote("http://github.com/Niko1221/Strata/releases/x").is_none());
    }

    #[test]
    fn plataformas_e_datas() {
        assert_eq!(plataforma_de("macos", "x86_64"), None);
        assert_eq!(plataforma_de("linux", "aarch64"), Some("linux-aarch64"));
        assert_eq!(
            nome_do_feed("linux-aarch64"),
            "strata-feed-linux-aarch64.json"
        );
        assert_eq!(unix_de_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_de_iso("2026-12-14T08:49:49Z"), Some(1_797_238_189));
        assert_eq!(unix_de_iso("ontem"), None);
    }
}
