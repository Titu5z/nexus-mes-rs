use crate::audit::record_audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::services::analytics_service;
use crate::state::AppState;
use chrono::{DateTime, Utc};
use nexus_core::models::{
    AiChatRequest, AiChatResponse, AiConfigDto, AiPatchProposalDto, ClientUpdateManifestDto,
    WsEvent,
};
use nexus_core::permissions::{PERM_ADMIN_FULL_SYSTEM, PERM_STATS_VIEW_PLANT};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

async fn read_str_setting(state: &AppState, key: &str, def: &str) -> String {
    sqlx::query_scalar::<_, String>("SELECT value FROM system_settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| def.to_string())
}

async fn write_str_setting(state: &AppState, key: &str, val: &str) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO system_settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(val)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub async fn get_ai_config(state: &AppState, reveal_secret: bool) -> AppResult<AiConfigDto> {
    let enabled = read_str_setting(state, "ai_enabled", "false").await == "true";
    let provider = read_str_setting(state, "ai_provider", "LOCAL_GGUF").await;
    let gguf_path = read_str_setting(state, "ai_gguf_path", "").await;
    let llama_cli_path = read_str_setting(state, "ai_llama_cli_path", "llama-cli.exe").await;
    let local_url = read_str_setting(state, "ai_local_url", "http://127.0.0.1:8081").await;
    let raw_or_key = read_str_setting(state, "ai_openrouter_api_key_enc", "").await;
    let openrouter_api_key = if reveal_secret && !raw_or_key.trim().is_empty() {
        state.vault.decrypt(&raw_or_key).unwrap_or(raw_or_key)
    } else {
        String::new()
    };
    let openrouter_model = read_str_setting(
        state,
        "ai_openrouter_model",
        "qwen/qwen-2.5-coder-32b-instruct",
    )
    .await;
    let allow_shift_lead = read_str_setting(state, "ai_allow_shift_lead", "true").await != "false";
    let allow_dev_code_mode =
        read_str_setting(state, "ai_allow_dev_code_mode", "true").await != "false";
    let source_workspace_dir = read_str_setting(state, "source_workspace_dir", ".").await;

    Ok(AiConfigDto {
        enabled,
        provider,
        gguf_path,
        llama_cli_path,
        local_url,
        openrouter_api_key,
        openrouter_model,
        allow_shift_lead,
        allow_dev_code_mode,
        source_workspace_dir,
    })
}

pub async fn save_ai_config(
    state: &AppState,
    user: &AuthUser,
    cfg: AiConfigDto,
) -> AppResult<()> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let key_enc = if cfg.openrouter_api_key.trim().is_empty() {
        String::new()
    } else {
        state
            .vault
            .encrypt(cfg.openrouter_api_key.trim())
            .map_err(AppError::Internal)?
    };
    for (k, v) in [
        ("ai_enabled", if cfg.enabled { "true" } else { "false" }.to_string()),
        ("ai_provider", cfg.provider.clone()),
        ("ai_gguf_path", cfg.gguf_path.trim().to_string()),
        ("ai_llama_cli_path", cfg.llama_cli_path.trim().to_string()),
        ("ai_local_url", cfg.local_url.trim().to_string()),
        ("ai_openrouter_api_key_enc", key_enc),
        ("ai_openrouter_model", cfg.openrouter_model.trim().to_string()),
        (
            "ai_allow_shift_lead",
            if cfg.allow_shift_lead { "true" } else { "false" }.to_string(),
        ),
        (
            "ai_allow_dev_code_mode",
            if cfg.allow_dev_code_mode {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "source_workspace_dir",
            cfg.source_workspace_dir.trim().to_string(),
        ),
    ] {
        write_str_setting(state, k, &v).await?;
    }

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "AI_CONFIG_UPDATED",
        "system_settings",
        "ai_config",
        None,
        Some(format!(
            r#"{{"enabled":{},"provider":"{}","gguf_set":{},"allow_shift_lead":{}}}"#,
            cfg.enabled,
            cfg.provider,
            !cfg.gguf_path.trim().is_empty(),
            cfg.allow_shift_lead
        )),
    )
    .await?;
    Ok(())
}

async fn build_live_context_summary(state: &AppState, plant_scope: Option<&str>) -> AppResult<String> {
    let sup = analytics_service::get_plant_supervision(state, plant_scope).await?;
    let ws_live = analytics_service::get_workstations_live_status(state).await?;
    let ws_filtered: Vec<_> = ws_live
        .into_iter()
        .filter(|w| plant_scope.map(|p| w.plant_code == p).unwrap_or(true))
        .collect();

    let open_tickets: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM tickets WHERE status NOT IN ('RESOLVED', 'CLOSED')",
    )
    .fetch_one(&state.db)
    .await?;

    let mut ctx = String::new();
    ctx.push_str(&format!(
        "Hatókör: {} | Időpont: {}\n",
        sup.plant_code.as_deref().unwrap_or("TELJES GYÁR (Minden üzem)"),
        Utc::now().to_rfc3339()
    ));
    ctx.push_str(&format!(
        "Összesített dolgozók: {} fő (OLM bent: {} fő), Aktív folyamatban lévő munkák: {} db, Legutóbbi lejelentések: {} db, Nyitott hibaticketek: {} db.\n",
        sup.workers.len(),
        sup.workers.iter().filter(|w| w.olm_clocked_in).count(),
        sup.active_jobs.len(),
        sup.reported_jobs.len(),
        open_tickets
    ));

    ctx.push_str("\n--- GÉPCSOPORTOK ÉLŐ ÁLLAPOTA ---\n");
    for w in &ws_filtered {
        ctx.push_str(&format!(
            "- {} ({}) [{} | {}]: állapot={}, aktív dolgozók={:?}, futó GYR={:?}, napi OEE={:.1}%, nyitott ticket={}\n",
            w.workstation_code,
            w.workstation_name,
            w.plant_code,
            w.hall_code.as_deref().unwrap_or("-"),
            w.state,
            w.active_operators,
            w.active_gyr,
            w.daily_oee,
            w.open_tickets_count
        ));
    }

    ctx.push_str("\n--- DOLGOZÓK ÉLŐ ÁLLAPOTA ---\n");
    for wk in sup.workers.iter().take(40) {
        ctx.push_str(&format!(
            "- {} ({}): OLM={}, gép={}, aktív munkák={:?}, jó={:.0}, selejt={:.0}, produktív={}mp, állás={}mp\n",
            wk.code,
            wk.full_name,
            if wk.olm_clocked_in { "Bent" } else { "Kint" },
            wk.current_workstation.as_deref().unwrap_or("-"),
            wk.active_jobs_summary,
            wk.good_qty,
            wk.scrap_qty,
            wk.productive_sec,
            wk.downtime_sec
        ));
    }
    Ok(ctx)
}

async fn invoke_local_llm(cfg: &AiConfigDto, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Try local OpenAI-compatible server (llama-server.exe / LM Studio / Ollama) if local_url is set
    let local_base = cfg.local_url.trim().trim_end_matches('/');
    if !local_base.is_empty() {
        let url = format!("{local_base}/v1/chat/completions");
        let payload = json!({
            "model": if cfg.gguf_path.trim().is_empty() { "local-model" } else { cfg.gguf_path.trim() },
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "temperature": 0.2
        });
        if let Ok(resp) = client
            .post(&url)
            .header("Content-Type", "application/json")
            .body(payload.to_string())
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(txt) = v["choices"][0]["message"]["content"].as_str() {
                        return Ok(txt.to_string());
                    }
                }
            }
        }
    }

    // 2. Fallback: run llama-cli.exe directly against the browsed .gguf file
    let gguf = cfg.gguf_path.trim();
    if !gguf.is_empty() && Path::new(gguf).exists() {
        let cli = if cfg.llama_cli_path.trim().is_empty() {
            "llama-cli.exe"
        } else {
            cfg.llama_cli_path.trim()
        };
        let combined = format!("{system_prompt}\n\nFelhasználói kérés:\n{user_prompt}\n\nVálasz (magyarul):");
        let output = Command::new(cli)
            .args([
                "-m",
                gguf,
                "-p",
                &combined,
                "-n",
                "384",
                "--no-display-prompt",
            ])
            .output();
        match output {
            Ok(o) if o.status.success() => {
                let txt = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !txt.is_empty() {
                    return Ok(txt);
                }
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).to_string();
                return Err(format!("llama-cli hiba ({}): {}", o.status, err));
            }
            Err(e) => {
                return Err(format!(
                    "GGUF fájl megtalálva ({gguf}), de sem futó lokális LLM szerver ({local_base}), sem '{cli}' nem indítható: {e}"
                ));
            }
        }
    }

    Err(format!(
        "Helyi LLM motor nem érhető el (GGUF: '{}', URL: '{}').",
        cfg.gguf_path, cfg.local_url
    ))
}

async fn invoke_openrouter(cfg: &AiConfigDto, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    if cfg.openrouter_api_key.trim().is_empty() {
        return Err("Nincs megadva OpenRouter API kulcs az Admin AI beállításokban!".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let payload = json!({
        "model": cfg.openrouter_model.trim(),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ],
        "temperature": 0.2
    });
    let resp = client
        .post("https://openrouter.ai/api/v1/chat/completions")
        .header("Content-Type", "application/json")
        .header(
            "Authorization",
            format!("Bearer {}", cfg.openrouter_api_key.trim()),
        )
        .header("X-Title", "MES Industrial System")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("OpenRouter hálózati hiba: {e}"))?;

    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("OpenRouter HTTP {st}: {body}"));
    }
    let v: Value = resp
        .json()
        .await
        .map_err(|e| format!("OpenRouter JSON hiba: {e}"))?;
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "OpenRouter üres választ adott.".into())
}

pub async fn chat_with_ai(
    state: &AppState,
    user: &AuthUser,
    req: AiChatRequest,
) -> AppResult<AiChatResponse> {
    let cfg = get_ai_config(state, true).await?;
    if !cfg.enabled {
        return Err(AppError::Forbidden(
            "Az AI modul jelenleg ki van kapcsolva (Admin -> AI Asszisztens fülön kapcsolható be)."
                .into(),
        ));
    }

    let is_admin = user.has_perm(PERM_ADMIN_FULL_SYSTEM);
    let is_lead = user.role_code == "SHIFT_LEAD" && user.has_perm(PERM_STATS_VIEW_PLANT);
    if !is_admin && !(is_lead && cfg.allow_shift_lead) {
        return Err(AppError::Forbidden(
            "Nincs jogosultságod az AI konzol használatához.".into(),
        ));
    }

    let is_dev_mode = req.mode.eq_ignore_ascii_case("DEV_PATCH");
    if is_dev_mode {
        if !is_admin || !cfg.allow_dev_code_mode {
            return Err(AppError::Forbidden(
                "A kódmódosító (Dev-AI) mód csak Adminnak engedélyezett, ha be van kapcsolva."
                    .into(),
            ));
        }
    }

    let plant_scope: Option<String> = if !is_admin && user.role_code == "SHIFT_LEAD" {
        sqlx::query_scalar("SELECT default_plant_code FROM operators WHERE id = ?")
            .bind(user.operator_id)
            .fetch_optional(&state.db)
            .await?
            .flatten()
            .filter(|s: &String| !s.trim().is_empty())
    } else {
        None
    };

    let live_ctx = build_live_context_summary(state, plant_scope.as_deref()).await?;

    let mut sys_prompt = format!(
        "Te a MES gyártásirányítási rendszer szerveroldali AI asszisztense vagy. \
         Magyarul válaszolj tömören, adatalapon.\n\nÉLŐ ÜZEMI ADATOK:\n{live_ctx}"
    );
    if is_dev_mode {
        sys_prompt.push_str(
            "\n\nDEV-MÓD UTASÍTÁS: Ha forráskód-módosítást kérnek, készíts pontos javaslatot/diffet. \
             A módosítás csak tesztelés és Admin jóváhagyás után kerül ki a kliensekre.",
        );
        if let Some(ref tf) = req.target_file {
            let p = Path::new(&cfg.source_workspace_dir).join(tf);
            if let Ok(src) = fs::read_to_string(&p) {
                let preview: String = src.chars().take(6000).collect();
                sys_prompt.push_str(&format!("\n\nCÉLFÁJL ({tf}) RÉSZLETE:\n{preview}"));
            }
        }
    }

    let (provider_used, reply) = if cfg.provider.eq_ignore_ascii_case("OPENROUTER") {
        match invoke_openrouter(&cfg, &sys_prompt, &req.prompt).await {
            Ok(ans) => (format!("OPENROUTER ({})", cfg.openrouter_model), ans),
            Err(e) => ("OPENROUTER (HIBA)".into(), format!("⚠ {e}")),
        }
    } else {
        match invoke_local_llm(&cfg, &sys_prompt, &req.prompt).await {
            Ok(ans) => ("LOCAL_GGUF".into(), ans),
            Err(err_msg) => {
                // Még offline LLM engine nélkül is adjunk pontos, élő adatokra épülő szerver-összefoglalót!
                (
                    "LOCAL_CONTEXT_FALLBACK".into(),
                    format!(
                        "ℹ Helyi GGUF motor válasz helyett élő adatbázis-kivonat ({err_msg}):\n\n{live_ctx}"
                    ),
                )
            }
        }
    };

    let now = Utc::now();
    sqlx::query(
        "INSERT INTO ai_chat_logs (actor_code, provider, prompt, response, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&user.code)
    .bind(&provider_used)
    .bind(&req.prompt)
    .bind(&reply)
    .bind(now.to_rfc3339())
    .execute(&state.db)
    .await?;

    let mut proposal_id = None;
    if is_dev_mode {
        let p_res = sqlx::query(
            "INSERT INTO ai_patch_proposals (author_code, request_text, ai_summary, target_file, patch_preview, status, created_at)
             VALUES (?, ?, ?, ?, ?, 'DRAFT', ?)",
        )
        .bind(&user.code)
        .bind(&req.prompt)
        .bind(format!("Dev-AI javaslat ({provider_used})"))
        .bind(&req.target_file)
        .bind(&reply)
        .bind(now.to_rfc3339())
        .execute(&state.db)
        .await?;
        proposal_id = Some(p_res.last_insert_rowid());
    }

    let _ = record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "AI_QUERY",
        "ai_chat_logs",
        &provider_used,
        None,
        Some(format!(r#"{{"mode":"{}"}}"#, req.mode)),
    )
    .await;

    Ok(AiChatResponse {
        provider_used,
        reply,
        proposal_id,
        created_at: now,
    })
}

pub async fn list_proposals(state: &AppState) -> AppResult<Vec<AiPatchProposalDto>> {
    let rows = sqlx::query("SELECT * FROM ai_patch_proposals ORDER BY id DESC LIMIT 50")
        .fetch_all(&state.db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let ca_s: String = r.get("created_at");
            let da_s: Option<String> = r.get("deployed_at");
            AiPatchProposalDto {
                id: r.get("id"),
                author_code: r.get("author_code"),
                request_text: r.get("request_text"),
                ai_summary: r.get("ai_summary"),
                target_file: r.get("target_file"),
                patch_preview: r.get("patch_preview"),
                status: r.get("status"),
                build_output: r.get("build_output"),
                created_at: DateTime::parse_from_rfc3339(&ca_s)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                deployed_at: da_s.and_then(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .ok()
                        .map(|d| d.with_timezone(&Utc))
                }),
            }
        })
        .collect())
}

pub async fn verify_and_build_proposal(
    state: &AppState,
    user: &AuthUser,
    proposal_id: i64,
) -> AppResult<AiPatchProposalDto> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let cfg = get_ai_config(state, false).await?;
    let ws_dir = PathBuf::from(&cfg.source_workspace_dir);
    if !ws_dir.join("Cargo.toml").exists() {
        return Err(AppError::BadRequest(format!(
            "A megadott source_workspace_dir ('{}') nem tartalmaz Cargo.toml fájlt.",
            ws_dir.display()
        )));
    }

    sqlx::query("UPDATE ai_patch_proposals SET status = 'TESTING' WHERE id = ?")
        .bind(proposal_id)
        .execute(&state.db)
        .await?;

    let test_out = Command::new("cargo")
        .args(["test", "--workspace"])
        .current_dir(&ws_dir)
        .output();

    let (ok, log_text) = match test_out {
        Ok(o) if o.status.success() => {
            let b_out = Command::new("cargo")
                .args(["build", "--release", "-p", "nexus-client"])
                .current_dir(&ws_dir)
                .output();
            match b_out {
                Ok(bo) if bo.status.success() => {
                    let msg = format!(
                        "TESZTEK ÉS KLIENS RELEASE BUILD SIKERES!\n{}",
                        String::from_utf8_lossy(&bo.stdout)
                    );
                    (true, msg)
                }
                Ok(bo) => (
                    false,
                    format!(
                        "Build hiba:\n{}",
                        String::from_utf8_lossy(&bo.stderr)
                    ),
                ),
                Err(e) => (false, format!("Build futtatási hiba: {e}")),
            }
        }
        Ok(o) => (
            false,
            format!(
                "Tesztek elbuktak ({}):\n{}\n{}",
                o.status,
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, format!("cargo futtatási hiba: {e}")),
    };

    let new_status = if ok { "READY_TO_DEPLOY" } else { "FAILED" };
    sqlx::query("UPDATE ai_patch_proposals SET status = ?, build_output = ? WHERE id = ?")
        .bind(new_status)
        .bind(&log_text)
        .bind(proposal_id)
        .execute(&state.db)
        .await?;

    list_proposals(state)
        .await?
        .into_iter()
        .find(|p| p.id == proposal_id)
        .ok_or_else(|| AppError::NotFound("Javaslat nem található".into()))
}

// --- LAN KLIENS AUTO-UPDATER ---

fn sha256_file(path: &Path) -> AppResult<(String, u64)> {
    let bytes = fs::read(path).map_err(|e| AppError::Internal(format!("Fájl olvasási hiba: {e}")))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok((hex::encode(hasher.finalize()), bytes.len() as u64))
}

pub fn publish_client_binary(
    state: &AppState,
    src_exe: &Path,
    version: &str,
    release_notes: &str,
) -> AppResult<ClientUpdateManifestDto> {
    if !src_exe.exists() {
        return Err(AppError::NotFound(format!(
            "A publikálandó kliens fájl nem található: {}",
            src_exe.display()
        )));
    }
    let upd_dir = Path::new("updates");
    fs::create_dir_all(upd_dir).map_err(|e| AppError::Internal(e.to_string()))?;
    let target_exe = upd_dir.join("nexus-client.exe");
    let backup_exe = upd_dir.join("nexus-client.exe.bak");
    if target_exe.exists() {
        let _ = fs::copy(&target_exe, &backup_exe);
    }
    fs::copy(src_exe, &target_exe).map_err(|e| AppError::Internal(e.to_string()))?;

    let (sha256, size_bytes) = sha256_file(&target_exe)?;
    let manifest = ClientUpdateManifestDto {
        available: true,
        version: version.to_string(),
        sha256,
        size_bytes,
        published_at: Utc::now().to_rfc3339(),
        release_notes: release_notes.to_string(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    fs::write(upd_dir.join("manifest.json"), manifest_json)
        .map_err(|e| AppError::Internal(e.to_string()))?;

    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "UPDATER".into(),
        action: "CLIENT_UPDATE_AVAILABLE".into(),
    });
    Ok(manifest)
}

pub fn get_update_manifest() -> ClientUpdateManifestDto {
    let upd_dir = Path::new("updates");
    let exe_path = upd_dir.join("nexus-client.exe");
    let man_path = upd_dir.join("manifest.json");
    if exe_path.exists() && man_path.exists() {
        if let Ok(raw) = fs::read_to_string(&man_path) {
            if let Ok(m) = serde_json::from_str::<ClientUpdateManifestDto>(&raw) {
                return m;
            }
        }
    }
    if exe_path.exists() {
        if let Ok((sha, sz)) = sha256_file(&exe_path) {
            return ClientUpdateManifestDto {
                available: true,
                version: "3.0.0-lan".into(),
                sha256: sha,
                size_bytes: sz,
                published_at: Utc::now().to_rfc3339(),
                release_notes: "Helyi hálózati frissítés elérhető.".into(),
            };
        }
    }
    ClientUpdateManifestDto {
        available: false,
        version: env!("CARGO_PKG_VERSION").into(),
        sha256: String::new(),
        size_bytes: 0,
        published_at: String::new(),
        release_notes: "Nincs publikált újabb kliensverzió a szerver updates/ mappájában.".into(),
    }
}

pub async fn deploy_proposal(
    state: &AppState,
    user: &AuthUser,
    proposal_id: i64,
) -> AppResult<ClientUpdateManifestDto> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let cfg = get_ai_config(state, false).await?;
    let built_exe = Path::new(&cfg.source_workspace_dir)
        .join("target")
        .join("release")
        .join("nexus-client.exe");
    let manifest = publish_client_binary(
        state,
        &built_exe,
        &format!("3.0.0-ai-{}", proposal_id),
        &format!("Dev-AI #{proposal_id} jóváhagyott kliens build"),
    )?;
    sqlx::query("UPDATE ai_patch_proposals SET status = 'DEPLOYED', deployed_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(proposal_id)
        .execute(&state.db)
        .await?;
    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "CLIENT_UPDATE_DEPLOYED",
        "ai_patch_proposals",
        &proposal_id.to_string(),
        None,
        Some(format!(r#"{{"sha256":"{}"}}"#, manifest.sha256)),
    )
    .await?;
    Ok(manifest)
}

pub async fn rollback_client_update(
    state: &AppState,
    user: &AuthUser,
) -> AppResult<ClientUpdateManifestDto> {
    user.require_perm(PERM_ADMIN_FULL_SYSTEM)?;
    let upd_dir = Path::new("updates");
    let target_exe = upd_dir.join("nexus-client.exe");
    let backup_exe = upd_dir.join("nexus-client.exe.bak");
    if !backup_exe.exists() {
        return Err(AppError::NotFound(
            "Nincs korábbi visszaállítható verzió (updates/nexus-client.exe.bak).".into(),
        ));
    }
    fs::copy(&backup_exe, &target_exe).map_err(|e| AppError::Internal(e.to_string()))?;
    let (sha256, size_bytes) = sha256_file(&target_exe)?;
    let manifest = ClientUpdateManifestDto {
        available: true,
        version: "rollback-prev".into(),
        sha256,
        size_bytes,
        published_at: Utc::now().to_rfc3339(),
        release_notes: "Visszaállítva az előző stabil kliensverzióra.".into(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    fs::write(upd_dir.join("manifest.json"), manifest_json)
        .map_err(|e| AppError::Internal(e.to_string()))?;

    record_audit(
        state,
        Some(user.operator_id),
        Some(&user.code),
        &user.source_ip,
        "CLIENT_UPDATE_ROLLBACK",
        "updates",
        "nexus-client.exe",
        None,
        None,
    )
    .await?;
    state.ws_hub.broadcast(WsEvent::MesUpdated {
        workstation_code: "UPDATER".into(),
        action: "CLIENT_UPDATE_AVAILABLE".into(),
    });
    Ok(manifest)
}
