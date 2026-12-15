//! Onde o Strata mora dentro do OpenWeights.
//!
//! Duas raízes: a pasta de dados do app (programa, motores, estado) e a pasta
//! de modelos que a pessoa escolheu (os modelos do Strata têm de 10 a 190 GB e
//! vão para o mesmo disco dos GGUF).

use std::path::{Path, PathBuf};

/// Igual a `lr_models::MARCA_NAO_VARRER`.
pub const MARCA_NAO_VARRER: &str = ".openweights-nao-varrer";

#[derive(Clone, Debug)]
pub struct Layout {
    raiz: PathBuf,
    dados: PathBuf,
}

impl Layout {
    /// `data_dir`: a pasta de dados do app. `models_dir`: a de modelos.
    pub fn new(data_dir: &Path, models_dir: &Path) -> Self {
        Self {
            raiz: data_dir.join("strata"),
            // O instalador do Strata só aceita uma pasta de dados nova cujo
            // último nome comece com "Strata" (e, sem `data_dir`, usaria uma
            // `Strata-data` ao lado do Control, que muda a cada versão).
            dados: models_dir.join("Strata"),
        }
    }

    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// Os Control que o app instalou do feed, um por versão.
    pub fn controls(&self) -> PathBuf {
        self.raiz.join("control")
    }

    /// A "pasta do Strata" (`--root` do `strata_mcp.py` e
    /// `STRATA_INSTALL_DIR`): os run configs de cada modelo, os logs dele e o
    /// estado do job de instalação. Fica fora do Control, que muda a cada
    /// versão — sem isso, atualizar o Strata "desinstalaria" os modelos.
    pub fn instalacao(&self) -> PathBuf {
        self.raiz.join("instalacao")
    }

    /// Motores e os Control que o `strata update` instalou
    /// (`STRATA_COMPONENTS_DIR`).
    pub fn componentes(&self) -> PathBuf {
        self.raiz.join("components")
    }

    /// Modelos, packs e configurações de execução: o `data_dir` de todo
    /// `strata_install`, e também `STRATA_DATA_DIR`/`STRATA_INSTALL_DIR`.
    pub fn dados(&self) -> &Path {
        &self.dados
    }

    /// O arquivo que tira [`Self::dados`] da varredura de GGUF do app (o
    /// `lr_models::MARCA_NAO_VARRER`; o app confere que os nomes batem).
    pub fn marca_nao_varrer(&self) -> PathBuf {
        self.dados.join(MARCA_NAO_VARRER)
    }

    /// A "casa" do Strata: o que ele guardaria em `%APPDATA%`,
    /// `%LOCALAPPDATA%` e nas pastas XDG.
    pub fn casa(&self) -> PathBuf {
        self.raiz.join("casa")
    }

    /// O `settings.json` do Strata (`STRATA_SETTINGS_FILE`): com ele o Strata
    /// nunca lê nem adota uma instalação de linha de comando que já exista.
    pub fn configuracao(&self) -> PathBuf {
        self.raiz.join("app-settings.json")
    }

    /// O que o app guarda sobre o feed (a última `sequence` aceita).
    pub fn estado_do_feed(&self) -> PathBuf {
        self.raiz.join("feed.json")
    }

    /// Logs do servidor que o app sobe.
    pub fn logs(&self) -> PathBuf {
        self.raiz.join("logs")
    }
}
