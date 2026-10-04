//! "CUDA - Force P2 State" no perfil de aplicativo do driver NVIDIA (NVAPI DRS).
//!
//! Sob carga CUDA o driver NVIDIA põe a placa em P2, e em P2 a memória roda
//! abaixo do clock de fábrica: numa RTX 3090 com o driver 617.14, 9501 MHz em
//! vez de 9751. Gerar tokens é limitado pela banda de memória, então essa
//! diferença vale uns 2–3% de tokens por segundo. O próprio driver desliga o
//! P2 por perfil de aplicativo para o Discord, o OBS e o NVIDIA Broadcast; aqui
//! fazemos o mesmo num perfil nosso, que cobre `llama-server.exe` e
//! `llama-bench.exe` (o benchmark tem de medir o mesmo motor que serve).
//!
//! Fatos que o código assume, todos conferidos contra o driver 617.14 só com
//! leitura (nada aqui foi gravado no driver durante o desenvolvimento):
//! - o setting `0x50166C5E` é DWORD, 0 = Off e 1 = On; a NVIDIA não o
//!   documenta, e no perfil base o `GetSetting` devolve -160 ("não definido":
//!   vale o padrão do driver, que é On);
//! - o `nvapi64.dll` só exporta `nvapi_QueryInterface`; as funções saem por
//!   ID. Para gravar e ler o setting usamos as variantes internas
//!   (`SetSettingEx`/`GetSettingEx`), com a pública como reserva — como o
//!   NVIDIA Profile Inspector e o Special K;
//! - o nome do aplicativo vai solto e em minúsculas: casa com qualquer
//!   caminho e sobrevive à troca de build do motor;
//! - o driver aplica o setting quando o processo carrega o CUDA: o servidor
//!   inteiro precisa reiniciar para valer.
//!
//! O que este módulo NUNCA faz: tocar no perfil base/global, ou mexer em
//! qualquer setting além deste. Desfazer apaga o NOSSO perfil e, nos perfis de
//! outros que o app precisou usar, só o nosso setting.
//!
//! A lógica (o que criar, o que gravar, o que desfazer) é genérica sobre
//! [`SessaoDrs`], para ser testada com um driver de mentira; a FFI de verdade
//! só existe no Windows.

use serde::Serialize;

/// "CUDA - Force P2 State".
pub const P2_SETTING_ID: u32 = 0x5016_6C5E;
/// O valor que desliga o P2 forçado.
pub const P2_DESLIGADO: u32 = 0;
/// O perfil de aplicativo que o app cria e é o único que ele apaga.
pub const NOME_PERFIL: &str = "OpenWeights (llama.cpp)";
/// Os executáveis cobertos: o servidor e o benchmark, soltos e em minúsculas.
pub const APPS: [&str; 2] = ["llama-server.exe", "llama-bench.exe"];

/// Códigos de retorno da NVAPI (`nvapi_lite_common.h`, R615).
pub mod status {
    pub const OK: i32 = 0;
    pub const ERROR: i32 = -1;
    pub const LIBRARY_NOT_FOUND: i32 = -2;
    pub const NO_IMPLEMENTATION: i32 = -3;
    pub const API_NOT_INITIALIZED: i32 = -4;
    pub const INVALID_ARGUMENT: i32 = -5;
    pub const NVIDIA_DEVICE_NOT_FOUND: i32 = -6;
    pub const INCOMPATIBLE_STRUCT_VERSION: i32 = -9;
    pub const INVALID_USER_PRIVILEGE: i32 = -137;
    pub const SETTING_NOT_FOUND: i32 = -160;
    pub const PROFILE_NOT_FOUND: i32 = -163;
    pub const PROFILE_NAME_IN_USE: i32 = -164;
    pub const PROFILE_NAME_EMPTY: i32 = -165;
    /// O que o `FindApplicationByName` devolve quando o exe não está em perfil
    /// nenhum (o `NVAPI_APPLICATION_NOT_FOUND` que o header cita não existe).
    pub const EXECUTABLE_NOT_FOUND: i32 = -166;
    /// O exe já está noutro perfil.
    pub const EXECUTABLE_ALREADY_IN_USE: i32 = -167;
    pub const ACCESS_DENIED: i32 = -175;
    pub const EXECUTABLE_PATH_IS_AMBIGUOUS: i32 = -182;
}

/// O nome do código, para a mensagem dizer algo que se pesquisa.
pub fn nome_status(st: i32) -> &'static str {
    match st {
        status::OK => "NVAPI_OK",
        status::ERROR => "NVAPI_ERROR",
        status::LIBRARY_NOT_FOUND => "NVAPI_LIBRARY_NOT_FOUND",
        status::NO_IMPLEMENTATION => "NVAPI_NO_IMPLEMENTATION",
        status::API_NOT_INITIALIZED => "NVAPI_API_NOT_INITIALIZED",
        status::INVALID_ARGUMENT => "NVAPI_INVALID_ARGUMENT",
        status::NVIDIA_DEVICE_NOT_FOUND => "NVAPI_NVIDIA_DEVICE_NOT_FOUND",
        status::INCOMPATIBLE_STRUCT_VERSION => "NVAPI_INCOMPATIBLE_STRUCT_VERSION",
        status::INVALID_USER_PRIVILEGE => "NVAPI_INVALID_USER_PRIVILEGE",
        status::SETTING_NOT_FOUND => "NVAPI_SETTING_NOT_FOUND",
        status::PROFILE_NOT_FOUND => "NVAPI_PROFILE_NOT_FOUND",
        status::PROFILE_NAME_IN_USE => "NVAPI_PROFILE_NAME_IN_USE",
        status::PROFILE_NAME_EMPTY => "NVAPI_PROFILE_NAME_EMPTY",
        status::EXECUTABLE_NOT_FOUND => "NVAPI_EXECUTABLE_NOT_FOUND",
        status::EXECUTABLE_ALREADY_IN_USE => "NVAPI_EXECUTABLE_ALREADY_IN_USE",
        status::ACCESS_DENIED => "NVAPI_ACCESS_DENIED",
        status::EXECUTABLE_PATH_IS_AMBIGUOUS => "NVAPI_EXECUTABLE_PATH_IS_AMBIGUOUS",
        _ => "NVAPI desconhecido",
    }
}

/// IDs do `nvapi_QueryInterface` (`nvapi_interface.h`, R615; os internos vêm
/// do NVIDIA Profile Inspector e do Special K, e existem no 617.14).
pub mod ids {
    pub const INITIALIZE: u32 = 0x0150_E828;
    pub const DRS_CREATE_SESSION: u32 = 0x0694_D52E;
    pub const DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
    pub const DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
    pub const DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
    pub const DRS_CREATE_PROFILE: u32 = 0xCC17_6068;
    pub const DRS_DELETE_PROFILE: u32 = 0x1709_3206;
    pub const DRS_FIND_PROFILE_BY_NAME: u32 = 0x7E4A_9A0B;
    pub const DRS_GET_PROFILE_INFO: u32 = 0x61CD_6FD6;
    pub const DRS_CREATE_APPLICATION: u32 = 0x4347_A9DE;
    pub const DRS_FIND_APPLICATION_BY_NAME: u32 = 0xEEE5_66B2;
    pub const DRS_SET_SETTING: u32 = 0x577D_D202;
    pub const DRS_GET_SETTING: u32 = 0x73BF_8338;
    pub const DRS_DELETE_PROFILE_SETTING: u32 = 0xE4A2_6362;
    /// Internos (não documentados), tentados antes dos públicos.
    pub const DRS_SET_SETTING_EX: u32 = 0x8A2C_F5F5;
    pub const DRS_GET_SETTING_EX: u32 = 0xEA99_498D;
    pub const DRS_DELETE_PROFILE_SETTING_EX: u32 = 0xD20D_29DF;
}

// ------------------------------------------------------------- estruturas --

/// `NVAPI_UNICODE_STRING_MAX`.
pub const UNICODE_MAX: usize = 2048;
/// `NvAPI_UnicodeString`: UTF-16 terminado em zero, tamanho fixo.
pub type UnicodeString = [u16; UNICODE_MAX];

/// `MAKE_NVAPI_VERSION(tipo, v)`: o tamanho da struct nos 16 bits de baixo.
pub const fn versao(tamanho: usize, v: u32) -> u32 {
    tamanho as u32 | (v << 16)
}

/// As unions `predefined`/`current` do `NVDRS_SETTING_V1`.
///
/// No R615 elas ganharam um membro `NvU64`, que com o alinhamento natural
/// empurra a struct para 12328 bytes — e o driver recusa a versão com -9.
/// O header usa `pack(4)`; aqui a union vira um bloco de palavras de 32 bits
/// do tamanho do maior membro (`NVDRS_BINARY_SETTING`: u32 + 4096 bytes), que
/// dá o mesmo layout sem `packed`. O DWORD é a primeira palavra.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ValorSetting {
    pub valor: u32,
    pub resto: [u32; 1024],
}

/// `NVDRS_SETTING_V1` (12320 bytes, versão `0x00013020`).
#[repr(C)]
pub struct NvdrsSetting {
    pub version: u32,
    pub setting_name: UnicodeString,
    pub setting_id: u32,
    pub setting_type: i32,
    pub setting_location: i32,
    pub is_current_predefined: u32,
    pub is_predefined_valid: u32,
    pub predefined: ValorSetting,
    pub current: ValorSetting,
}

/// `NVDRS_APPLICATION_V4` (20492 bytes, versão `0x0004500C`).
#[repr(C)]
pub struct NvdrsApplication {
    pub version: u32,
    pub is_predefined: u32,
    pub app_name: UnicodeString,
    pub user_friendly_name: UnicodeString,
    pub launcher: UnicodeString,
    pub file_in_folder: UnicodeString,
    /// `isMetro:1`, `isCommandLine:1`, `reserved:30`.
    pub flags: u32,
    pub command_line: UnicodeString,
}

/// `NVDRS_PROFILE_V1` (4116 bytes, versão `0x00011014`).
#[repr(C)]
pub struct NvdrsProfile {
    pub version: u32,
    pub profile_name: UnicodeString,
    /// `NVDRS_GPU_SUPPORT`: campos de bits num NvU32, só leitura.
    pub gpu_support: u32,
    pub is_predefined: u32,
    pub num_of_apps: u32,
    pub num_of_settings: u32,
}

pub const NVDRS_SETTING_VER: u32 = versao(std::mem::size_of::<NvdrsSetting>(), 1);
pub const NVDRS_APPLICATION_VER: u32 = versao(std::mem::size_of::<NvdrsApplication>(), 4);
pub const NVDRS_PROFILE_VER: u32 = versao(std::mem::size_of::<NvdrsProfile>(), 1);
/// `NVDRS_DWORD_TYPE`.
pub const NVDRS_DWORD_TYPE: i32 = 0;
/// `NVDRS_CURRENT_PROFILE_LOCATION`: o setting está no próprio perfil.
pub const NVDRS_CURRENT_PROFILE_LOCATION: i32 = 0;

macro_rules! zerada {
    ($t:ty) => {
        impl $t {
            /// Zerada e no heap (são structs de 4 a 20 KB). Só inteiros:
            /// zero é um valor válido de todos os campos.
            pub fn zerada() -> Box<Self> {
                // SAFETY: a struct só tem inteiros e arrays de inteiros, para
                // os quais o padrão de bits zero é válido.
                unsafe { Box::<Self>::new_zeroed().assume_init() }
            }
        }
    };
}
zerada!(NvdrsSetting);
zerada!(NvdrsApplication);
zerada!(NvdrsProfile);

/// Texto para `NvAPI_UnicodeString`: UTF-16, cortado em 2047 unidades para
/// sempre sobrar o zero do fim.
pub fn para_unicode(s: &str) -> UnicodeString {
    let mut buf = [0u16; UNICODE_MAX];
    for (dst, src) in buf.iter_mut().take(UNICODE_MAX - 1).zip(s.encode_utf16()) {
        *dst = src;
    }
    buf
}

/// `NvAPI_UnicodeString` para texto: até o primeiro zero.
pub fn de_unicode(buf: &[u16]) -> String {
    let fim = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..fim])
}

// ------------------------------------------------------------------ erros --

/// O que pode dar errado, no nível em que a tela precisa decidir algo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDrs {
    /// Sem `nvapi64.dll`, sem placa NVIDIA, fora do Windows ou um driver que
    /// não tem as funções. Não é erro de quem usa: a opção some.
    NaoSuportado(String),
    /// O driver recusou por privilégio: precisa de um processo elevado.
    PrecisaAdmin,
    /// Qualquer outra recusa do driver.
    Driver { funcao: String, status: i32 },
    /// O driver disse que gravou, mas uma sessão nova não enxerga a mudança.
    NaoConfirmado,
}

impl ErroDrs {
    /// Classifica um código de retorno de uma função.
    pub fn de_status(funcao: &str, st: i32) -> Self {
        match st {
            status::ACCESS_DENIED | status::INVALID_USER_PRIVILEGE => ErroDrs::PrecisaAdmin,
            _ => ErroDrs::Driver {
                funcao: funcao.to_string(),
                status: st,
            },
        }
    }

    /// O código NVAPI, quando o erro veio de um.
    pub fn status(&self) -> Option<i32> {
        match self {
            ErroDrs::Driver { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// Uma palavra estável para a tela traduzir.
    pub fn tipo(&self) -> &'static str {
        match self {
            ErroDrs::NaoSuportado(_) => "nao-suportado",
            ErroDrs::PrecisaAdmin => "admin",
            ErroDrs::Driver { .. } => "driver",
            ErroDrs::NaoConfirmado => "nao-confirmado",
        }
    }

    /// O código de saída do auxiliar elevado (`--ow-drs-p2`). O erro do driver
    /// leva o código NVAPI junto: `100000 + |status|`.
    pub fn codigo_saida(&self) -> i32 {
        match self {
            ErroDrs::NaoSuportado(_) => SAIDA_NAO_SUPORTADO,
            ErroDrs::PrecisaAdmin => SAIDA_PRECISA_ADMIN,
            ErroDrs::NaoConfirmado => SAIDA_NAO_CONFIRMADO,
            ErroDrs::Driver { status, .. } if (-999..0).contains(status) => {
                SAIDA_DRIVER_BASE - status
            }
            ErroDrs::Driver { .. } => SAIDA_DRIVER,
        }
    }

    /// O inverso de [`ErroDrs::codigo_saida`]: `None` para um código que o
    /// auxiliar não produz (quem chama mostra o número cru).
    pub fn de_codigo_saida(codigo: i32) -> Option<Result<(), ErroDrs>> {
        let funcao = || "auxiliar".to_string();
        Some(Err(match codigo {
            SAIDA_OK => return Some(Ok(())),
            SAIDA_NAO_SUPORTADO => ErroDrs::NaoSuportado("auxiliar".into()),
            SAIDA_PRECISA_ADMIN => ErroDrs::PrecisaAdmin,
            SAIDA_NAO_CONFIRMADO => ErroDrs::NaoConfirmado,
            SAIDA_DRIVER => ErroDrs::Driver {
                funcao: funcao(),
                status: status::ERROR,
            },
            c if (SAIDA_DRIVER_BASE + 1..SAIDA_DRIVER_BASE + 1000).contains(&c) => {
                ErroDrs::Driver {
                    funcao: funcao(),
                    status: SAIDA_DRIVER_BASE - c,
                }
            }
            _ => return None,
        }))
    }
}

impl std::fmt::Display for ErroDrs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDrs::NaoSuportado(motivo) => write!(f, "perfil do driver indisponível: {motivo}"),
            ErroDrs::PrecisaAdmin => f.write_str("o driver exige administrador para gravar"),
            ErroDrs::Driver { funcao, status } => {
                write!(f, "{funcao}: {} ({status})", nome_status(*status))
            }
            ErroDrs::NaoConfirmado => {
                f.write_str("o driver aceitou, mas a releitura não mostra a mudança")
            }
        }
    }
}

impl std::error::Error for ErroDrs {}

pub const SAIDA_OK: i32 = 0;
/// Argumentos que o auxiliar não entende.
pub const SAIDA_ARGS: i32 = 2;
pub const SAIDA_NAO_SUPORTADO: i32 = 10;
pub const SAIDA_PRECISA_ADMIN: i32 = 11;
pub const SAIDA_DRIVER: i32 = 12;
pub const SAIDA_NAO_CONFIRMADO: i32 = 13;
pub const SAIDA_DRIVER_BASE: i32 = 100_000;

// ------------------------------------------------------------------ lógica --

/// O setting lido num perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeituraP2 {
    pub valor: u32,
    /// Definido no próprio perfil (e não herdado do global).
    pub no_proprio_perfil: bool,
}

/// As chamadas DRS de que a lógica precisa, numa sessão já carregada. Cada
/// implementação é uma sessão: nada vai para o driver sem [`SessaoDrs::salvar`].
pub trait SessaoDrs {
    type Perfil: Copy;
    /// `None` quando o exe não está em perfil nenhum (-166).
    fn achar_app(&mut self, app: &str) -> Result<Option<Self::Perfil>, ErroDrs>;
    /// `None` quando não existe (-163).
    fn achar_perfil(&mut self, nome: &str) -> Result<Option<Self::Perfil>, ErroDrs>;
    fn criar_perfil(&mut self, nome: &str) -> Result<Self::Perfil, ErroDrs>;
    fn criar_app(&mut self, perfil: Self::Perfil, app: &str) -> Result<(), ErroDrs>;
    fn nome_do_perfil(&mut self, perfil: Self::Perfil) -> Result<String, ErroDrs>;
    /// `None` quando o setting não está definido em lugar nenhum (-160): vale
    /// o padrão do driver, que é On.
    fn ler_p2(&mut self, perfil: Self::Perfil) -> Result<Option<LeituraP2>, ErroDrs>;
    fn gravar_p2(&mut self, perfil: Self::Perfil, valor: u32) -> Result<(), ErroDrs>;
    fn apagar_perfil(&mut self, perfil: Self::Perfil) -> Result<(), ErroDrs>;
    /// Apaga só o nosso setting do perfil (sem setting, não faz nada).
    fn apagar_p2(&mut self, perfil: Self::Perfil) -> Result<(), ErroDrs>;
    fn salvar(&mut self) -> Result<(), ErroDrs>;
}

/// Um executável coberto e onde ele está no driver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppP2 {
    pub nome: String,
    /// O perfil que o driver aplica a ele; `None` = nenhum (vale o global).
    pub perfil: Option<String>,
    /// O perfil é o nosso.
    pub perfil_proprio: bool,
    /// O valor em vigor; `None` = não definido (padrão do driver: On).
    pub p2: Option<u32>,
    /// O valor está no próprio perfil do app, não herdado.
    pub definido_no_perfil: bool,
}

/// O que o driver diz agora. Fonte da verdade da opção.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoP2 {
    pub suportado: bool,
    /// Todos os executáveis cobertos estão com o P2 forçado desligado.
    pub p2_desligado: bool,
    /// O nome do perfil que o app usa.
    pub perfil: String,
    /// O nosso perfil existe no driver.
    pub perfil_proprio: bool,
    pub apps: Vec<AppP2>,
    pub erro: Option<String>,
}

impl EstadoP2 {
    pub fn nao_suportado() -> Self {
        EstadoP2 {
            suportado: false,
            p2_desligado: false,
            perfil: NOME_PERFIL.to_string(),
            perfil_proprio: false,
            apps: Vec::new(),
            erro: None,
        }
    }

    pub fn com_erro(e: &ErroDrs) -> Self {
        EstadoP2 {
            suportado: true,
            erro: Some(e.to_string()),
            ..Self::nao_suportado()
        }
    }
}

fn e_nosso(nome: &str) -> bool {
    nome.eq_ignore_ascii_case(NOME_PERFIL)
}

/// Num perfil alheio, só gravamos (e só lembramos de desfazer) quando o
/// setting ainda não está em 0 ali mesmo: um 0 que já existia é de outra
/// pessoa, e desfazer não pode apagá-lo.
fn precisa_gravar_alheio(leitura: Option<LeituraP2>) -> bool {
    !matches!(
        leitura,
        Some(LeituraP2 {
            valor: P2_DESLIGADO,
            no_proprio_perfil: true
        })
    )
}

/// Lê, sem gravar nada, onde cada executável está e com que valor.
pub fn ler_estado<S: SessaoDrs>(s: &mut S) -> Result<EstadoP2, ErroDrs> {
    let perfil_proprio = s.achar_perfil(NOME_PERFIL)?.is_some();
    let mut apps = Vec::new();
    for nome in APPS {
        let (perfil, leitura) = match s.achar_app(nome)? {
            Some(p) => (Some(s.nome_do_perfil(p)?), s.ler_p2(p)?),
            None => (None, None),
        };
        apps.push(AppP2 {
            nome: nome.to_string(),
            perfil_proprio: perfil.as_deref().is_some_and(e_nosso),
            perfil,
            p2: leitura.map(|l| l.valor),
            definido_no_perfil: leitura.is_some_and(|l| l.no_proprio_perfil),
        });
    }
    Ok(EstadoP2 {
        suportado: true,
        p2_desligado: apps.iter().all(|a| a.p2 == Some(P2_DESLIGADO)),
        perfil: NOME_PERFIL.to_string(),
        perfil_proprio,
        apps,
        erro: None,
    })
}

/// Os perfis alheios em que [`desligar_p2`] gravaria, calculados a partir do
/// estado ANTES de gravar. É o que o app guarda para desfazer quando quem
/// gravou foi o auxiliar elevado, que não tem como devolver a lista.
pub fn alheios_gravados_por(antes: &EstadoP2) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in &antes.apps {
        let Some(nome) = a.perfil.as_deref() else {
            continue;
        };
        if a.perfil_proprio || out.iter().any(|n| n == nome) {
            continue;
        }
        let leitura = a.p2.map(|valor| LeituraP2 {
            valor,
            no_proprio_perfil: a.definido_no_perfil,
        });
        if precisa_gravar_alheio(leitura) {
            out.push(nome.to_string());
        }
    }
    out
}

fn obter_ou_criar_perfil<S: SessaoDrs>(s: &mut S) -> Result<S::Perfil, ErroDrs> {
    if let Some(p) = s.achar_perfil(NOME_PERFIL)? {
        return Ok(p);
    }
    match s.criar_perfil(NOME_PERFIL) {
        Ok(p) => Ok(p),
        // Já existe (com outra caixa, por exemplo): é o nosso mesmo.
        Err(e) if e.status() == Some(status::PROFILE_NAME_IN_USE) => {
            s.achar_perfil(NOME_PERFIL)?.ok_or(e)
        }
        Err(e) => Err(e),
    }
}

/// Desliga o P2 forçado para os executáveis cobertos e salva.
///
/// Cria (ou reaproveita) o nosso perfil e põe nele os executáveis que não
/// estão em perfil nenhum. Um executável que já está no perfil de outro
/// (-167) fica onde está: gravamos o setting lá — só ele — e devolvemos o
/// nome desse perfil para que desfazer saiba onde voltar.
pub fn desligar_p2<S: SessaoDrs>(s: &mut S) -> Result<Vec<String>, ErroDrs> {
    let nosso = obter_ou_criar_perfil(s)?;
    let mut alvos = vec![nosso];
    let mut alheios: Vec<String> = Vec::new();
    for app in APPS {
        let perfil = match s.achar_app(app)? {
            Some(p) => p,
            None => match s.criar_app(nosso, app) {
                Ok(()) => continue,
                Err(e) if e.status() == Some(status::EXECUTABLE_ALREADY_IN_USE) => {
                    s.achar_app(app)?.ok_or(e)?
                }
                Err(e) => return Err(e),
            },
        };
        let nome = s.nome_do_perfil(perfil)?;
        if e_nosso(&nome) || alheios.contains(&nome) {
            continue;
        }
        if precisa_gravar_alheio(s.ler_p2(perfil)?) {
            alvos.push(perfil);
            alheios.push(nome);
        }
    }
    for p in alvos {
        s.gravar_p2(p, P2_DESLIGADO)?;
    }
    s.salvar()?;
    Ok(alheios)
}

/// Um passo de desfazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoRestaurar<P> {
    /// Apagar o setting num perfil alheio onde o app o gravou.
    ApagarSetting(P),
    /// Apagar o nosso perfil inteiro.
    ApagarPerfil(P),
}

/// O que desfazer: o nosso perfil inteiro e, nos perfis alheios que o app
/// lembra de ter usado, só o nosso setting. Perfil alheio que não está na
/// lista não é tocado — sem a lembrança, não há como saber se o 0 é nosso.
pub fn planejar_restauracao<S: SessaoDrs>(
    s: &mut S,
    alheios_gravados: &[String],
) -> Result<Vec<AcaoRestaurar<S::Perfil>>, ErroDrs> {
    let mut plano = Vec::new();
    let mut vistos: Vec<String> = Vec::new();
    for app in APPS {
        let Some(p) = s.achar_app(app)? else {
            continue;
        };
        let nome = s.nome_do_perfil(p)?;
        if e_nosso(&nome) || vistos.contains(&nome) {
            continue;
        }
        let gravamos = alheios_gravados.iter().any(|a| a == &nome);
        vistos.push(nome);
        if gravamos && s.ler_p2(p)?.is_some_and(|l| l.no_proprio_perfil) {
            plano.push(AcaoRestaurar::ApagarSetting(p));
        }
    }
    if let Some(p) = s.achar_perfil(NOME_PERFIL)? {
        plano.push(AcaoRestaurar::ApagarPerfil(p));
    }
    Ok(plano)
}

/// Desfaz [`desligar_p2`] e salva. Devolve se havia algo a desfazer.
pub fn restaurar_p2<S: SessaoDrs>(s: &mut S, alheios_gravados: &[String]) -> Result<bool, ErroDrs> {
    let plano = planejar_restauracao(s, alheios_gravados)?;
    if plano.is_empty() {
        return Ok(false);
    }
    for acao in plano {
        match acao {
            AcaoRestaurar::ApagarSetting(p) => s.apagar_p2(p)?,
            AcaoRestaurar::ApagarPerfil(p) => s.apagar_perfil(p)?,
        }
    }
    s.salvar()?;
    Ok(true)
}

/// A releitura numa sessão nova confirma o que foi pedido?
pub fn confirmar(desligar: bool, depois: &EstadoP2) -> Result<(), ErroDrs> {
    let ok = if desligar {
        depois.p2_desligado
    } else {
        !depois.perfil_proprio
    };
    if ok {
        Ok(())
    } else {
        Err(ErroDrs::NaoConfirmado)
    }
}

/// A pessoa ligou a opção, mas o driver não a tem mais — o caso típico é uma
/// atualização de driver que zerou os perfis.
pub fn driver_perdeu(estado: &EstadoP2, desejado: bool) -> bool {
    desejado && estado.suportado && estado.erro.is_none() && !estado.p2_desligado
}

// --------------------------------------------------------------- API real --

/// O que o driver diz agora. Nunca falha: sem suporte, `suportado = false`;
/// com erro do driver, o erro vai no campo.
pub fn estado() -> EstadoP2 {
    #[cfg(windows)]
    {
        match nvapi::com_sessao(ler_estado) {
            Ok(e) => e,
            Err(ErroDrs::NaoSuportado(motivo)) => {
                log::debug!("perfil do driver indisponível: {motivo}");
                EstadoP2::nao_suportado()
            }
            Err(e) => EstadoP2::com_erro(&e),
        }
    }
    #[cfg(not(windows))]
    {
        EstadoP2::nao_suportado()
    }
}

/// Desliga (`desligar = true`) ou restaura o P2 forçado, e confirma relendo
/// numa sessão nova. Devolve os perfis alheios em que gravou.
///
/// GRAVA NO DRIVER. Só a tela (no clique) e o auxiliar elevado chamam isto.
pub fn aplicar(desligar: bool, alheios_gravados: &[String]) -> Result<Vec<String>, ErroDrs> {
    #[cfg(windows)]
    {
        let gravados = nvapi::com_sessao(|s| {
            if desligar {
                desligar_p2(s)
            } else {
                restaurar_p2(s, alheios_gravados).map(|_| Vec::new())
            }
        })?;
        let depois = nvapi::com_sessao(ler_estado)?;
        confirmar(desligar, &depois)?;
        Ok(gravados)
    }
    #[cfg(not(windows))]
    {
        let _ = (desligar, alheios_gravados);
        Err(ErroDrs::NaoSuportado("só existe no Windows".into()))
    }
}

#[cfg(windows)]
mod nvapi {
    //! A FFI: `nvapi64.dll` carregado em tempo de execução, funções pelo
    //! `nvapi_QueryInterface`, uma sessão DRS por operação.

    use super::*;
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::{Mutex, OnceLock};

    type H = *mut c_void;
    type FnQuery = unsafe extern "C" fn(u32) -> *mut c_void;
    type FnVazio = unsafe extern "C" fn() -> i32;
    type FnCriarSessao = unsafe extern "C" fn(*mut H) -> i32;
    type FnSessao = unsafe extern "C" fn(H) -> i32;
    type FnAcharPerfil = unsafe extern "C" fn(H, *const u16, *mut H) -> i32;
    type FnCriarPerfil = unsafe extern "C" fn(H, *mut NvdrsProfile, *mut H) -> i32;
    type FnPerfil = unsafe extern "C" fn(H, H) -> i32;
    type FnInfoPerfil = unsafe extern "C" fn(H, H, *mut NvdrsProfile) -> i32;
    type FnCriarApp = unsafe extern "C" fn(H, H, *mut NvdrsApplication) -> i32;
    type FnAcharApp = unsafe extern "C" fn(H, *const u16, *mut H, *mut NvdrsApplication) -> i32;
    type FnSet = unsafe extern "C" fn(H, H, *mut NvdrsSetting) -> i32;
    type FnSetEx = unsafe extern "C" fn(H, H, *mut NvdrsSetting, usize, usize) -> i32;
    type FnGet = unsafe extern "C" fn(H, H, u32, *mut NvdrsSetting) -> i32;
    type FnGetEx = unsafe extern "C" fn(H, H, u32, *mut NvdrsSetting, usize) -> i32;
    type FnApagarSetting = unsafe extern "C" fn(H, H, u32) -> i32;

    enum Set {
        Ex(FnSetEx),
        Publica(FnSet),
    }
    enum Get {
        Ex(FnGetEx),
        Publica(FnGet),
    }

    struct Api {
        _lib: Library,
        criar_sessao: FnCriarSessao,
        destruir_sessao: FnSessao,
        carregar: FnSessao,
        salvar: FnSessao,
        achar_perfil: FnAcharPerfil,
        criar_perfil: FnCriarPerfil,
        apagar_perfil: FnPerfil,
        info_perfil: FnInfoPerfil,
        criar_app: FnCriarApp,
        achar_app: FnAcharApp,
        set: Set,
        get: Get,
        apagar_setting: FnApagarSetting,
    }

    /// Carregada uma vez e nunca descarregada (o NVML faz o mesmo).
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    /// Uma sessão DRS por vez no processo.
    static TRAVA: Mutex<()> = Mutex::new(());

    fn carregar_api() -> Result<Api, String> {
        // Só da System32: nunca um `nvapi64.dll` plantado ao lado do app.
        // SAFETY: carregar a DLL do driver roda o DllMain dela, como em
        // qualquer programa que usa a NVAPI.
        let lib = unsafe { Library::load_with_flags("nvapi64.dll", LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| format!("nvapi64.dll: {e}"))?;
        // SAFETY: `nvapi_QueryInterface` tem esta assinatura (cdecl, u32 → ptr).
        let query: FnQuery = unsafe {
            *lib.get::<FnQuery>(b"nvapi_QueryInterface\0")
                .map_err(|e| format!("nvapi_QueryInterface: {e}"))?
        };
        let ponteiro = |id: u32| -> Option<*mut c_void> {
            // SAFETY: perguntar por um ID só devolve um ponteiro (ou nulo).
            let p = unsafe { query(id) };
            (!p.is_null()).then_some(p)
        };
        macro_rules! funcao {
            ($id:expr, $t:ty) => {{
                let p = ponteiro($id).ok_or_else(|| format!("função 0x{:08X} ausente", $id))?;
                // SAFETY: o ID corresponde a esta assinatura no `nvapi.h`.
                unsafe { std::mem::transmute::<*mut c_void, $t>(p) }
            }};
        }
        macro_rules! opcional {
            ($id:expr, $t:ty) => {
                ponteiro($id).map(|p| {
                    // SAFETY: assinatura das variantes internas, a mesma que o
                    // NVIDIA Profile Inspector e o Special K usam.
                    unsafe { std::mem::transmute::<*mut c_void, $t>(p) }
                })
            };
        }

        let inicializar = funcao!(ids::INITIALIZE, FnVazio);
        // SAFETY: sem argumentos; chamar de novo é permitido.
        let st = unsafe { inicializar() };
        if st != status::OK {
            return Err(format!("NvAPI_Initialize: {} ({st})", nome_status(st)));
        }

        let set = match opcional!(ids::DRS_SET_SETTING_EX, FnSetEx) {
            Some(f) => Set::Ex(f),
            None => Set::Publica(funcao!(ids::DRS_SET_SETTING, FnSet)),
        };
        let get = match opcional!(ids::DRS_GET_SETTING_EX, FnGetEx) {
            Some(f) => Get::Ex(f),
            None => Get::Publica(funcao!(ids::DRS_GET_SETTING, FnGet)),
        };
        let apagar_setting = match opcional!(ids::DRS_DELETE_PROFILE_SETTING_EX, FnApagarSetting) {
            Some(f) => f,
            None => funcao!(ids::DRS_DELETE_PROFILE_SETTING, FnApagarSetting),
        };
        Ok(Api {
            criar_sessao: funcao!(ids::DRS_CREATE_SESSION, FnCriarSessao),
            destruir_sessao: funcao!(ids::DRS_DESTROY_SESSION, FnSessao),
            carregar: funcao!(ids::DRS_LOAD_SETTINGS, FnSessao),
            salvar: funcao!(ids::DRS_SAVE_SETTINGS, FnSessao),
            achar_perfil: funcao!(ids::DRS_FIND_PROFILE_BY_NAME, FnAcharPerfil),
            criar_perfil: funcao!(ids::DRS_CREATE_PROFILE, FnCriarPerfil),
            apagar_perfil: funcao!(ids::DRS_DELETE_PROFILE, FnPerfil),
            info_perfil: funcao!(ids::DRS_GET_PROFILE_INFO, FnInfoPerfil),
            criar_app: funcao!(ids::DRS_CREATE_APPLICATION, FnCriarApp),
            achar_app: funcao!(ids::DRS_FIND_APPLICATION_BY_NAME, FnAcharApp),
            set,
            get,
            apagar_setting,
            _lib: lib,
        })
    }

    fn api() -> Result<&'static Api, ErroDrs> {
        API.get_or_init(carregar_api)
            .as_ref()
            .map_err(|e| ErroDrs::NaoSuportado(e.clone()))
    }

    fn ok(funcao: &str, st: i32) -> Result<(), ErroDrs> {
        if st == status::OK {
            Ok(())
        } else {
            Err(ErroDrs::de_status(funcao, st))
        }
    }

    /// Uma sessão DRS carregada. O `Drop` a destrói sempre — inclusive no
    /// caminho de erro —, e sem `salvar` nada do que ela mudou chega ao driver.
    pub(super) struct Sessao {
        api: &'static Api,
        h: H,
    }

    impl Drop for Sessao {
        fn drop(&mut self) {
            // SAFETY: `h` veio do CreateSession e só é destruído aqui.
            unsafe { (self.api.destruir_sessao)(self.h) };
        }
    }

    /// Abre uma sessão, carrega os perfis do sistema, roda `f` e destrói.
    pub(super) fn com_sessao<T>(
        f: impl FnOnce(&mut Sessao) -> Result<T, ErroDrs>,
    ) -> Result<T, ErroDrs> {
        let api = api()?;
        let _trava = TRAVA.lock().unwrap_or_else(|e| e.into_inner());
        let mut h: H = null_mut();
        // SAFETY: ponteiro de saída válido.
        ok("DRS_CreateSession", unsafe { (api.criar_sessao)(&mut h) })?;
        let mut s = Sessao { api, h };
        // SAFETY: sessão recém-criada.
        ok("DRS_LoadSettings", unsafe { (api.carregar)(h) })?;
        f(&mut s)
    }

    fn handle(p: usize) -> H {
        p as H
    }

    impl SessaoDrs for Sessao {
        type Perfil = usize;

        fn achar_app(&mut self, app: &str) -> Result<Option<usize>, ErroDrs> {
            let nome = para_unicode(app);
            let mut info = NvdrsApplication::zerada();
            info.version = NVDRS_APPLICATION_VER;
            let mut p: H = null_mut();
            // SAFETY: buffers do tamanho que o header define, versão certa.
            let st = unsafe { (self.api.achar_app)(self.h, nome.as_ptr(), &mut p, &mut *info) };
            match st {
                status::OK => Ok(Some(p as usize)),
                status::EXECUTABLE_NOT_FOUND => Ok(None),
                _ => Err(ErroDrs::de_status("DRS_FindApplicationByName", st)),
            }
        }

        fn achar_perfil(&mut self, nome: &str) -> Result<Option<usize>, ErroDrs> {
            let nome = para_unicode(nome);
            let mut p: H = null_mut();
            // SAFETY: string terminada em zero, ponteiro de saída válido.
            let st = unsafe { (self.api.achar_perfil)(self.h, nome.as_ptr(), &mut p) };
            match st {
                status::OK => Ok(Some(p as usize)),
                status::PROFILE_NOT_FOUND => Ok(None),
                _ => Err(ErroDrs::de_status("DRS_FindProfileByName", st)),
            }
        }

        fn criar_perfil(&mut self, nome: &str) -> Result<usize, ErroDrs> {
            let mut info = NvdrsProfile::zerada();
            info.version = NVDRS_PROFILE_VER;
            info.profile_name = para_unicode(nome);
            let mut p: H = null_mut();
            // SAFETY: struct com a versão certa, ponteiro de saída válido.
            ok("DRS_CreateProfile", unsafe {
                (self.api.criar_perfil)(self.h, &mut *info, &mut p)
            })?;
            Ok(p as usize)
        }

        fn criar_app(&mut self, perfil: usize, app: &str) -> Result<(), ErroDrs> {
            let mut info = NvdrsApplication::zerada();
            info.version = NVDRS_APPLICATION_VER;
            info.app_name = para_unicode(app);
            // SAFETY: struct com a versão certa; `perfil` veio desta sessão.
            ok("DRS_CreateApplication", unsafe {
                (self.api.criar_app)(self.h, handle(perfil), &mut *info)
            })
        }

        fn nome_do_perfil(&mut self, perfil: usize) -> Result<String, ErroDrs> {
            let mut info = NvdrsProfile::zerada();
            info.version = NVDRS_PROFILE_VER;
            // SAFETY: struct com a versão certa; `perfil` veio desta sessão.
            ok("DRS_GetProfileInfo", unsafe {
                (self.api.info_perfil)(self.h, handle(perfil), &mut *info)
            })?;
            Ok(de_unicode(&info.profile_name))
        }

        fn ler_p2(&mut self, perfil: usize) -> Result<Option<LeituraP2>, ErroDrs> {
            let mut s = NvdrsSetting::zerada();
            s.version = NVDRS_SETTING_VER;
            let mut extra: u32 = 0;
            // SAFETY: struct com a versão certa; o último argumento do Ex é um
            // ponteiro para u32, como no Special K.
            let st = unsafe {
                match self.api.get {
                    Get::Ex(f) => f(
                        self.h,
                        handle(perfil),
                        P2_SETTING_ID,
                        &mut *s,
                        &mut extra as *mut u32 as usize,
                    ),
                    Get::Publica(f) => f(self.h, handle(perfil), P2_SETTING_ID, &mut *s),
                }
            };
            match st {
                status::OK => Ok(Some(LeituraP2 {
                    valor: s.current.valor,
                    no_proprio_perfil: s.setting_location == NVDRS_CURRENT_PROFILE_LOCATION,
                })),
                status::SETTING_NOT_FOUND => Ok(None),
                _ => Err(ErroDrs::de_status("DRS_GetSetting", st)),
            }
        }

        fn gravar_p2(&mut self, perfil: usize, valor: u32) -> Result<(), ErroDrs> {
            let mut s = NvdrsSetting::zerada();
            s.version = NVDRS_SETTING_VER;
            s.setting_id = P2_SETTING_ID;
            s.setting_type = NVDRS_DWORD_TYPE;
            s.current.valor = valor;
            // SAFETY: struct com a versão certa; os dois extras do Ex vão em
            // zero, como no NVIDIA Profile Inspector e no Special K.
            ok("DRS_SetSetting", unsafe {
                match self.api.set {
                    Set::Ex(f) => f(self.h, handle(perfil), &mut *s, 0, 0),
                    Set::Publica(f) => f(self.h, handle(perfil), &mut *s),
                }
            })
        }

        fn apagar_perfil(&mut self, perfil: usize) -> Result<(), ErroDrs> {
            // SAFETY: `perfil` veio desta sessão.
            ok("DRS_DeleteProfile", unsafe {
                (self.api.apagar_perfil)(self.h, handle(perfil))
            })
        }

        fn apagar_p2(&mut self, perfil: usize) -> Result<(), ErroDrs> {
            // SAFETY: `perfil` veio desta sessão.
            let st = unsafe { (self.api.apagar_setting)(self.h, handle(perfil), P2_SETTING_ID) };
            match st {
                status::OK | status::SETTING_NOT_FOUND => Ok(()),
                _ => Err(ErroDrs::de_status("DRS_DeleteProfileSetting", st)),
            }
        }

        fn salvar(&mut self) -> Result<(), ErroDrs> {
            // SAFETY: sessão válida.
            ok("DRS_SaveSettings", unsafe { (self.api.salvar)(self.h) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn struct_layouts_match_the_r615_header() {
        assert_eq!(size_of::<UnicodeString>(), 4096);
        assert_eq!(size_of::<ValorSetting>(), 4100);
        assert_eq!(offset_of!(ValorSetting, valor), 0);

        assert_eq!(size_of::<NvdrsSetting>(), 12320);
        assert_eq!(offset_of!(NvdrsSetting, setting_name), 4);
        assert_eq!(offset_of!(NvdrsSetting, setting_id), 4100);
        assert_eq!(offset_of!(NvdrsSetting, setting_type), 4104);
        assert_eq!(offset_of!(NvdrsSetting, setting_location), 4108);
        assert_eq!(offset_of!(NvdrsSetting, is_current_predefined), 4112);
        assert_eq!(offset_of!(NvdrsSetting, is_predefined_valid), 4116);
        assert_eq!(offset_of!(NvdrsSetting, predefined), 4120);
        assert_eq!(offset_of!(NvdrsSetting, current), 8220);

        assert_eq!(size_of::<NvdrsApplication>(), 20492);
        assert_eq!(offset_of!(NvdrsApplication, app_name), 8);
        assert_eq!(offset_of!(NvdrsApplication, user_friendly_name), 4104);
        assert_eq!(offset_of!(NvdrsApplication, launcher), 8200);
        assert_eq!(offset_of!(NvdrsApplication, file_in_folder), 12296);
        assert_eq!(offset_of!(NvdrsApplication, flags), 16392);
        assert_eq!(offset_of!(NvdrsApplication, command_line), 16396);

        assert_eq!(size_of::<NvdrsProfile>(), 4116);
        assert_eq!(offset_of!(NvdrsProfile, profile_name), 4);
        assert_eq!(offset_of!(NvdrsProfile, gpu_support), 4100);
        assert_eq!(offset_of!(NvdrsProfile, num_of_settings), 4112);
    }

    /// As versões que o driver 617.14 aceitou (e a de 12328 bytes que ele
    /// recusou com -9 é justamente a que um `u64` na union produziria).
    #[test]
    fn struct_versions_are_the_ones_the_driver_accepts() {
        assert_eq!(NVDRS_SETTING_VER, 0x0001_3020);
        assert_eq!(NVDRS_APPLICATION_VER, 0x0004_500C);
        assert_eq!(NVDRS_PROFILE_VER, 0x0001_1014);
        assert_ne!(NVDRS_SETTING_VER, versao(12328, 1));
    }

    #[test]
    fn zeroed_structs_are_all_zero() {
        let s = NvdrsSetting::zerada();
        assert_eq!(s.version, 0);
        assert_eq!(s.current.valor, 0);
        assert!(s.setting_name.iter().all(|&c| c == 0));
        let a = NvdrsApplication::zerada();
        assert!(a.command_line.iter().all(|&c| c == 0));
    }

    #[test]
    fn unicode_strings_round_trip_and_stay_terminated() {
        let buf = para_unicode("llama-server.exe");
        assert_eq!(buf[16], 0);
        assert_eq!(de_unicode(&buf), "llama-server.exe");

        let acentos = "Perfil do José — ünïcode 🚀";
        assert_eq!(de_unicode(&para_unicode(acentos)), acentos);

        let longo = "x".repeat(5000);
        let buf = para_unicode(&longo);
        assert_eq!(buf[UNICODE_MAX - 1], 0, "sempre sobra o zero do fim");
        assert_eq!(de_unicode(&buf).len(), UNICODE_MAX - 1);

        assert_eq!(de_unicode(&[0x41, 0x42]), "AB", "sem zero lê até o fim");
    }

    #[test]
    fn privilege_codes_mean_elevate_and_others_keep_their_code() {
        assert_eq!(ErroDrs::de_status("x", -175), ErroDrs::PrecisaAdmin);
        assert_eq!(ErroDrs::de_status("x", -137), ErroDrs::PrecisaAdmin);
        let e = ErroDrs::de_status("DRS_CreateProfile", -164);
        assert_eq!(e.status(), Some(-164));
        assert_eq!(e.tipo(), "driver");
        assert!(e.to_string().contains("NVAPI_PROFILE_NAME_IN_USE"));
        assert_eq!(nome_status(-166), "NVAPI_EXECUTABLE_NOT_FOUND");
        assert_eq!(nome_status(-12345), "NVAPI desconhecido");
    }

    #[test]
    fn helper_exit_codes_round_trip() {
        let casos = [
            ErroDrs::PrecisaAdmin,
            ErroDrs::NaoConfirmado,
            ErroDrs::Driver {
                funcao: "auxiliar".into(),
                status: -175 - 1,
            },
            ErroDrs::Driver {
                funcao: "auxiliar".into(),
                status: -1,
            },
        ];
        for e in casos {
            assert_eq!(ErroDrs::de_codigo_saida(e.codigo_saida()), Some(Err(e)));
        }
        assert_eq!(ErroDrs::de_codigo_saida(SAIDA_OK), Some(Ok(())));
        assert_eq!(
            ErroDrs::NaoSuportado("x".into()).codigo_saida(),
            SAIDA_NAO_SUPORTADO
        );
        assert!(matches!(
            ErroDrs::de_codigo_saida(SAIDA_NAO_SUPORTADO),
            Some(Err(ErroDrs::NaoSuportado(_)))
        ));
        let fora = ErroDrs::Driver {
            funcao: "x".into(),
            status: -5000,
        };
        assert_eq!(fora.codigo_saida(), SAIDA_DRIVER);
        assert_eq!(ErroDrs::de_codigo_saida(1223), None);
        assert_eq!(ErroDrs::de_codigo_saida(SAIDA_ARGS), None);
    }

    // ------------------------------------------------- driver de mentira --

    #[derive(Debug, Clone, PartialEq)]
    struct PerfilFake {
        nome: String,
        apps: Vec<String>,
        /// Settings do perfil: (id, valor). Outros ids existem para provar que
        /// ninguém mexe neles.
        settings: Vec<(u32, u32)>,
    }

    #[derive(Debug, Clone, PartialEq, Default)]
    struct Mundo {
        perfis: Vec<Option<PerfilFake>>,
        /// O P2 do perfil global, quando alguém o definiu lá.
        global_p2: Option<u32>,
    }

    impl Mundo {
        fn com(mut self, nome: &str, apps: &[&str], settings: &[(u32, u32)]) -> Self {
            self.perfis.push(Some(PerfilFake {
                nome: nome.into(),
                apps: apps.iter().map(|a| a.to_string()).collect(),
                settings: settings.to_vec(),
            }));
            self
        }
        fn perfil(&self, nome: &str) -> Option<&PerfilFake> {
            self.perfis.iter().flatten().find(|p| p.nome == nome)
        }
    }

    /// Uma sessão: trabalha numa cópia e só escreve no "disco" ao salvar.
    struct Fake<'a> {
        disco: &'a mut Mundo,
        sessao: Mundo,
        falha_ao_salvar: Option<i32>,
        /// Simula a corrida em que o perfil some da busca mas o nome está em uso.
        perfil_invisivel_na_busca: bool,
        /// Simula o -167 depois de uma busca que não achou o exe.
        app_invisivel_uma_vez: bool,
    }

    impl<'a> Fake<'a> {
        fn new(disco: &'a mut Mundo) -> Self {
            let sessao = disco.clone();
            Fake {
                disco,
                sessao,
                falha_ao_salvar: None,
                perfil_invisivel_na_busca: false,
                app_invisivel_uma_vez: false,
            }
        }
        fn p(&mut self, i: usize) -> &mut PerfilFake {
            self.sessao.perfis[i].as_mut().expect("perfil apagado")
        }
    }

    impl SessaoDrs for Fake<'_> {
        type Perfil = usize;
        fn achar_app(&mut self, app: &str) -> Result<Option<usize>, ErroDrs> {
            if self.app_invisivel_uma_vez {
                self.app_invisivel_uma_vez = false;
                return Ok(None);
            }
            Ok(self.sessao.perfis.iter().position(|p| {
                p.as_ref()
                    .is_some_and(|p| p.apps.iter().any(|a| a.eq_ignore_ascii_case(app)))
            }))
        }
        fn achar_perfil(&mut self, nome: &str) -> Result<Option<usize>, ErroDrs> {
            if self.perfil_invisivel_na_busca {
                self.perfil_invisivel_na_busca = false;
                return Ok(None);
            }
            Ok(self.sessao.perfis.iter().position(|p| {
                p.as_ref()
                    .is_some_and(|p| p.nome.eq_ignore_ascii_case(nome))
            }))
        }
        fn criar_perfil(&mut self, nome: &str) -> Result<usize, ErroDrs> {
            if self.sessao.perfil(nome).is_some() {
                return Err(ErroDrs::de_status(
                    "DRS_CreateProfile",
                    status::PROFILE_NAME_IN_USE,
                ));
            }
            self.sessao.perfis.push(Some(PerfilFake {
                nome: nome.into(),
                apps: Vec::new(),
                settings: Vec::new(),
            }));
            Ok(self.sessao.perfis.len() - 1)
        }
        fn criar_app(&mut self, perfil: usize, app: &str) -> Result<(), ErroDrs> {
            let ja = self
                .sessao
                .perfis
                .iter()
                .flatten()
                .any(|p| p.apps.iter().any(|a| a == app));
            if ja {
                return Err(ErroDrs::de_status(
                    "DRS_CreateApplication",
                    status::EXECUTABLE_ALREADY_IN_USE,
                ));
            }
            self.p(perfil).apps.push(app.into());
            Ok(())
        }
        fn nome_do_perfil(&mut self, perfil: usize) -> Result<String, ErroDrs> {
            Ok(self.p(perfil).nome.clone())
        }
        fn ler_p2(&mut self, perfil: usize) -> Result<Option<LeituraP2>, ErroDrs> {
            let proprio = self
                .p(perfil)
                .settings
                .iter()
                .find(|(id, _)| *id == P2_SETTING_ID)
                .map(|&(_, valor)| LeituraP2 {
                    valor,
                    no_proprio_perfil: true,
                });
            Ok(proprio.or(self.sessao.global_p2.map(|valor| LeituraP2 {
                valor,
                no_proprio_perfil: false,
            })))
        }
        fn gravar_p2(&mut self, perfil: usize, valor: u32) -> Result<(), ErroDrs> {
            let s = &mut self.p(perfil).settings;
            s.retain(|(id, _)| *id != P2_SETTING_ID);
            s.push((P2_SETTING_ID, valor));
            Ok(())
        }
        fn apagar_perfil(&mut self, perfil: usize) -> Result<(), ErroDrs> {
            self.sessao.perfis[perfil] = None;
            Ok(())
        }
        fn apagar_p2(&mut self, perfil: usize) -> Result<(), ErroDrs> {
            self.p(perfil)
                .settings
                .retain(|(id, _)| *id != P2_SETTING_ID);
            Ok(())
        }
        fn salvar(&mut self) -> Result<(), ErroDrs> {
            if let Some(st) = self.falha_ao_salvar {
                return Err(ErroDrs::de_status("DRS_SaveSettings", st));
            }
            *self.disco = self.sessao.clone();
            Ok(())
        }
    }

    fn estado_de(m: &mut Mundo) -> EstadoP2 {
        ler_estado(&mut Fake::new(m)).unwrap()
    }

    const OUTRO: (u32, u32) = (0x1234_5678, 7);

    #[test]
    fn clean_driver_reports_the_default_without_writing() {
        let mut m = Mundo::default().com("Base Profile", &[], &[]);
        let antes = m.clone();
        let e = estado_de(&mut m);
        assert!(e.suportado && !e.p2_desligado && !e.perfil_proprio);
        assert_eq!(e.apps.len(), 2);
        assert!(e.apps.iter().all(|a| a.perfil.is_none() && a.p2.is_none()));
        assert_eq!(m, antes, "ler não grava");
        assert!(!driver_perdeu(&e, false));
        assert!(driver_perdeu(&e, true), "ligado na tela, ausente no driver");
    }

    #[test]
    fn turning_off_creates_our_profile_with_both_apps() {
        let mut m = Mundo::default().com("Base Profile", &[], &[]);
        let alheios = desligar_p2(&mut Fake::new(&mut m)).unwrap();
        assert!(alheios.is_empty());

        let nosso = m.perfil(NOME_PERFIL).unwrap();
        assert_eq!(nosso.apps, APPS.to_vec());
        assert_eq!(nosso.settings, vec![(P2_SETTING_ID, 0)]);
        assert_eq!(
            m.perfil("Base Profile").unwrap().settings,
            vec![],
            "nunca o base"
        );

        let e = estado_de(&mut m);
        assert!(e.p2_desligado && e.perfil_proprio);
        assert!(confirmar(true, &e).is_ok());
        assert!(
            e.apps
                .iter()
                .all(|a| a.perfil_proprio && a.definido_no_perfil)
        );
        assert!(!driver_perdeu(&e, true));

        // De novo: nada duplica.
        desligar_p2(&mut Fake::new(&mut m)).unwrap();
        assert_eq!(m.perfil(NOME_PERFIL).unwrap().apps.len(), 2);
        assert_eq!(m.perfis.iter().flatten().count(), 2);
    }

    #[test]
    fn restoring_our_own_profile_deletes_it_whole() {
        let mut m = Mundo::default().com("Base Profile", &[], &[OUTRO]);
        let original = m.clone();
        desligar_p2(&mut Fake::new(&mut m)).unwrap();
        let mudou = restaurar_p2(&mut Fake::new(&mut m), &[]).unwrap();
        assert!(mudou);
        assert_eq!(
            m.perfis.iter().flatten().cloned().collect::<Vec<_>>(),
            original
                .perfis
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
        );
        let e = estado_de(&mut m);
        assert!(confirmar(false, &e).is_ok());
        assert!(!e.p2_desligado);

        // Nada a desfazer: não salva nada.
        let mut s = Fake::new(&mut m);
        s.falha_ao_salvar = Some(status::ACCESS_DENIED);
        assert_eq!(restaurar_p2(&mut s, &[]), Ok(false));
    }

    #[test]
    fn an_app_in_someone_elses_profile_gets_only_our_setting_there_and_back() {
        let mut m = Mundo::default().com("Base Profile", &[], &[]).com(
            "Meu llama",
            &["llama-server.exe"],
            &[OUTRO],
        );
        let antes = estado_de(&mut m);
        let previsto = alheios_gravados_por(&antes);

        let alheios = desligar_p2(&mut Fake::new(&mut m)).unwrap();
        assert_eq!(alheios, vec!["Meu llama".to_string()]);
        assert_eq!(previsto, alheios, "o app prevê o mesmo que o auxiliar faz");

        let dele = m.perfil("Meu llama").unwrap();
        assert_eq!(
            dele.apps,
            vec!["llama-server.exe".to_string()],
            "o exe fica onde está"
        );
        assert_eq!(dele.settings, vec![OUTRO, (P2_SETTING_ID, 0)]);
        assert_eq!(
            m.perfil(NOME_PERFIL).unwrap().apps,
            vec!["llama-bench.exe".to_string()]
        );
        assert!(estado_de(&mut m).p2_desligado);

        // O plano de desfazer: o setting lá e o nosso perfil — nada mais.
        let mut s = Fake::new(&mut m);
        let plano = planejar_restauracao(&mut s, &alheios).unwrap();
        assert_eq!(
            plano,
            vec![
                AcaoRestaurar::ApagarSetting(1),
                AcaoRestaurar::ApagarPerfil(2)
            ]
        );
        drop(s);

        restaurar_p2(&mut Fake::new(&mut m), &alheios).unwrap();
        assert_eq!(m.perfil("Meu llama").unwrap().settings, vec![OUTRO]);
        assert!(m.perfil(NOME_PERFIL).is_none());
    }

    #[test]
    fn without_the_memory_restore_never_touches_someone_elses_profile() {
        let mut m = Mundo::default().com("Meu llama", &["llama-server.exe"], &[]);
        desligar_p2(&mut Fake::new(&mut m)).unwrap();
        restaurar_p2(&mut Fake::new(&mut m), &[]).unwrap();
        assert_eq!(
            m.perfil("Meu llama").unwrap().settings,
            vec![(P2_SETTING_ID, 0)],
            "sem saber que fomos nós, o 0 fica"
        );
        assert!(m.perfil(NOME_PERFIL).is_none());
    }

    #[test]
    fn a_zero_that_was_already_there_is_not_ours_to_undo() {
        let mut m = Mundo::default().com(
            "Meu llama",
            &["llama-server.exe", "llama-bench.exe"],
            &[(P2_SETTING_ID, 0)],
        );
        let antes = estado_de(&mut m);
        assert!(antes.p2_desligado);
        assert!(alheios_gravados_por(&antes).is_empty());
        let alheios = desligar_p2(&mut Fake::new(&mut m)).unwrap();
        assert!(alheios.is_empty());
        // A lembrança que o app guarda é a lista devolvida: vazia.
        restaurar_p2(&mut Fake::new(&mut m), &alheios).unwrap();
        assert_eq!(
            m.perfil("Meu llama").unwrap().settings,
            vec![(P2_SETTING_ID, 0)]
        );
    }

    #[test]
    fn a_global_zero_is_inherited_not_owned() {
        let mut m = Mundo {
            global_p2: Some(0),
            ..Default::default()
        }
        .com("Meu llama", &["llama-server.exe"], &[]);
        let antes = estado_de(&mut m);
        let server = &antes.apps[0];
        assert_eq!((server.p2, server.definido_no_perfil), (Some(0), false));
        assert_eq!(alheios_gravados_por(&antes), vec!["Meu llama".to_string()]);
    }

    #[test]
    fn profile_name_in_use_reuses_the_existing_profile() {
        let mut m = Mundo::default().com(NOME_PERFIL, &[], &[]);
        let mut s = Fake::new(&mut m);
        s.perfil_invisivel_na_busca = true;
        desligar_p2(&mut s).unwrap();
        assert_eq!(m.perfis.iter().flatten().count(), 1);
        assert_eq!(m.perfil(NOME_PERFIL).unwrap().apps.len(), 2);
    }

    #[test]
    fn executable_already_in_use_writes_where_it_lives() {
        let mut m = Mundo::default().com("Meu llama", &["llama-server.exe"], &[]);
        let mut s = Fake::new(&mut m);
        s.app_invisivel_uma_vez = true;
        let alheios = desligar_p2(&mut s).unwrap();
        assert_eq!(alheios, vec!["Meu llama".to_string()]);
        assert_eq!(
            m.perfil("Meu llama").unwrap().settings,
            vec![(P2_SETTING_ID, 0)]
        );
    }

    #[test]
    fn a_refused_save_changes_nothing_and_asks_for_admin() {
        let mut m = Mundo::default().com("Base Profile", &[], &[]);
        let original = m.clone();
        let mut s = Fake::new(&mut m);
        s.falha_ao_salvar = Some(status::ACCESS_DENIED);
        assert_eq!(desligar_p2(&mut s), Err(ErroDrs::PrecisaAdmin));
        drop(s);
        assert_eq!(m, original);
        let e = estado_de(&mut m);
        assert_eq!(confirmar(true, &e), Err(ErroDrs::NaoConfirmado));
    }

    #[test]
    fn unsupported_and_error_states_serialize_for_the_screen() {
        let v = serde_json::to_value(EstadoP2::nao_suportado()).unwrap();
        assert_eq!(v["suportado"], false);
        assert_eq!(v["p2Desligado"], false);
        assert_eq!(v["perfilProprio"], false);
        assert_eq!(v["erro"], serde_json::Value::Null);
        let e = EstadoP2::com_erro(&ErroDrs::de_status("DRS_LoadSettings", -1));
        assert!(e.suportado);
        assert!(!driver_perdeu(&e, true), "erro de leitura não é perda");
        let app = AppP2 {
            nome: "llama-server.exe".into(),
            perfil: None,
            perfil_proprio: false,
            p2: None,
            definido_no_perfil: false,
        };
        let v = serde_json::to_value(app).unwrap();
        assert!(v.get("perfilProprio").is_some() && v.get("definidoNoPerfil").is_some());
    }

    /// SÓ LEITURA contra o driver desta máquina: CreateSession, LoadSettings,
    /// Find*, GetProfileInfo, GetSetting e DestroySession. Nunca grava.
    /// `cargo test -p lr_hw drs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_the_real_driver_without_writing() {
        let e = estado();
        println!("{}", serde_json::to_string_pretty(&e).unwrap());
        if e.suportado {
            assert!(e.erro.is_none(), "{:?}", e.erro);
            assert_eq!(e.apps.len(), APPS.len());
        }
    }

    /// SÓ LEITURA: o perfil que a própria NVIDIA mantém para o Discord tem
    /// este setting em 0 (é a correção do caso "Discord derruba o clock da
    /// VRAM"). Ler de volta prova que os IDs, a versão da struct e os offsets
    /// do valor estão certos contra o driver de verdade, sem gravar nada.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn reads_nvidias_own_discord_profile() {
        let r = nvapi::com_sessao(|s| {
            let Some(p) = s.achar_app("discord.exe")? else {
                return Ok(None);
            };
            Ok(Some((s.nome_do_perfil(p)?, s.ler_p2(p)?)))
        });
        match r {
            Err(ErroDrs::NaoSuportado(m)) => println!("sem NVAPI: {m}"),
            Ok(None) => println!("este driver não tem perfil para o Discord"),
            Ok(Some((nome, leitura))) => {
                println!("{nome}: {leitura:?}");
                assert_eq!(
                    leitura,
                    Some(LeituraP2 {
                        valor: P2_DESLIGADO,
                        no_proprio_perfil: true
                    })
                );
            }
            Err(e) => panic!("{e}"),
        }
    }
}
