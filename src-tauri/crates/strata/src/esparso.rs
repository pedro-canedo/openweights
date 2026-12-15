//! Os arquivos `.part` do Strata como arquivos esparsos, no Windows.
//!
//! O downloader do Strata (0.2.x) baixa um arquivo grande por 16 conexões,
//! cada uma escrevendo no seu deslocamento do `.part` — a de trás pode
//! começar a 15 GiB do início. Num arquivo comum do NTFS, escrever além do
//! fim obriga o Windows a preencher com zeros tudo o que vem antes, e a
//! escrita só volta quando o preenchimento acaba. As conexões ficam presas
//! nisso: medido nesta máquina, 60 s de download davam 10 GB de zeros no
//! disco e nenhum pedaço anotado (a tela parada em 0%), contra 4,8 GB
//! baixados de verdade com o mesmo `.part` marcado esparso. No Linux e no
//! macOS os arquivos já são esparsos; lá isto não faz nada.
//!
//! Por isso o app, assim que o job começa, cria vazio e esparso o `.part` de
//! cada arquivo que o job vai baixar (o `install.json` do job lista os
//! arquivos antes da etapa do download), e marca qualquer `.part` que já
//! exista. O Strata continua um `.part` vazio sem `.chunks` do começo, como
//! continuaria um que ele mesmo tivesse criado.

use std::path::{Path, PathBuf};

use crate::layout::Layout;

/// O `install.json` do job de instalação que o `strata_mcp` mantém.
fn arquivo_do_job(layout: &Layout) -> PathBuf {
    layout.instalacao().join(".strata-mcp").join("install.json")
}

/// Os arquivos que o job em andamento vai baixar (`files[].path`).
fn arquivos_do_job(layout: &Layout) -> Vec<PathBuf> {
    let Ok(texto) = std::fs::read_to_string(arquivo_do_job(layout)) else {
        return Vec::new();
    };
    let Ok(job) = serde_json::from_str::<serde_json::Value>(&texto) else {
        return Vec::new();
    };
    job.get("files")
        .and_then(|f| f.as_array())
        .map(|lista| {
            lista
                .iter()
                .filter_map(|f| f.get("path")?.as_str())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

fn com_sufixo(p: &Path, sufixo: &str) -> PathBuf {
    let mut nome = p.as_os_str().to_owned();
    nome.push(sufixo);
    PathBuf::from(nome)
}

/// Os `.part` (não os `.part.chunks` nem `.part.src`) da pasta de modelos.
fn partes_existentes(raiz: &Path, saida: &mut Vec<PathBuf>, fundo: usize) {
    if fundo == 0 {
        return;
    }
    let Ok(itens) = std::fs::read_dir(raiz) else {
        return;
    };
    for item in itens.flatten() {
        let p = item.path();
        match item.file_type() {
            Ok(t) if t.is_dir() => partes_existentes(&p, saida, fundo - 1),
            Ok(t) if t.is_file() && p.extension().is_some_and(|e| e == "part") => saida.push(p),
            _ => {}
        }
    }
}

/// Prepara os `.part` do download em andamento. Devolve quantos marcou.
///
/// - Arquivo do job que ainda não começou (sem o final e sem `.part`): cria
///   o `.part` vazio, já esparso.
/// - `.part` que já existe (este job ou um download parado antes): marca.
///
/// Chamar de novo é barato e não muda nada no que já está marcado.
pub fn preparar_partes(layout: &Layout) -> usize {
    let mut marcados = 0;
    for final_ in arquivos_do_job(layout) {
        if final_.exists() || com_sufixo(&final_, ".done").exists() {
            continue;
        }
        let part = com_sufixo(&final_, ".part");
        if !part.exists() {
            if let Some(pasta) = part.parent() {
                let _ = std::fs::create_dir_all(pasta);
            }
            if std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .is_err()
            {
                continue;
            }
        }
        if marcar(&part) {
            marcados += 1;
        }
    }
    let mut partes = Vec::new();
    partes_existentes(&layout.dados().join("models"), &mut partes, 4);
    for part in partes {
        if marcar(&part) {
            marcados += 1;
        }
    }
    marcados
}

/// Marca o arquivo como esparso. `true` se ele não era e passou a ser.
#[cfg(windows)]
pub fn marcar(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::FSCTL_SET_SPARSE;

    const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x200;
    match std::fs::metadata(p) {
        Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE != 0 => return false,
        Ok(_) => {}
        Err(_) => return false,
    }
    // O std abre compartilhando leitura, escrita e exclusão: marca mesmo com
    // o Strata escrevendo no arquivo.
    let Ok(f) = std::fs::OpenOptions::new().write(true).open(p) else {
        return false;
    };
    let mut devolvidos = 0u32;
    // SAFETY: o handle é do `f`, vivo até o fim da chamada; FSCTL_SET_SPARSE
    // sem buffer de entrada liga a marca e não escreve em buffer nenhum.
    let r = unsafe {
        DeviceIoControl(
            HANDLE(f.as_raw_handle()),
            FSCTL_SET_SPARSE,
            None,
            0,
            None,
            0,
            Some(&mut devolvidos),
            None,
        )
    };
    match r {
        Ok(()) => true,
        Err(e) => {
            log::warn!(
                "Strata: não deu para marcar {} como esparso: {e}",
                p.display()
            );
            false
        }
    }
}

/// Fora do Windows os arquivos já são esparsos.
#[cfg(not(windows))]
pub fn marcar(_p: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_de(dir: &Path) -> Layout {
        Layout::new(&dir.join("dados-app"), &dir.join("modelos"))
    }

    #[test]
    fn cria_o_part_dos_arquivos_que_o_job_vai_baixar() {
        let dir = tempfile::tempdir().unwrap();
        let layout = layout_de(dir.path());
        let pasta = layout.dados().join("models").join("fam");
        let novo = pasta.join("Novo.strata");
        let pronto = pasta.join("Pronto.strata");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(&pronto, b"x").unwrap();
        let job = arquivo_do_job(&layout);
        std::fs::create_dir_all(job.parent().unwrap()).unwrap();
        std::fs::write(
            &job,
            serde_json::json!({"files": [
                {"path": novo.to_string_lossy(), "bytes": 10},
                {"path": pronto.to_string_lossy(), "bytes": 1},
            ]})
            .to_string(),
        )
        .unwrap();

        let marcados = preparar_partes(&layout);

        let part = pasta.join("Novo.strata.part");
        assert!(part.is_file(), "o .part do arquivo novo existe");
        assert_eq!(std::fs::metadata(&part).unwrap().len(), 0, "e começa vazio");
        assert!(
            !pasta.join("Pronto.strata.part").exists(),
            "arquivo pronto fica quieto"
        );
        if cfg!(windows) {
            assert_eq!(marcados, 1);
            assert_eq!(preparar_partes(&layout), 0, "a segunda chamada não remarca");
        }
    }

    #[test]
    fn so_os_part_entram_na_varredura() {
        let dir = tempfile::tempdir().unwrap();
        let raiz = dir.path().join("models");
        std::fs::create_dir_all(raiz.join("a")).unwrap();
        for n in [
            "a/x.strata.part",
            "a/x.strata.part.chunks",
            "a/x.strata.part.src",
            "a/y.gguf",
        ] {
            std::fs::write(raiz.join(n), b"").unwrap();
        }
        let mut achados = Vec::new();
        partes_existentes(&raiz, &mut achados, 4);
        assert_eq!(achados, vec![raiz.join("a").join("x.strata.part")]);
    }

    #[test]
    fn sem_job_nao_falha() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(preparar_partes(&layout_de(dir.path())), 0);
    }
}
