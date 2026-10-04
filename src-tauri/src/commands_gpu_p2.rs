//! "Desativar P2 em CUDA": a VRAM no clock de fábrica enquanto o motor roda.
//!
//! Sob carga CUDA o driver NVIDIA põe a placa em P2, com a memória abaixo do
//! clock de fábrica (numa RTX 3090: 9501 MHz em vez de 9751). Gerar tokens é
//! limitado pela banda de memória, então isso custa uns 2–3% de tokens por
//! segundo. A opção grava no driver um perfil de aplicativo nosso com
//! "CUDA - Force P2 State" = Off para `llama-server.exe` e `llama-bench.exe`
//! — o mesmo que a NVIDIA faz para o Discord e o OBS. A lógica está em
//! `lr_hw::drs`; aqui ficam os comandos e o auxiliar elevado.
//!
//! O que é igual ao limite de energia (`commands_power.rs`): ler não pede
//! privilégio; gravar pode pedir, e aí quem pede é o UAC, no clique, com o
//! comando devolvido para a tela. O que é diferente: o perfil do driver
//! PERSISTE — sobrevive a reiniciar o computador —, então desligar a opção
//! desfaz de verdade (apaga o nosso perfil).
//!
//! O driver é a fonte da verdade. O banco guarda só que a pessoa ligou a
//! opção (para avisar quando uma atualização de driver zerar o perfil) e em
//! que perfis de outros o app precisou gravar (para desfazer só ali). Nenhuma
//! das duas chaves entra no backup da configuração: importar um arquivo nunca
//! pode disparar um pedido de administrador, e "ligado" noutra máquina não diz
//! nada sobre o driver desta.

use crate::state::AppState;
use lr_hw::drs::{self, ErroDrs, EstadoP2};
use serde::Serialize;
use tauri::State;

type CmdResult<T> = Result<T, String>;

/// A pessoa ligou a opção ("true"/"false").
pub const CHAVE_DESEJADO: &str = "gpu_p2_off_desejado";
/// JSON: nomes dos perfis alheios em que o app gravou o setting.
pub const CHAVE_ALHEIOS: &str = "gpu_p2_perfis_alheios";
/// O argumento do auxiliar elevado: `--ow-drs-p2 off` ou `--ow-drs-p2 on [hex,hex]`.
pub const ARG_AUXILIAR: &str = "--ow-drs-p2";

/// O estado do driver mais o que a pessoa pediu.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct P2Status {
    #[serde(flatten)]
    pub estado: EstadoP2,
    /// A pessoa ligou a opção.
    pub desejado: bool,
    /// Ligou, mas o driver não tem mais (atualização de driver, tipicamente).
    pub perdido: bool,
}

/// O que foi feito, para a tela dizer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct P2Feito {
    /// `true` = P2 forçado desligado; `false` = restaurado ao padrão.
    pub desligado: bool,
    pub perfil: String,
    pub apps: Vec<String>,
    /// Perfis de outros em que o setting foi gravado (e de onde sai ao desfazer).
    pub alheios: Vec<String>,
    /// Precisou do auxiliar elevado (UAC).
    pub elevado: bool,
    /// O comando que rodou elevado, quando rodou.
    pub comando: Option<String>,
}

fn desejado(state: &AppState) -> bool {
    state
        .store
        .get_setting(CHAVE_DESEJADO)
        .ok()
        .flatten()
        .as_deref()
        == Some("true")
}

fn alheios_salvos(state: &AppState) -> Vec<String> {
    state
        .store
        .get_setting(CHAVE_ALHEIOS)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

/// Um erro que a tela traduz: `p2:<tipo>|<detalhe>`.
fn para_tela(tipo: &str, detalhe: impl std::fmt::Display) -> String {
    format!("p2:{tipo}|{detalhe}")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn erro_drs(e: &ErroDrs) -> String {
    para_tela(e.tipo(), e)
}

/// O que o driver diz agora (sem privilégio, nunca grava).
#[tauri::command]
pub async fn gpu_p2_status(state: State<'_, AppState>) -> CmdResult<P2Status> {
    let estado = tauri::async_runtime::spawn_blocking(drs::estado)
        .await
        .map_err(|e| e.to_string())?;
    let desejado = desejado(&state);
    Ok(P2Status {
        perdido: drs::driver_perdeu(&estado, desejado),
        estado,
        desejado,
    })
}

/// Desliga (`desligar = true`) ou restaura o P2 forçado. Tenta no próprio
/// processo; se o driver recusar por privilégio (ou não confirmar), roda o
/// auxiliar elevado. Não reinicia o servidor: a tela oferece.
#[tauri::command]
pub async fn gpu_p2_set(state: State<'_, AppState>, desligar: bool) -> CmdResult<P2Feito> {
    let feito = executar(desligar, alheios_salvos(&state)).await?;
    let alheios = serde_json::to_string(&feito.alheios).unwrap_or_else(|_| "[]".into());
    let gravar = |k: &str, v: &str| state.store.set_setting(k, v).map_err(|e| e.to_string());
    gravar(CHAVE_DESEJADO, if desligar { "true" } else { "false" })?;
    gravar(CHAVE_ALHEIOS, &alheios)?;
    Ok(feito)
}

#[cfg(windows)]
async fn executar(desligar: bool, alheios_salvos: Vec<String>) -> CmdResult<P2Feito> {
    use tauri::async_runtime::spawn_blocking;

    // O antes serve ao caminho elevado: o auxiliar não tem como devolver em
    // que perfis alheios gravou, e a regra é a mesma do `desligar_p2`.
    let antes = spawn_blocking(drs::estado)
        .await
        .map_err(|e| e.to_string())?;
    let lista = alheios_salvos.clone();
    let tentativa = spawn_blocking(move || drs::aplicar(desligar, &lista))
        .await
        .map_err(|e| e.to_string())?;
    let feito = |alheios, comando: Option<String>| P2Feito {
        desligado: desligar,
        perfil: drs::NOME_PERFIL.to_string(),
        apps: drs::APPS.iter().map(|a| a.to_string()).collect(),
        alheios,
        elevado: comando.is_some(),
        comando,
    };
    match tentativa {
        Ok(alheios) => Ok(feito(alheios, None)),
        // "Não confirmado" também vai para o elevado: um driver que finge
        // aceitar sem privilégio é o que o Special K contorna do mesmo jeito.
        Err(ErroDrs::PrecisaAdmin | ErroDrs::NaoConfirmado) => {
            let args = args_auxiliar(desligar, &alheios_salvos);
            let comando = format!("openweights.exe {}", args.join(" "));
            spawn_blocking(move || rodar_elevado(&args))
                .await
                .map_err(|e| e.to_string())??;
            let alheios = if desligar {
                drs::alheios_gravados_por(&antes)
            } else {
                Vec::new()
            };
            Ok(feito(alheios, Some(comando)))
        }
        Err(e) => Err(erro_drs(&e)),
    }
}

#[cfg(not(windows))]
async fn executar(_desligar: bool, _alheios: Vec<String>) -> CmdResult<P2Feito> {
    Err(para_tela("nao-suportado", "só existe no Windows"))
}

/// Roda o próprio executável elevado (`runas` = UAC), espera e traduz o
/// código de saída.
#[cfg(windows)]
fn rodar_elevado(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new("powershell");
    // Sem isto o pedido de elevação viria com uma janela preta piscando — e o
    // projeto cobra a regra num teste que varre a árvore.
    lr_proc::no_window_std(&mut cmd);
    lr_proc::host_env_std(&mut cmd);
    let saida = cmd
        .args([
            "-NoProfile",
            "-Command",
            &script_elevado(&exe.to_string_lossy(), args),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&saida.stderr).trim().to_string();
    match saida.status.code() {
        Some(SAIDA_CANCELADO) => Err(para_tela("cancelado", stderr)),
        Some(c) => match ErroDrs::de_codigo_saida(c) {
            Some(Ok(())) => Ok(()),
            Some(Err(e)) => Err(erro_drs(&e)),
            None => Err(para_tela("auxiliar", format!("código {c} {stderr}").trim())),
        },
        None => Err(para_tela("auxiliar", stderr)),
    }
}

/// `ERROR_CANCELLED`: o script devolve isto quando o `Start-Process` falha —
/// na prática, a pessoa recusou o UAC.
#[cfg_attr(not(windows), allow(dead_code))]
const SAIDA_CANCELADO: i32 = 1223;

/// O PowerShell que pede a elevação e devolve o código do auxiliar.
#[cfg_attr(not(windows), allow(dead_code))]
fn script_elevado(exe: &str, args: &[String]) -> String {
    // Aspas simples do PowerShell: a única coisa a escapar é a própria aspa.
    let exe = exe.replace('\'', "''");
    let lista = args.join(" ").replace('\'', "''");
    format!(
        "try {{ $p = Start-Process -FilePath '{exe}' -ArgumentList '{lista}' -Verb runas -Wait -PassThru -WindowStyle Hidden -ErrorAction Stop; exit $p.ExitCode }} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit {SAIDA_CANCELADO} }}"
    )
}

/// Os argumentos do auxiliar. Os nomes de perfil vão em hexadecimal (UTF-8):
/// passam pelo PowerShell e pela linha de comando sem nenhuma aspa.
#[cfg_attr(not(windows), allow(dead_code))]
fn args_auxiliar(desligar: bool, alheios: &[String]) -> Vec<String> {
    let mut v = vec![
        ARG_AUXILIAR.to_string(),
        if desligar { "off" } else { "on" }.to_string(),
    ];
    if !desligar && !alheios.is_empty() {
        v.push(
            alheios
                .iter()
                .map(|n| n.bytes().map(|b| format!("{b:02x}")).collect::<String>())
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    v
}

/// O inverso de [`args_auxiliar`] (sem o primeiro argumento).
fn ler_args_auxiliar(resto: &[String]) -> Option<(bool, Vec<String>)> {
    let desligar = match resto.first()?.as_str() {
        "off" => true,
        "on" => false,
        _ => return None,
    };
    let alheios = match resto.get(1) {
        None => Vec::new(),
        Some(_) if desligar => return None,
        Some(lista) => lista
            .split(',')
            .map(|h| {
                if h.len() % 2 != 0 {
                    return None;
                }
                let bytes = (0..h.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok())
                    .collect::<Option<Vec<u8>>>()?;
                String::from_utf8(bytes).ok()
            })
            .collect::<Option<Vec<String>>>()?,
    };
    (resto.len() <= 2).then_some((desligar, alheios))
}

/// O modo auxiliar: quando o app é aberto com `--ow-drs-p2`, grava o perfil
/// do driver e sai com um código que o app interpreta — antes de qualquer
/// coisa do Tauri subir. `None` = abertura normal.
pub fn modo_auxiliar() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some(ARG_AUXILIAR) {
        return None;
    }
    let Some((desligar, alheios)) = ler_args_auxiliar(&args[1..]) else {
        return Some(drs::SAIDA_ARGS);
    };
    Some(match drs::aplicar(desligar, &alheios) {
        Ok(_) => drs::SAIDA_OK,
        Err(e) => e.codigo_saida(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn helper_args_round_trip_including_odd_profile_names() {
        let alheios = s(&["Meu llama", "Perfil d'Ávila — \"teste\" 🚀"]);
        let args = args_auxiliar(false, &alheios);
        assert_eq!(args[0], ARG_AUXILIAR);
        assert_eq!(args[1], "on");
        assert!(args[2].chars().all(|c| c.is_ascii_hexdigit() || c == ','));
        assert_eq!(ler_args_auxiliar(&args[1..]), Some((false, alheios)));

        let off = args_auxiliar(true, &s(&["ignorado"]));
        assert_eq!(off, s(&[ARG_AUXILIAR, "off"]), "desligar não leva lista");
        assert_eq!(ler_args_auxiliar(&off[1..]), Some((true, vec![])));
        assert_eq!(ler_args_auxiliar(&s(&["on"])), Some((false, vec![])));
    }

    #[test]
    fn helper_rejects_what_it_does_not_understand() {
        assert_eq!(ler_args_auxiliar(&[]), None);
        assert_eq!(ler_args_auxiliar(&s(&["talvez"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "zz"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "abc"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "ff"])), None, "UTF-8 inválido");
        assert_eq!(ler_args_auxiliar(&s(&["off", "4142"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "41", "42"])), None);
    }

    #[test]
    fn elevated_script_quotes_the_path_and_returns_the_helper_code() {
        let script = script_elevado(
            r"C:\Users\O'Brien\AppData\Local\OpenWeights\openweights.exe",
            &s(&[ARG_AUXILIAR, "off"]),
        );
        assert!(script.contains(r"-FilePath 'C:\Users\O''Brien\AppData"));
        assert!(script.contains("-ArgumentList '--ow-drs-p2 off'"));
        assert!(script.contains("-Verb runas -Wait -PassThru -WindowStyle Hidden"));
        assert!(script.contains("exit $p.ExitCode"));
        assert!(script.contains(&format!("exit {SAIDA_CANCELADO}")));
    }

    #[test]
    fn status_payload_is_flat_camel_case() {
        let st = P2Status {
            estado: EstadoP2::nao_suportado(),
            desejado: true,
            perdido: false,
        };
        let v = serde_json::to_value(st).unwrap();
        assert_eq!(v["suportado"], false);
        assert_eq!(v["p2Desligado"], false);
        assert_eq!(v["desejado"], true);
        assert_eq!(v["perdido"], false);
        assert!(v.get("estado").is_none(), "flatten");
    }

    #[test]
    fn screen_errors_carry_a_stable_type() {
        assert!(erro_drs(&ErroDrs::PrecisaAdmin).starts_with("p2:admin|"));
        assert!(erro_drs(&ErroDrs::NaoConfirmado).starts_with("p2:nao-confirmado|"));
        let e = ErroDrs::de_status("DRS_SaveSettings", -1);
        assert_eq!(erro_drs(&e), "p2:driver|DRS_SaveSettings: NVAPI_ERROR (-1)");
    }

    /// Nenhuma das duas chaves viaja no backup: importar não pode pedir UAC.
    #[test]
    fn p2_keys_stay_out_of_the_config_backup() {
        let fonte = include_str!("config_io.rs");
        assert!(!fonte.contains(CHAVE_DESEJADO));
        assert!(!fonte.contains(CHAVE_ALHEIOS));
    }
}
