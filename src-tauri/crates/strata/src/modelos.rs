//! Os modelos instalados, lidos direto dos run configs — sem abrir o Python.
//!
//! É o que o seletor do chat e a lista de modelos usam: precisam da resposta
//! na hora, a cada abertura de tela. O instalador do Strata só escreve o run
//! config no último passo, então um modelo com run config está inteiro (o
//! `strata_status` confirma com mais detalhe quando a tela pede).

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::Layout;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeloInstalado {
    /// O id do Strata (`inkling-2-mini-sq-10`): o nome do modelo na API.
    pub id: String,
    pub contexto: Option<u64>,
    pub imagens: bool,
    #[serde(skip)]
    pub run_config: PathBuf,
}

pub fn instalados(layout: &Layout) -> Vec<ModeloInstalado> {
    let mut out: Vec<ModeloInstalado> = std::fs::read_dir(layout.instalacao())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("strata-") && n.ends_with(".json"))
        })
        .filter_map(|p| ler(&p))
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn ler(arquivo: &Path) -> Option<ModeloInstalado> {
    let bruto = std::fs::read(arquivo).ok()?;
    let v: serde_json::Value =
        serde_json::from_slice(bruto.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bruto)).ok()?;
    let id = v["model_name"]
        .as_str()
        .filter(|s| !s.is_empty())?
        .to_string();
    let args: Vec<&str> = v["args"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    let valor = |flag: &str| {
        args.iter()
            .position(|a| *a == flag)
            .and_then(|i| args.get(i + 1))
            .copied()
    };
    Some(ModeloInstalado {
        id,
        contexto: valor("--max-context").and_then(|s| s.parse().ok()),
        imagens: valor("--vision").is_some() || v["vision"].is_object(),
        run_config: arquivo.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_os_run_configs_da_pasta_da_instalacao() {
        let t = tempfile::tempdir().unwrap();
        let l = Layout::new(t.path(), t.path());
        std::fs::create_dir_all(l.instalacao()).unwrap();
        std::fs::write(
            l.instalacao().join("strata-inkling-2-mini-sq-10.json"),
            "\u{feff}{\"model_name\": \"inkling-2-mini-sq-10\", \"args\": [\"--native\", \"x.strata\", \"--max-context\", \"131072\", \"--vision\", \"v.strata\"]}",
        )
        .unwrap();
        std::fs::write(l.instalacao().join("strata-ruim.json"), "{").unwrap();
        std::fs::write(l.instalacao().join("outro.json"), "{\"model_name\": \"x\"}").unwrap();
        let m = instalados(&l);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].id, "inkling-2-mini-sq-10");
        assert_eq!(m[0].contexto, Some(131_072));
        assert!(m[0].imagens);
    }
}
