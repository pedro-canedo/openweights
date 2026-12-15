//! O ambiente de cada processo do Strata.
//!
//! Espelha o `control-runtime.mjs` do app desktop do Strata (os modos
//! Control, instalador, atualização e servidor), com uma diferença: aqui o
//! Strata fica **isolado**. Ele lê `APPDATA`, `LOCALAPPDATA` e as pastas XDG
//! direto (presets, `run-defaults.json`, perfis, logs, a lista de pastas do
//! Strata de linha de comando), então essas variáveis apontam para a casa dele
//! dentro do OpenWeights. Só o processo filho as vê.

use std::ffi::OsString;
use std::path::Path;

use crate::Layout;

/// O que cada processo pode fazer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Ler e mexer em arquivos locais; nada de rede (`STRATA_NO_ACQUIRE`).
    Control,
    /// O `strata_mcp.py`: catálogo, plano e o job que baixa o modelo.
    Instalador { porta_do_modelo: u16 },
    /// `strata update`: a única etapa que baixa motor e Control.
    Atualizar,
    /// `strata serve`, com a chave que o app gerou.
    Servir { chave: String },
}

/// Variáveis do pai que não podem chegar ao Python embutido.
const REMOVER: &[&str] = &[
    "PYTHONHOME",
    "PYTHONPATH",
    "PYTHONSTARTUP",
    "VIRTUAL_ENV",
    "STRATA_PYTHON",
    "STRATA_NATIVE_PYTHON",
    "STRATA_API_KEY",
    "STRATA_UPDATE_FEED",
    "STRATA_OFFLINE",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ambiente {
    pub definir: Vec<(&'static str, OsString)>,
    pub remover: Vec<&'static str>,
}

impl Ambiente {
    pub fn aplicar(&self, cmd: &mut tokio::process::Command) {
        for k in &self.remover {
            cmd.env_remove(k);
        }
        for (k, v) in &self.definir {
            cmd.env(k, v);
        }
    }

    pub fn aplicar_std(&self, cmd: &mut std::process::Command) {
        for k in &self.remover {
            cmd.env_remove(k);
        }
        for (k, v) in &self.definir {
            cmd.env(k, v);
        }
    }

    pub fn valor(&self, chave: &str) -> Option<&OsString> {
        self.definir
            .iter()
            .rev()
            .find(|(k, _)| *k == chave)
            .map(|(_, v)| v)
    }
}

/// O ambiente de um processo do Strata rodando o Control em `control`.
pub fn montar(layout: &Layout, control: &Path, modo: &Modo) -> Ambiente {
    let casa = layout.casa();
    let mut a = Ambiente {
        remover: REMOVER.to_vec(),
        ..Ambiente::default()
    };
    let mut put = |k: &'static str, v: OsString| a.definir.push((k, v));

    put("PYTHONNOUSERSITE", "1".into());
    put("PYTHONUTF8", "1".into());
    put("PYTHONUNBUFFERED", "1".into());
    put("PYTHONIOENCODING", "utf-8".into());
    put("PYTHONDONTWRITEBYTECODE", "1".into());
    put("STRATA_INKLING_SHARED_PREFIX", "1".into());

    // Isolamento: tudo o que o Strata guardaria por usuário.
    put("APPDATA", casa.join("roaming").into());
    put("LOCALAPPDATA", casa.join("local").into());
    put("XDG_CONFIG_HOME", casa.join("config").into());
    put("XDG_DATA_HOME", casa.join("data").into());
    put("XDG_STATE_HOME", casa.join("state").into());
    put("XDG_CACHE_HOME", casa.join("cache").into());
    put("HF_HOME", casa.join("huggingface").into());
    put("STRATA_SETTINGS_FILE", layout.configuracao().into());
    put("STRATA_COMPONENTS_DIR", layout.componentes().into());
    put("STRATA_DATA_DIR", layout.dados().into());
    put("STRATA_INSTALL_DIR", layout.instalacao().into());
    put("STRATA_CONTROL_DIR", control.into());

    match modo {
        Modo::Control => put("STRATA_NO_ACQUIRE", "1".into()),
        Modo::Instalador { porta_do_modelo } => {
            put("STRATA_NO_ACQUIRE", "1".into());
            put("STRATA_CONTROL_INSTALL", "1".into());
            put("STRATA_MODEL_PORT", porta_do_modelo.to_string().into());
            // A porta 8080 pode ser de um Strata que a pessoa roda por fora.
            if *porta_do_modelo != 8080 {
                put("STRATA_NO_DEFAULT_PORT", "1".into());
            }
        }
        Modo::Atualizar => {
            // Morre junto com o app, mesmo que o app seja morto sem aviso.
            put("STRATA_EXIT_WITH_PARENT", "1".into());
        }
        Modo::Servir { chave } => {
            put("STRATA_NO_ACQUIRE", "1".into());
            put("STRATA_EXIT_WITH_PARENT", "1".into());
            put("STRATA_API_KEY", chave.into());
        }
    }
    // `STRATA_API_KEY` está em `REMOVER`: o `aplicar` tira a do pai antes de
    // pôr a do servidor, e os outros modos nunca a veem.
    a
}

/// As pastas que o ambiente aponta e que precisam existir antes do processo.
pub fn criar_pastas(layout: &Layout) -> std::io::Result<()> {
    let casa = layout.casa();
    for sub in [
        "roaming",
        "local",
        "config",
        "data",
        "state",
        "cache",
        "huggingface",
    ] {
        std::fs::create_dir_all(casa.join(sub))?;
    }
    std::fs::create_dir_all(layout.componentes())?;
    std::fs::create_dir_all(layout.dados())?;
    let marca = layout.marca_nao_varrer();
    if !marca.is_file() {
        std::fs::write(
            &marca,
            "Pasta de dados do Strata: o OpenWeights não a lista como modelos do llama.cpp.\n",
        )?;
    }
    std::fs::create_dir_all(layout.instalacao())?;
    std::fs::create_dir_all(layout.logs())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::new(Path::new("/d/app"), Path::new("/m/modelos"))
    }

    #[test]
    fn isola_as_pastas_do_usuario() {
        let a = montar(
            &layout(),
            Path::new("/d/app/strata/control/0.1.80"),
            &Modo::Control,
        );
        let v = |k| a.valor(k).unwrap().to_string_lossy().replace('\\', "/");
        assert!(v("APPDATA").starts_with("/d/app/strata/casa/"));
        assert!(v("LOCALAPPDATA").starts_with("/d/app/strata/casa/"));
        assert!(v("XDG_CONFIG_HOME").starts_with("/d/app/strata/casa/"));
        assert!(v("HF_HOME").starts_with("/d/app/strata/casa/"));
        assert_eq!(v("STRATA_DATA_DIR"), "/m/modelos/Strata");
        assert_eq!(v("STRATA_SETTINGS_FILE"), "/d/app/strata/app-settings.json");
        assert_eq!(v("STRATA_INSTALL_DIR"), "/d/app/strata/instalacao");
        assert_eq!(v("STRATA_NO_ACQUIRE"), "1");
        assert!(a.remover.contains(&"PYTHONHOME"));
        assert!(a.remover.contains(&"STRATA_API_KEY"));
        assert!(a.valor("STRATA_API_KEY").is_none());
    }

    #[test]
    fn so_a_atualizacao_baixa_e_so_o_servidor_tem_a_chave() {
        let c = Path::new("/c");
        let atualizar = montar(&layout(), c, &Modo::Atualizar);
        assert!(atualizar.valor("STRATA_NO_ACQUIRE").is_none());
        assert_eq!(atualizar.valor("STRATA_EXIT_WITH_PARENT").unwrap(), "1");

        let servir = montar(&layout(), c, &Modo::Servir { chave: "k".into() });
        assert_eq!(servir.valor("STRATA_API_KEY").unwrap(), "k");
        assert_eq!(servir.valor("STRATA_NO_ACQUIRE").unwrap(), "1");

        let inst = montar(
            &layout(),
            c,
            &Modo::Instalador {
                porta_do_modelo: 18555,
            },
        );
        assert_eq!(inst.valor("STRATA_CONTROL_INSTALL").unwrap(), "1");
        assert_eq!(inst.valor("STRATA_NO_DEFAULT_PORT").unwrap(), "1");
        assert!(inst.valor("STRATA_API_KEY").is_none());
    }
}
