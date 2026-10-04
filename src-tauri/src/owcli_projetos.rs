//! Projetos do OwCLI: um nome e uma pasta, como no claude.ai.
//!
//! A conversa de um projeto abre com `--cd` na pasta dele, e é por esse `cwd`
//! que a tela agrupa o histórico. O projeto pode nascer com pasta nova
//! (`~/OwCLI/projetos/<nome>`) ou apontar para uma que já existe.
//!
//! Que pasta pode ser de projeto: o agente escreve nela, então valem as mesmas
//! regras que tiraram a pasta pessoal do padrão. Fica de fora:
//!
//! - a pasta pessoal e tudo que a contém (`C:\Users`, a raiz do disco);
//! - `~/OwCLI` e o que mora nela, exceto `~/OwCLI/projetos/<nome>`. As outras
//!   filhas são as pastas avulsas, que o app apaga junto com a conversa: um
//!   projeto apontando para uma delas perderia os arquivos quando aquela
//!   conversa fosse excluída. E `~/OwCLI/projetos` inteira conteria todos os
//!   outros projetos. `projetos/<nome>` continua aceita porque tirar um
//!   projeto da lista não apaga a pasta, e a pessoa pode querer trazê-lo de
//!   volta;
//! - a pasta que já é de outro projeto.
//!
//! Tirar da lista nunca apaga arquivo.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::commands_terminal::{mesma_pasta, raiz_owcli};
use crate::state::AppState;

/// O tamanho máximo do nome de um projeto.
const NOME_MAX: usize = 80;
/// O tamanho máximo do nome da pasta que nasce do nome do projeto.
const SLUG_MAX: usize = 40;

/// Um projeto como a tela recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjetoOwcli {
    pub id: String,
    pub nome: String,
    pub pasta: String,
    /// Segundos desde a época.
    pub criado_em: i64,
    /// A pasta sumiu (apagada, disco desligado, import de outra máquina): a
    /// tela mostra o projeto esmaecido.
    pub pasta_existe: bool,
}

impl From<lr_store::owcli_projects::OwcliProjectRow> for ProjetoOwcli {
    fn from(p: lr_store::owcli_projects::OwcliProjectRow) -> Self {
        let pasta_existe = Path::new(&p.path).is_dir();
        Self {
            id: p.id,
            nome: p.name,
            pasta: p.path,
            criado_em: p.created_at,
            pasta_existe,
        }
    }
}

/// O nome que a pessoa deu, conferido.
pub fn nome_valido(nome: &str) -> Result<String, String> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Err("owcli-projeto-nome: dê um nome ao projeto.".into());
    }
    if nome.chars().count() > NOME_MAX || nome.chars().any(char::is_control) {
        return Err(format!(
            "owcli-projeto-nome: use um nome de até {NOME_MAX} caracteres, numa linha só."
        ));
    }
    Ok(nome.to_string())
}

/// Nomes que o Windows reserva para dispositivos, em qualquer pasta.
fn reservado_no_windows(nome: &str) -> bool {
    let n = nome.to_ascii_uppercase();
    matches!(n.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((n.starts_with("COM") || n.starts_with("LPT"))
            && n.len() == 4
            && n.as_bytes()[3].is_ascii_digit())
}

/// O nome da pasta que nasce do nome do projeto: minúsculas, sem acento, só
/// letras, números e `-`. "Meu Site (v2)" → `meu-site-v2`.
pub fn slug(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let mut s: String = s.chars().take(SLUG_MAX).collect();
    while s.ends_with('-') {
        s.pop();
    }
    if s.is_empty() {
        return "projeto".into();
    }
    if reservado_no_windows(&s) {
        return format!("projeto-{s}");
    }
    s
}

/// O caminho canônico, sem o `\\?\` que o Windows põe na frente (uma pasta
/// que não existe não tem forma canônica e fica como veio). Assim as duas
/// formas se comparam.
fn canonico(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let texto = c.to_string_lossy();
    match texto.strip_prefix(r"\\?\") {
        Some(resto) if !resto.starts_with("UNC\\") => PathBuf::from(resto),
        _ => c,
    }
}

/// `dentro` é `pasta` ou mora nela (por componentes; no Windows sem caixa).
fn contem(pasta: &Path, dentro: &Path) -> bool {
    if cfg!(windows) {
        let baixa = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        baixa(dentro).starts_with(baixa(pasta))
    } else {
        dentro.starts_with(pasta)
    }
}

/// Por que `pasta` não pode ser de um projeto, ou `None` se pode. As regras
/// estão no topo do módulo. A pasta pode não existir (import de outra
/// máquina): aí valem as mesmas regras sobre o caminho escrito.
pub fn motivo_para_recusar(pessoal: &Path, raiz: &Path, pasta: &Path) -> Option<String> {
    if !pasta.is_absolute() || pasta.components().any(|c| c == Component::ParentDir) {
        return Some("use o caminho completo da pasta, sem \"..\"".into());
    }
    let p = canonico(pasta);
    if p.parent().is_none() {
        return Some("a raiz do disco não pode ser a pasta de um projeto".into());
    }
    let pessoal = canonico(pessoal);
    if contem(&p, &pessoal) {
        return Some(
            "a pasta pessoal (ou uma que a contém) não pode ser a pasta de um projeto".into(),
        );
    }
    let raiz = canonico(raiz);
    if contem(&raiz, &p) {
        let projetos = raiz.join("projetos");
        if p.parent().is_some_and(|pai| mesma_pasta(pai, &projetos)) {
            return None;
        }
        return Some(format!(
            "dentro de {} só as pastas de projetos/ podem ser de projeto; as outras são das conversas avulsas",
            raiz.display()
        ));
    }
    if contem(&p, &raiz) {
        return Some(format!(
            "a pasta contém {}, onde moram as conversas do agente",
            raiz.display()
        ));
    }
    None
}

/// O projeto que já usa `pasta`, se houver (a mesma pasta escrita de outro
/// jeito também conta).
fn dono_da_pasta<'a>(
    projetos: &'a [lr_store::owcli_projects::OwcliProjectRow],
    pasta: &Path,
) -> Option<&'a lr_store::owcli_projects::OwcliProjectRow> {
    let p = canonico(pasta);
    projetos
        .iter()
        .find(|o| mesma_pasta(&canonico(Path::new(&o.path)), &p))
}

/// Cria `projetos/<slug>`, ou `<slug>-2`, `-3`… se já houver uma pasta (ou
/// um projeto) com esse nome. `create_dir` falha se a pasta existe: dois
/// cliques ao mesmo tempo nunca dividem a pasta.
fn criar_pasta_do_projeto(
    raiz: &Path,
    nome: &str,
    projetos: &[lr_store::owcli_projects::OwcliProjectRow],
) -> Result<PathBuf, String> {
    let base = raiz.join("projetos");
    std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    let s = slug(nome);
    for n in 1..=999u32 {
        let candidato = if n == 1 {
            base.join(&s)
        } else {
            base.join(format!("{s}-{n}"))
        };
        if dono_da_pasta(projetos, &candidato).is_some() {
            continue;
        }
        match std::fs::create_dir(&candidato) {
            Ok(()) => return Ok(candidato),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", candidato.display())),
        }
    }
    Err("owcli-projeto-pasta: já há projetos demais com esse nome; escolha outro.".into())
}

/// Um id de projeto: 16 hex aleatórios.
fn novo_id() -> Result<String, String> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// O que `criar` precisa saber da máquina.
pub struct Lugares {
    pub pessoal: PathBuf,
    pub raiz: PathBuf,
}

pub fn lugares(app: &AppHandle) -> Result<Lugares, String> {
    Ok(Lugares {
        pessoal: app
            .path()
            .home_dir()
            .map_err(|e| format!("sem pasta pessoal: {e}"))?,
        raiz: raiz_owcli(app)?,
    })
}

/// Cria o projeto: com `pasta`, aponta para ela; sem, cria uma nova.
pub fn criar(
    store: &lr_store::Store,
    lugares: &Lugares,
    nome: &str,
    pasta: Option<&str>,
) -> Result<ProjetoOwcli, String> {
    let nome = nome_valido(nome)?;
    let projetos = store.list_owcli_projects().map_err(|e| e.to_string())?;
    let pasta = match pasta.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            let p = PathBuf::from(p);
            if !p.is_dir() {
                return Err(format!(
                    "owcli-projeto-pasta: a pasta {} não existe.",
                    p.display()
                ));
            }
            if let Some(motivo) = motivo_para_recusar(&lugares.pessoal, &lugares.raiz, &p) {
                return Err(format!("owcli-projeto-pasta: {motivo}."));
            }
            if let Some(outro) = dono_da_pasta(&projetos, &p) {
                return Err(format!(
                    "owcli-projeto-pasta: a pasta {} já é do projeto \"{}\".",
                    p.display(),
                    outro.name
                ));
            }
            p
        }
        None => criar_pasta_do_projeto(&lugares.raiz, &nome, &projetos)?,
    };
    let id = novo_id()?;
    let texto = pasta.to_string_lossy();
    store
        .add_owcli_project(&id, &nome, &texto)
        .map_err(|e| e.to_string())?;
    store
        .owcli_project(&id)
        .map_err(|e| e.to_string())?
        .map(ProjetoOwcli::from)
        .ok_or_else(|| "o projeto não foi gravado".to_string())
}

/// Um projeto vindo do import da configuração (já conferido): a pasta que já
/// é de um projeto só muda o nome dele; a nova entra. `true` se entrou.
pub fn importar_projeto(store: &lr_store::Store, nome: &str, pasta: &str) -> Result<bool, String> {
    let projetos = store.list_owcli_projects().map_err(|e| e.to_string())?;
    if let Some(dono) = dono_da_pasta(&projetos, Path::new(pasta)) {
        store
            .rename_owcli_project(&dono.id, nome)
            .map_err(|e| e.to_string())?;
        return Ok(false);
    }
    store
        .upsert_owcli_project_by_path(&novo_id()?, nome, pasta)
        .map_err(|e| e.to_string())
}

/// Os projetos, por nome, com a marca de pasta que sumiu.
#[tauri::command]
pub async fn owcli_projetos(state: State<'_, AppState>) -> Result<Vec<ProjetoOwcli>, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        Ok(store
            .list_owcli_projects()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(ProjetoOwcli::from)
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn owcli_projeto_criar(
    app: AppHandle,
    state: State<'_, AppState>,
    nome: String,
    pasta: Option<String>,
) -> Result<ProjetoOwcli, String> {
    let lugares = lugares(&app)?;
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || criar(&store, &lugares, &nome, pasta.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

/// Só o nome muda; a pasta fica onde está.
#[tauri::command]
pub async fn owcli_projeto_renomear(
    state: State<'_, AppState>,
    id: String,
    nome: String,
) -> Result<(), String> {
    let nome = nome_valido(&nome)?;
    if state
        .store
        .rename_owcli_project(&id, &nome)
        .map_err(|e| e.to_string())?
    {
        Ok(())
    } else {
        Err("owcli-projeto-inexistente: este projeto não existe mais.".into())
    }
}

/// Tira o projeto da lista. NUNCA apaga a pasta nem as conversas: elas
/// passam a aparecer entre as avulsas.
#[tauri::command]
pub async fn owcli_projeto_remover(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .store
        .remove_owcli_project(&id)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma pasta de teste com uma "pasta pessoal" e o `OwCLI` dentro dela.
    struct Maquina {
        base: PathBuf,
        lugares: Lugares,
    }
    impl Maquina {
        fn nova(nome: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "ow-projetos-{nome}-{}-{}",
                std::process::id(),
                novo_id().unwrap()
            ));
            let pessoal = base.join("casa");
            std::fs::create_dir_all(&pessoal).unwrap();
            let raiz = pessoal.join("OwCLI");
            Maquina {
                base,
                lugares: Lugares { pessoal, raiz },
            }
        }
    }
    impl Drop for Maquina {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn o_slug_do_nome() {
        assert_eq!(slug("Meu Site (v2)"), "meu-site-v2");
        assert_eq!(slug("  Ação Útil!! "), "acao-util");
        assert_eq!(slug("日本"), "projeto");
        assert_eq!(slug("---"), "projeto");
        assert_eq!(slug("CON"), "projeto-con");
        assert_eq!(slug("com1"), "projeto-com1");
        assert_eq!(slug("console"), "console");
        let longo = slug(&"palavra ".repeat(20));
        assert!(longo.len() <= SLUG_MAX && !longo.ends_with('-'), "{longo}");
    }

    #[test]
    fn o_nome_e_conferido() {
        assert_eq!(nome_valido("  site ").unwrap(), "site");
        assert!(nome_valido("   ").is_err());
        assert!(nome_valido("a\nb").is_err());
        assert!(nome_valido(&"x".repeat(NOME_MAX + 1)).is_err());
    }

    #[test]
    fn sem_pasta_nasce_em_projetos_com_sufixo_quando_ja_existe() {
        let m = Maquina::nova("nova");
        let s = lr_store::Store::open_in_memory().unwrap();
        let a = criar(&s, &m.lugares, "Meu Site", None).unwrap();
        assert!(a.pasta_existe);
        assert_eq!(
            PathBuf::from(&a.pasta),
            m.lugares.raiz.join("projetos").join("meu-site")
        );
        let b = criar(&s, &m.lugares, "meu site", None).unwrap();
        assert!(b.pasta.ends_with("meu-site-2"), "{}", b.pasta);
        // Uma pasta que já estava no disco, sem projeto, também conta.
        std::fs::create_dir_all(m.lugares.raiz.join("projetos").join("meu-site-3")).unwrap();
        let c = criar(&s, &m.lugares, "Meu site", None).unwrap();
        assert!(c.pasta.ends_with("meu-site-4"), "{}", c.pasta);
        assert_ne!(a.id, b.id);
        assert_eq!(s.list_owcli_projects().unwrap().len(), 3);
    }

    #[test]
    fn com_pasta_existente_valida_e_nao_repete() {
        let m = Maquina::nova("existente");
        let s = lr_store::Store::open_in_memory().unwrap();
        let codigo = m.lugares.pessoal.join("codigo").join("api");
        std::fs::create_dir_all(&codigo).unwrap();
        let p = criar(&s, &m.lugares, "API", Some(&codigo.to_string_lossy())).unwrap();
        assert_eq!(PathBuf::from(&p.pasta), codigo);

        let erro = criar(&s, &m.lugares, "De novo", Some(&codigo.to_string_lossy())).unwrap_err();
        assert!(erro.contains("já é do projeto \"API\""), "{erro}");
        #[cfg(windows)]
        {
            let maiuscula = codigo.to_string_lossy().to_uppercase();
            let erro = criar(&s, &m.lugares, "Caixa", Some(&maiuscula)).unwrap_err();
            assert!(erro.contains("já é do projeto"), "{erro}");
        }

        let sumida = m.lugares.pessoal.join("nao-existe");
        let erro = criar(&s, &m.lugares, "X", Some(&sumida.to_string_lossy())).unwrap_err();
        assert!(erro.starts_with("owcli-projeto-pasta: "), "{erro}");
        assert_eq!(s.list_owcli_projects().unwrap().len(), 1);
    }

    #[test]
    fn recusa_a_pasta_pessoal_a_raiz_do_disco_e_o_owcli() {
        let m = Maquina::nova("recusa");
        let s = lr_store::Store::open_in_memory().unwrap();
        let raiz = &m.lugares.raiz;
        let avulsa = raiz.join("20261004-141613-abcd");
        let projetos = raiz.join("projetos");
        let dentro_do_projeto = projetos.join("site").join("src");
        for p in [&avulsa, &dentro_do_projeto] {
            std::fs::create_dir_all(p).unwrap();
        }
        let disco = m
            .base
            .ancestors()
            .last()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        for p in [
            m.lugares.pessoal.clone(),
            m.base.clone(),
            disco,
            raiz.clone(),
            projetos.clone(),
            avulsa.clone(),
            dentro_do_projeto.clone(),
        ] {
            let erro = criar(&s, &m.lugares, "X", Some(&p.to_string_lossy())).unwrap_err();
            assert!(
                erro.starts_with("owcli-projeto-pasta: "),
                "{}: {erro}",
                p.display()
            );
        }
        // `projetos/<nome>` que ficou de um projeto removido volta.
        let site = criar(
            &s,
            &m.lugares,
            "Site",
            Some(&projetos.join("site").to_string_lossy()),
        )
        .unwrap();
        assert!(site.pasta_existe);
        assert_eq!(s.list_owcli_projects().unwrap().len(), 1);
    }

    #[test]
    fn as_regras_valem_para_caminho_que_nao_existe() {
        let pessoal = if cfg!(windows) {
            Path::new(r"C:\Users\ana")
        } else {
            Path::new("/home/ana")
        };
        let raiz = pessoal.join("OwCLI");
        assert!(motivo_para_recusar(pessoal, &raiz, &pessoal.join("x").join("y")).is_none());
        assert!(motivo_para_recusar(pessoal, &raiz, &raiz.join("projetos").join("a")).is_none());
        assert!(motivo_para_recusar(pessoal, &raiz, pessoal).is_some());
        assert!(motivo_para_recusar(pessoal, &raiz, pessoal.parent().unwrap()).is_some());
        assert!(motivo_para_recusar(pessoal, &raiz, &raiz.join("20200101-000000-abcd")).is_some());
        assert!(motivo_para_recusar(pessoal, &raiz, Path::new("relativa")).is_some());
        assert!(
            motivo_para_recusar(pessoal, &raiz, &pessoal.join("a").join("..").join("b")).is_some()
        );
        #[cfg(windows)]
        {
            assert!(motivo_para_recusar(pessoal, &raiz, Path::new(r"C:\")).is_some());
            assert!(motivo_para_recusar(pessoal, &raiz, Path::new(r"c:\users\ANA")).is_some());
        }
    }

    #[test]
    fn remover_nao_toca_na_pasta() {
        let m = Maquina::nova("remover");
        let s = lr_store::Store::open_in_memory().unwrap();
        let p = criar(&s, &m.lugares, "Site", None).unwrap();
        std::fs::write(Path::new(&p.pasta).join("index.html"), b"oi").unwrap();
        assert!(s.remove_owcli_project(&p.id).unwrap());
        assert!(Path::new(&p.pasta).join("index.html").is_file());
    }
}
