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

//!
//! Os caminhos dos motores instalados vão junto em toda leitura e gravação:
//! o driver aplica ao processo a entrada mais específica, e uma entrada com
//! caminho noutro perfil venceria a nossa, solta, sem a tela perceber.

use crate::state::AppState;
use lr_hw::drs::{self, Alheio, ErroDrs, EstadoP2};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use tauri::State;

type CmdResult<T> = Result<T, String>;

/// A pessoa ligou a opção ("true"/"false").
pub const CHAVE_DESEJADO: &str = "gpu_p2_off_desejado";
/// JSON: os perfis alheios em que o app gravou o setting, cada um com o valor
/// que estava definido nele antes (`[{"perfil": …, "anterior": 1 | null}]`).
pub const CHAVE_ALHEIOS: &str = "gpu_p2_perfis_alheios";
/// O argumento do auxiliar elevado:
/// `--ow-drs-p2 off [c=<caminhos>]` ou `--ow-drs-p2 on [a=<alheios>] [c=<caminhos>]`.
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
    /// Ao restaurar: perfis de outros que continuam com o P2 desligado — o
    /// app não os gravou (ou não lembra), então não mexe neles.
    pub mantido_por: Vec<String>,
    /// Ao restaurar: o perfil global do driver também deixa o P2 desligado.
    pub mantido_pelo_global: bool,
    /// Algo mudou no driver. Ao restaurar sem nada nosso lá (o driver já
    /// tinha zerado tudo), nada muda — e não há o que reiniciar.
    pub mudou: bool,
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

/// A lista guardada. Aceita também a forma antiga, só com nomes: sem o valor
/// anterior, desfazer apaga o setting, como fazia.
fn ler_alheios(json: &str) -> Vec<Alheio> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Nome(String),
        Completo(Alheio),
    }
    serde_json::from_str::<Vec<Item>>(json)
        .map(|v| {
            v.into_iter()
                .map(|i| match i {
                    Item::Nome(perfil) => Alheio {
                        perfil,
                        anterior: None,
                    },
                    Item::Completo(a) => a,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn alheios_salvos(state: &AppState) -> Vec<Alheio> {
    state
        .store
        .get_setting(CHAVE_ALHEIOS)
        .ok()
        .flatten()
        .map(|v| ler_alheios(&v))
        .unwrap_or_default()
}

/// Os `llama-server.exe`/`llama-bench.exe` instalados pelo app.
fn motores(state: &AppState) -> Vec<String> {
    drs::executaveis_instalados(&state.data_dir.join("runtimes"))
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
    let caminhos = motores(&state);
    let estado = tauri::async_runtime::spawn_blocking(move || drs::estado(&caminhos))
        .await
        .map_err(|e| e.to_string())?;
    let desejado = desejado(&state);
    Ok(P2Status {
        perdido: drs::driver_perdeu(&estado, desejado),
        estado,
        desejado,
    })
}

/// O que lembrar depois de aplicar: ao desligar, o que já se lembrava mais o
/// que esta aplicação gravou (desligar de novo não grava onde o 0 já é nosso,
/// e esquecer o perfil deixaria o 0 lá para sempre); ao restaurar, nada.
fn lembrar_depois(desligar: bool, salvos: &[Alheio], novos: &[Alheio]) -> Vec<Alheio> {
    if desligar {
        drs::juntar_alheios(salvos, novos)
    } else {
        Vec::new()
    }
}

/// Desliga (`desligar = true`) ou restaura o P2 forçado. Tenta no próprio
/// processo; se o driver recusar por privilégio (ou não confirmar), roda o
/// auxiliar elevado. Não reinicia o servidor: a tela oferece.
#[tauri::command]
pub async fn gpu_p2_set(state: State<'_, AppState>, desligar: bool) -> CmdResult<P2Feito> {
    let salvos = alheios_salvos(&state);
    let (feito, novos) = executar(desligar, salvos.clone(), motores(&state)).await?;
    let lista = lembrar_depois(desligar, &salvos, &novos);
    let alheios = serde_json::to_string(&lista).unwrap_or_else(|_| "[]".into());
    let gravar = |k: &str, v: &str| state.store.set_setting(k, v).map_err(|e| e.to_string());
    gravar(CHAVE_DESEJADO, if desligar { "true" } else { "false" })?;
    gravar(CHAVE_ALHEIOS, &alheios)?;
    Ok(feito)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn feito(
    desligar: bool,
    alheios: &[Alheio],
    mudou: bool,
    depois: &EstadoP2,
    comando: Option<String>,
) -> P2Feito {
    let mantido = if desligar {
        drs::MantidoP2::default()
    } else {
        drs::mantido_por(depois)
    };
    P2Feito {
        desligado: desligar,
        perfil: drs::NOME_PERFIL.to_string(),
        apps: drs::APPS.iter().map(|a| a.to_string()).collect(),
        alheios: alheios.iter().map(|a| a.perfil.clone()).collect(),
        mantido_por: mantido.perfis,
        mantido_pelo_global: mantido.global,
        mudou,
        elevado: comando.is_some(),
        comando,
    }
}

#[cfg(windows)]
async fn executar(
    desligar: bool,
    salvos: Vec<Alheio>,
    caminhos: Vec<String>,
) -> CmdResult<(P2Feito, Vec<Alheio>)> {
    use tauri::async_runtime::spawn_blocking;

    let ler = |caminhos: Vec<String>| spawn_blocking(move || drs::estado(&caminhos));
    // O antes serve ao caminho elevado: o auxiliar não tem como devolver em
    // que perfis alheios gravou, e a regra é a mesma do `desligar_p2`.
    let antes = ler(caminhos.clone()).await.map_err(|e| e.to_string())?;
    let (lista, c) = (salvos.clone(), caminhos.clone());
    let tentativa = spawn_blocking(move || drs::aplicar(desligar, &lista, &c))
        .await
        .map_err(|e| e.to_string())?;
    match tentativa {
        Ok(a) => Ok((
            feito(desligar, &a.alheios, a.mudou, &a.depois, None),
            a.alheios,
        )),
        // "Não confirmado" também vai para o elevado: um driver que finge
        // aceitar sem privilégio é o que o Special K contorna do mesmo jeito.
        Err(ErroDrs::PrecisaAdmin | ErroDrs::NaoConfirmado) => {
            let args = args_auxiliar(desligar, &salvos, &caminhos);
            let comando = format!("openweights.exe {}", args.join(" "));
            spawn_blocking(move || rodar_elevado(&args))
                .await
                .map_err(|e| e.to_string())??;
            let alheios = if desligar {
                drs::alheios_gravados_por(&antes)
            } else {
                Vec::new()
            };
            let depois = ler(caminhos).await.map_err(|e| e.to_string())?;
            // O auxiliar só é chamado quando o driver pediu privilégio para
            // gravar: alguma coisa mudou.
            Ok((
                feito(desligar, &alheios, true, &depois, Some(comando)),
                alheios,
            ))
        }
        Err(e) => Err(erro_drs(&e)),
    }
}

#[cfg(not(windows))]
async fn executar(
    _desligar: bool,
    _salvos: Vec<Alheio>,
    _caminhos: Vec<String>,
) -> CmdResult<(P2Feito, Vec<Alheio>)> {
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
            None => Err(para_tela("auxiliar", detalhe_saida(c, &stderr))),
        },
        None => Err(para_tela("auxiliar", stderr)),
    }
}

/// O detalhe de um código que o auxiliar não produz (um crash, tipicamente):
/// o número em decimal e em hexa, sem palavra de nenhum idioma — a frase em
/// volta é a tela que traduz.
#[cfg_attr(not(windows), allow(dead_code))]
fn detalhe_saida(codigo: i32, stderr: &str) -> String {
    format!("{codigo} (0x{:08X}) {stderr}", codigo as u32)
        .trim()
        .to_string()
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

fn para_hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(h: &str) -> Option<String> {
    if h.is_empty() || !h.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

/// Os argumentos do auxiliar. Nomes de perfil e caminhos vão em hexadecimal
/// (UTF-8): passam pelo PowerShell e pela linha de comando sem nenhuma aspa.
/// `a=` só existe ao restaurar (`<hex>[:<valor anterior>]`, separados por
/// vírgula); `c=` leva os caminhos dos motores instalados.
#[cfg_attr(not(windows), allow(dead_code))]
fn args_auxiliar(desligar: bool, alheios: &[Alheio], caminhos: &[String]) -> Vec<String> {
    let mut v = vec![
        ARG_AUXILIAR.to_string(),
        if desligar { "off" } else { "on" }.to_string(),
    ];
    if !desligar && !alheios.is_empty() {
        let lista: Vec<String> = alheios
            .iter()
            .map(|a| match a.anterior {
                Some(valor) => format!("{}:{valor}", para_hex(&a.perfil)),
                None => para_hex(&a.perfil),
            })
            .collect();
        v.push(format!("a={}", lista.join(",")));
    }
    if !caminhos.is_empty() {
        let lista: Vec<String> = caminhos.iter().map(|c| para_hex(c)).collect();
        v.push(format!("c={}", lista.join(",")));
    }
    v
}

/// O que o auxiliar elevado foi chamado para fazer.
#[derive(Debug, PartialEq, Eq)]
struct PedidoAuxiliar {
    desligar: bool,
    alheios: Vec<Alheio>,
    caminhos: Vec<String>,
}

/// O inverso de [`args_auxiliar`] (sem o primeiro argumento).
fn ler_args_auxiliar(resto: &[String]) -> Option<PedidoAuxiliar> {
    let desligar = match resto.first()?.as_str() {
        "off" => true,
        "on" => false,
        _ => return None,
    };
    let mut alheios: Option<Vec<Alheio>> = None;
    let mut caminhos: Option<Vec<String>> = None;
    for arg in &resto[1..] {
        let (chave, lista) = arg.split_once('=')?;
        if chave == "a" {
            if desligar || alheios.is_some() {
                return None;
            }
            alheios = Some(
                lista
                    .split(',')
                    .map(|item| {
                        let (h, valor) = match item.split_once(':') {
                            Some((h, v)) => (h, Some(v.parse::<u32>().ok()?)),
                            None => (item, None),
                        };
                        Some(Alheio {
                            perfil: de_hex(h)?,
                            anterior: valor,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?,
            );
        } else if chave == "c" && caminhos.is_none() {
            caminhos = Some(lista.split(',').map(de_hex).collect::<Option<Vec<_>>>()?);
        } else {
            return None;
        }
    }
    Some(PedidoAuxiliar {
        desligar,
        alheios: alheios.unwrap_or_default(),
        caminhos: caminhos.unwrap_or_default(),
    })
}

/// `None` = abertura normal (o primeiro argumento não é o do auxiliar);
/// `Some(None)` = o auxiliar foi chamado com argumentos que não entende. Lê
/// os argumentos sem exigir Unicode: um argumento qualquer, numa abertura
/// normal, nunca derruba o app.
fn pedido_auxiliar(args: impl IntoIterator<Item = OsString>) -> Option<Option<PedidoAuxiliar>> {
    let mut it = args.into_iter();
    if it.next().as_deref() != Some(OsStr::new(ARG_AUXILIAR)) {
        return None;
    }
    let resto: Option<Vec<String>> = it.map(|a| a.into_string().ok()).collect();
    Some(resto.and_then(|r| ler_args_auxiliar(&r)))
}

/// O modo auxiliar: quando o app é aberto com `--ow-drs-p2`, grava o perfil
/// do driver e sai com um código que o app interpreta — antes de qualquer
/// coisa do Tauri subir. `None` = abertura normal.
pub fn modo_auxiliar() -> Option<i32> {
    let Some(pedido) = pedido_auxiliar(std::env::args_os().skip(1))? else {
        return Some(drs::SAIDA_ARGS);
    };
    Some(
        match drs::aplicar(pedido.desligar, &pedido.alheios, &pedido.caminhos) {
            Ok(_) => drs::SAIDA_OK,
            Err(e) => e.codigo_saida(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn alheio(perfil: &str, anterior: Option<u32>) -> Alheio {
        Alheio {
            perfil: perfil.into(),
            anterior,
        }
    }

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn helper_args_round_trip_including_odd_profile_names() {
        let alheios = vec![
            alheio("Meu llama", None),
            alheio("Perfil d'Ávila — \"teste\" 🚀", Some(1)),
        ];
        let caminhos = s(&["C:/Users/O'Brien/runtimes/b1/cuda-13.3/llama-server.exe"]);
        let args = args_auxiliar(false, &alheios, &caminhos);
        assert_eq!(args[0], ARG_AUXILIAR);
        assert_eq!(args[1], "on");
        assert!(args[2].starts_with("a="));
        assert!(args[3].starts_with("c="));
        for a in &args[2..] {
            assert!(
                a[2..]
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == ',' || c == ':')
            );
        }
        assert_eq!(
            ler_args_auxiliar(&args[1..]),
            Some(PedidoAuxiliar {
                desligar: false,
                alheios,
                caminhos: caminhos.clone()
            })
        );

        let off = args_auxiliar(true, &[alheio("ignorado", None)], &caminhos);
        assert_eq!(off.len(), 3, "desligar não leva lista de alheios");
        assert_eq!(
            ler_args_auxiliar(&off[1..]),
            Some(PedidoAuxiliar {
                desligar: true,
                alheios: vec![],
                caminhos
            })
        );
        assert_eq!(args_auxiliar(true, &[], &[]), s(&[ARG_AUXILIAR, "off"]));
        assert_eq!(
            ler_args_auxiliar(&s(&["on"])),
            Some(PedidoAuxiliar {
                desligar: false,
                alheios: vec![],
                caminhos: vec![]
            })
        );
    }

    #[test]
    fn helper_rejects_what_it_does_not_understand() {
        assert_eq!(ler_args_auxiliar(&[]), None);
        assert_eq!(ler_args_auxiliar(&s(&["talvez"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "zz"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "a=zz"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "a=abc"])), None);
        assert_eq!(
            ler_args_auxiliar(&s(&["on", "a=ff"])),
            None,
            "UTF-8 inválido"
        );
        assert_eq!(ler_args_auxiliar(&s(&["on", "a="])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "a=41:x"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["off", "a=4142"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "a=41", "a=42"])), None);
        assert_eq!(ler_args_auxiliar(&s(&["on", "c=41", "c=42"])), None);
    }

    #[test]
    fn a_normal_start_never_needs_unicode_arguments() {
        assert_eq!(pedido_auxiliar(os(&[])), None);
        assert_eq!(pedido_auxiliar(os(&["C:/qualquer.gguf"])), None);
        assert_eq!(
            pedido_auxiliar(os(&[ARG_AUXILIAR, "off"])),
            Some(Some(PedidoAuxiliar {
                desligar: true,
                alheios: vec![],
                caminhos: vec![]
            }))
        );
        assert_eq!(pedido_auxiliar(os(&[ARG_AUXILIAR, "x"])), Some(None));
    }

    /// Um surrogate solto (UTF-16 inválido) num argumento: `env::args()`
    /// entraria em pânico antes de qualquer log.
    #[cfg(windows)]
    #[test]
    fn invalid_utf16_arguments_do_not_panic() {
        use std::os::windows::ffi::OsStringExt;
        let ruim = OsString::from_wide(&[0x0041, 0xD800, 0x0042]);
        assert!(ruim.to_str().is_none());
        assert_eq!(pedido_auxiliar(vec![ruim.clone()]), None);
        assert_eq!(
            pedido_auxiliar(vec![OsString::from(ARG_AUXILIAR), ruim]),
            Some(None)
        );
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
    fn unknown_helper_codes_carry_no_words() {
        assert_eq!(detalhe_saida(2, ""), "2 (0x00000002)");
        assert_eq!(
            detalhe_saida(-1_073_741_819, "boom"),
            "-1073741819 (0xC0000005) boom"
        );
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
    fn restoring_reports_who_still_keeps_p2_off() {
        let depois = EstadoP2 {
            p2_desligado: true,
            suportado: true,
            apps: vec![drs::AppP2 {
                nome: "llama-server.exe".into(),
                perfil: Some("Meu llama".into()),
                perfil_proprio: false,
                p2: Some(0),
                definido_no_perfil: true,
            }],
            ..EstadoP2::nao_suportado()
        };
        let f = feito(false, &[], false, &depois, None);
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!(v["mantidoPor"], serde_json::json!(["Meu llama"]));
        assert_eq!(v["mantidoPeloGlobal"], false);
        assert_eq!(v["mudou"], false, "nada a desfazer: não há o que reiniciar");
        let f = feito(true, &[alheio("Meu llama", None)], true, &depois, None);
        assert!(f.mantido_por.is_empty(), "só ao restaurar");
        assert_eq!(f.alheios, s(&["Meu llama"]));
    }

    /// Desligar de novo soma à lembrança; restaurar a esvazia.
    #[test]
    fn the_memory_accumulates_when_turning_off_again() {
        let salvos = vec![alheio("Meu llama", None)];
        assert_eq!(lembrar_depois(true, &salvos, &[]), salvos);
        assert_eq!(
            lembrar_depois(true, &salvos, &[alheio("Outro", Some(1))]),
            vec![alheio("Meu llama", None), alheio("Outro", Some(1))]
        );
        assert!(lembrar_depois(false, &salvos, &[]).is_empty());
    }

    #[test]
    fn stored_memory_reads_old_and_new_shapes() {
        assert_eq!(
            ler_alheios(r#"["Meu llama"]"#),
            vec![alheio("Meu llama", None)]
        );
        assert_eq!(
            ler_alheios(r#"[{"perfil":"X","anterior":1},{"perfil":"Y","anterior":null}]"#),
            vec![alheio("X", Some(1)), alheio("Y", None)]
        );
        assert!(ler_alheios("lixo").is_empty());
        let ida = serde_json::to_string(&[alheio("X", Some(1))]).unwrap();
        assert_eq!(ler_alheios(&ida), vec![alheio("X", Some(1))]);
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
