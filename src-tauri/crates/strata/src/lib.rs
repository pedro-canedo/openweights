//! O Strata (<https://github.com/Niko1221/Strata>, MIT) dentro do OpenWeights.
//!
//! O Strata roda MoEs grandes (Qwen3.8-Flash-Next, Qwen4-35B-A3B, Inkling 2,
//! Hy4-Flash…) repartindo o modelo entre GPU, RAM e SSD. Ele não é um build
//! do llama-server: tem o próprio servidor (Python), os próprios pacotes de
//! modelo e o próprio motor por placa. Por isso entra como um serviço
//! supervisionado, no molde do 9router, e não como mais uma variante do
//! `EngineSource`.
//!
//! O que o app usa do Strata é o que o app desktop do próprio Strata usa:
//!
//! - o pacote **Control** (Python embutido, o CLI `strata.py`, o servidor e
//!   `tools/strata_mcp.py`), baixado do feed assinado ([`feed`]);
//! - `strata update --output jsonl`, a única etapa que baixa motor e Control
//!   novos ([`control`]);
//! - o `strata_mcp.py` por stdio para catálogo, plano, instalação de modelo,
//!   progresso e remoção ([`mcp`]);
//! - `strata serve` em primeiro plano, filho de um Job Object ([`servir`]).
//!
//! Tudo roda com um ambiente isolado ([`ambiente`]): nada do Strata vai parar
//! em `%APPDATA%\Strata`, `%LOCALAPPDATA%\Strata` ou `~/.config/strata`.

pub mod ambiente;
pub mod control;
pub mod esparso;
pub mod feed;
pub mod layout;
pub mod mcp;
pub mod modelos;
pub mod servir;

pub use layout::Layout;
