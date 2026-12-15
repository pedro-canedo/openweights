//! O contrato com o Strata DE VERDADE, na versão mais nova publicada.
//!
//! O app segue sempre a versão mais nova do Strata, que solta release a cada
//! poucos dias. As fixtures dos outros testes congelam o formato de um dia;
//! este teste confere que ele continua o mesmo: baixa o feed assinado e o
//! Control desta plataforma, sobe `strata serve --engine mock` (sem GPU nem
//! modelo) e fala com ele do jeito que o app fala.
//!
//! Precisa de rede e baixa ~100 MB, por isso fica fora do `cargo test`:
//! `cargo test -p lr_strata --test contrato -- --ignored`. O workflow
//! semanal `strata-contrato.yml` roda isto e abre uma issue quando quebra.

use std::time::{Duration, Instant};

use lr_strata::Layout;
use lr_strata::ambiente::{self, Modo};
use lr_strata::control;
use lr_strata::mcp::Strata;
use lr_strata::servir::{Ciclo, ciclo_de};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};

const CHAVE: &str = "ow-strata-contrato";

/// O corpo que o chat do app manda (`buildChatBody` em `src/lib/llama.ts`),
/// com todos os campos opcionais ligados: o Strata não pode recusar nenhum.
fn corpo_do_chat(modelo: &str) -> Value {
    json!({
        "model": modelo,
        "messages": [
            {"role": "system", "content": "Você é útil."},
            {"role": "user", "content": "oi"}
        ],
        "stream": true,
        "stream_options": {"include_usage": true},
        "temperature": 0.7, "top_p": 0.95, "top_k": 40,
        "max_tokens": 32, "min_p": 0.05, "repeat_penalty": 1.1,
        "presence_penalty": 0, "frequency_penalty": 0, "seed": 1,
        "stop": ["</s>"],
        "reasoning_effort": "high",
        "chat_template_kwargs": {"enable_thinking": true}
    })
}

#[tokio::test]
#[ignore = "rede: baixa o Strata mais novo"]
async fn o_strata_mais_novo_fala_como_o_app_espera() {
    let tmp = tempfile::tempdir().unwrap();
    let layout = Layout::new(&tmp.path().join("dados"), &tmp.path().join("modelos"));
    ambiente::criar_pastas(&layout).unwrap();

    // 1. Feed assinado + pacote conferido (sha256, tamanho, smoke test).
    let control = control::instalar(&layout, &|_| {})
        .await
        .expect("instalar o Control do feed");
    println!("Control {} em {}", control.versao, control.dir.display());

    // 2. O MCP: status e catálogo têm de continuar legíveis.
    let api = Strata {
        layout: &layout,
        control: &control,
        porta_do_modelo: 18555,
    };
    let status = api.status().await.expect("strata_status");
    assert!(!status.summary.is_empty(), "status sem resumo");
    let catalogo = api.catalogo().await.expect("strata_models");
    println!("catálogo: {} famílias", catalogo.families.len());

    // 3. `strata serve --engine mock` com o run config mínimo que ele aceita.
    let cfg = tmp.path().join("contrato.json");
    std::fs::write(
        &cfg,
        json!({
            "model_name": "contrato",
            "port": 0,
            "args": [],
            "exe": "component:strata-inkling",
            "tokenizer": "nao-existe.json"
        })
        .to_string(),
    )
    .unwrap();
    let porta = lr_proc::free_port(18641);
    let pronto = tmp.path().join("pronto.json");
    let mut cmd = control.comando(
        &layout,
        &Modo::Servir {
            chave: CHAVE.into(),
        },
    );
    cmd.arg("serve")
        .arg("--config")
        .arg(&cfg)
        .args(["--engine", "mock", "--host", "127.0.0.1", "--port"])
        .arg(porta.to_string())
        .args(["--output", "jsonl", "--ready-file"])
        .arg(&pronto)
        .args(["--shutdown-timeout", "5"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .kill_on_drop(true);
    let mut filho = cmd.spawn().expect("subir o strata serve");

    // Os eventos JSONL do ciclo de vida: o app lê `starting`/`ready`/`failed`.
    let mut linhas = BufReader::new(filho.stdout.take().unwrap()).lines();
    let prazo = Instant::now() + Duration::from_secs(90);
    let mut viu_inicio = false;
    loop {
        assert!(Instant::now() < prazo, "o serve não ficou pronto em 90 s");
        let linha = tokio::time::timeout(Duration::from_secs(90), linhas.next_line())
            .await
            .expect("sem eventos do serve")
            .unwrap()
            .expect("o serve fechou a saída antes de ficar pronto");
        let Ok(v) = serde_json::from_str::<Value>(&linha) else {
            continue;
        };
        match ciclo_de(&v) {
            Some(Ciclo::Iniciando) => viu_inicio = true,
            Some(Ciclo::Pronto) => break,
            Some(outro) => panic!("o serve não subiu: {outro:?} — {linha}"),
            None => {}
        }
    }
    assert!(viu_inicio, "faltou o evento `starting`");

    let base = format!("http://127.0.0.1:{porta}");
    let http = reqwest::Client::new();

    // /health sem chave, com `loaded` (é o que o app consulta).
    let health: Value = http
        .get(format!("{base}/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["loaded"], true, "/health: {health}");

    // /v1 sem chave é recusado: a chave é o que protege a porta.
    let sem_chave = http
        .post(format!("{base}/v1/chat/completions"))
        .json(&corpo_do_chat("contrato"))
        .send()
        .await
        .unwrap();
    assert_eq!(sem_chave.status(), 401);

    // O chat do app: SSE com `data:` de chunks OpenAI e `[DONE]` no fim.
    let r = http
        .post(format!("{base}/v1/chat/completions"))
        .bearer_auth(CHAVE)
        .json(&corpo_do_chat("contrato"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "o corpo do app foi recusado");
    let texto = r.text().await.unwrap();
    let dados: Vec<&str> = texto
        .lines()
        .filter_map(|l| l.trim().strip_prefix("data:").map(str::trim))
        .collect();
    assert_eq!(
        dados.last(),
        Some(&"[DONE]"),
        "o stream não terminou em [DONE]"
    );
    let mut com_delta = 0;
    for d in &dados[..dados.len() - 1] {
        let v: Value =
            serde_json::from_str(d).unwrap_or_else(|e| panic!("chunk ilegível ({e}): {d}"));
        if v["choices"][0]["delta"].is_object() {
            com_delta += 1;
        }
    }
    assert!(com_delta > 0, "nenhum chunk com `choices[0].delta`");

    // A API da Anthropic (o harness do Claude Code e o OwCLI usam).
    let m: Value = http
        .post(format!("{base}/v1/messages"))
        .header("x-api-key", CHAVE)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({"model": "contrato", "max_tokens": 16, "messages": [{"role": "user", "content": "oi"}]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(m["type"], "message", "/v1/messages: {m}");
    assert!(m["content"].is_array(), "/v1/messages sem content: {m}");

    filho.kill().await.ok();
}
