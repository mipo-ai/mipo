use crate::timeutil::{now_secs, parse_iso8601_secs};
use base64::Engine;
use serde_json::{Map, Value, json};

pub const RESULT_MARKER_BEGIN: &str = "__MIPO_RESULT_JSON_BEGIN__";
pub const RESULT_MARKER_END: &str = "__MIPO_RESULT_JSON_END__";

const GPU_INSPECT_TMPL: &str = include_str!("../templates/gpu_inspect.py");
const UNLOAD_MODELS_TMPL: &str = include_str!("../templates/unload_models.py");
const LLM_RUN_TMPL: &str = include_str!("../templates/llm_run.py");
const MEDIA_RUN_TMPL: &str = include_str!("../templates/media_run.py");

pub fn strip_ansi(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            i += 2;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b';' || bytes[i] == b'?') {
                i += 1;
            }
            while i < bytes.len() && (0x20..=0x2f).contains(&bytes[i]) {
                i += 1;
            }
            if i < bytes.len() && (0x40..=0x7e).contains(&bytes[i]) {
                i += 1;
            }
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn extract_version_token(s: &str) -> Option<String> {
    let trimmed = s.trim_start().trim_start_matches(['v', 'V']);
    let mut end = 0;
    let mut dots = 0;
    let mut has_digit = false;
    for (idx, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() {
            has_digit = true;
            end = idx + ch.len_utf8();
        } else if ch == '.' && has_digit {
            dots += 1;
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if dots >= 1 && end > 0 {
        let v = trimmed[..end].trim_end_matches('.');
        if v.contains('.') {
            return Some(v.to_owned());
        }
    }
    None
}

fn is_update_available_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("update available:")
        || (lower.contains("a new") && lower.contains("version of ") && lower.contains("colab") && lower.contains("is available"))
}

pub fn strip_colab_update_banner(text: &str) -> (String, Option<String>) {
    let clean = strip_ansi(text);
    let mut kept = Vec::new();
    let mut latest: Option<String> = None;

    for line in clean.split('\n') {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if is_update_available_line(trimmed) {
            if let Some(pos) = trimmed.find("->") {
                if let Some(v) = extract_version_token(&trimmed[pos + 2..]) {
                    latest = Some(v);
                }
            } else if let Some(pos) = trimmed.find('→') {
                if let Some(v) = extract_version_token(&trimmed[pos + '→'.len_utf8()..]) {
                    latest = Some(v);
                }
            } else if let Some(pos) = lower.find("is available") {
                let after = trimmed[pos + "is available".len()..].trim_start_matches(':');
                if let Some(v) = extract_version_token(after) {
                    latest = Some(v);
                }
            }
            continue;
        }
        if lower.starts_with("run 'colab update'")
            || lower.starts_with("run \"colab update\"")
            || lower.contains("colab update")
            || lower.contains("uv tool upgrade google-colab-cli")
            || lower.starts_with("to silence this check")
            || lower.contains("colab_cli_no_update_check")
        {
            continue;
        }
        kept.push(line);
    }
    (kept.join("\n").trim().to_owned(), latest)
}

pub fn extract_lost_session_name(raw_text: &str) -> String {
    let (clean, _) = strip_colab_update_banner(raw_text);
    for line in clean.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("session") {
            let after = line[pos + "session".len()..].trim_start();
            // Case 1: Session 'foo' not found / Session "foo" not found
            if let Some(quote) = after.chars().next()
                && (quote == '\'' || quote == '"')
            {
                let rest = &after[1..];
                if let Some(end_q) = rest.find(quote) {
                    let name = rest[..end_q].trim();
                    let tail = rest[end_q + 1..].to_ascii_lowercase();
                    if !name.is_empty()
                        && (tail.contains("not found") || tail.contains("appears to be lost"))
                    {
                        return name.to_owned();
                    }
                }
            } else {
                // Case 2: Session foo appears to be lost
                let name_end = after
                    .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
                    .unwrap_or(after.len());
                let name = &after[..name_end];
                let tail = after[name_end..].to_ascii_lowercase();
                if !name.is_empty() && tail.contains("appears to be lost") {
                    return name.to_owned();
                }
            }
        }
    }
    String::new()
}

pub fn parse_local_sessions_json(json_bytes: &[u8], now_s: i64) -> Vec<Value> {
    let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(json_bytes) else {
        return Vec::new();
    };
    let now = if now_s > 0 { now_s } else { now_secs() };
    let mut loaded = Vec::new();
    for (key, val) in root {
        let Some(s) = val.as_object() else {
            continue;
        };
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or(key);
        let endpoint = s
            .get("endpoint")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let accel = s
            .get("accelerator")
            .and_then(Value::as_str)
            .unwrap_or("NONE");
        let hardware = if accel == "NONE" { "CPU" } else { accel };
        let shape = s
            .get("machine_shape")
            .and_then(Value::as_str)
            .unwrap_or("STANDARD");
        let variant = s
            .get("variant")
            .and_then(Value::as_str)
            .unwrap_or("DEFAULT");

        let mut token_expired = false;
        if let Some(exp_val) = s.get("token_expires_at") {
            if let Some(mut exp_num) = exp_val.as_f64().map(|v| v as i64) {
                if exp_num > 100_000_000_000 {
                    exp_num /= 1000;
                }
                if exp_num > 0 && exp_num <= now {
                    token_expired = true;
                }
            } else if let Some(exp_str) = exp_val.as_str()
                && let Some(ts) = parse_iso8601_secs(exp_str)
                && ts <= now
            {
                token_expired = true;
            }
        }

        loaded.push(json!({
            "name": name,
            "endpoint": endpoint,
            "hardware": hardware,
            "shape": shape,
            "variant": variant,
            "status": "CACHED",
            "isOrphan": false,
            "tokenExpired": token_expired,
        }));
    }
    loaded
}

pub fn diagnose_colab_error(raw_text: &str) -> String {
    let (clean, _) = strip_colab_update_banner(raw_text);
    let clean = clean.trim();
    if clean.is_empty() {
        return String::new();
    }
    let lower = clean.to_ascii_lowercase();

    if !extract_lost_session_name(clean).is_empty()
        || lower.contains("appears to be lost")
        || (lower.contains("session") && lower.contains("not found"))
    {
        return "云端算力会话已闲置超时被平台自动回收，已自动清理本地记录，请点击「启动 GPU」重新申请。".to_owned();
    }

    let asks_trust_remote_code = lower.contains("contains custom code")
        || lower.contains("requires you to execute")
        || (lower.contains("trust_remote_code=true")
            && (lower.contains("pass ")
                || lower.contains("set ")
                || lower.contains("setting ")
                || lower.contains("explicitly ")));
    if asks_trust_remote_code {
        return "该模型仓库包含自定义 Python 代码（trust_remote_code）：请确认模型来源可信后，在参数面板勾选「允许执行仓库自定义代码 (trust_remote_code)」再重试。".to_owned();
    }

    if lower.contains("does not recognize this architecture")
        || lower.contains("unrecognized configuration class")
        || (lower.contains("model_type") && lower.contains("keyerror"))
        || (lower.contains("transformers") && lower.contains("not recognized"))
    {
        return "当前云端内核已加载的 transformers 版本暂不支持该模型架构：请直接点击下方「源码升级 Transformers 并重启内核」（若刚升级过，直接点「重启内核并重试」即可让新版本生效）。".to_owned();
    }

    if let Some(pos) = lower.find("were not found in your environment:") {
        let rest = clean[pos + "were not found in your environment:".len()..].trim();
        let pkg_part = rest
            .split(['.', '\n', '\r'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| matches!(c, '`' | '\'' | '"' | ' '));
        let pkgs: Vec<&str> = pkg_part
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(|s| s.trim_matches(|c| matches!(c, '`' | '\'' | '"')))
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 64
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
            .collect();
        if !pkgs.is_empty() {
            let joined = pkgs.join(" ");
            return format!(
                "云端算力环境缺少该模型所需的 Python 依赖（{joined}）：请在底部终端执行 pip install {joined} 后重试。"
            );
        }
    }

    if let Some(pos) = lower.find("no module named") {
        let rest = clean[pos + "no module named".len()..].trim();
        let raw_mod = rest
            .split(['\n', '\r', ';'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| matches!(c, '\'' | '"' | '`' | ' ' | '.'));
        if !raw_mod.is_empty() && raw_mod.len() <= 64 {
            return format!(
                "云端算力环境缺少 Python 模块「{raw_mod}」：请在底部终端执行 pip install {raw_mod} 后重试。"
            );
        }
    }

    let is_python_import_err = lower.contains("importerror:")
        || lower.contains("modulenotfounderror:")
        || lower.contains("not found in your environment");
    let has_explicit_http_404 = lower.contains("http 404")
        || lower.contains("status 404")
        || lower.contains("404 not found")
        || lower.contains("404 client error")
        || lower.contains("error 404")
        || (lower.contains("404")
            && (lower.contains("mipo_outputs") || lower.contains("/content/")));
    if (!is_python_import_err && has_explicit_http_404)
        || (lower.contains("file not found") && lower.contains("mipo_outputs"))
    {
        return "原云端 VM 已释放或云端文件已被清理（HTTP 404），未提前预览缓存或下载的产物已随实例销毁。".to_owned();
    }

    if lower.contains("gatedrepoerror")
        || lower.contains("cannot access gated repo")
        || (lower.contains("401 client error") && lower.contains("huggingface"))
    {
        return "该模型为 HuggingFace 受限模型（Gated Repo），请先在 HuggingFace 页面同意模型协议，并在右侧填写有效的 HF_TOKEN（hf_...）后重试，或切换无需授权的 Qwen2.5 / DeepSeek 模型。".to_owned();
    }

    if lower.contains("cuda out of memory") || lower.contains("outofmemoryerror") {
        return "云端 GPU 显存不足（CUDA OOM）：请切换为「强制 4-bit NF4」量化，或通过顶栏「会话管理 → 卸载显存」释放显存 / 更换更大显存 GPU。".to_owned();
    }

    if lower.contains("cannot be called on meta tensors")
        || lower.contains("meta tensor")
    {
        return "该超大模型部分权重被磁盘卸载为 meta 张量，当前 GPU 显存不足以常驻推理：建议先点击「强制 4-bit」或「卸载显存」后重试，或换用 A100/H100 或 4-bit 社区量化版仓库。".to_owned();
    }

    if lower.contains("connection was lost") || lower.contains("websocket") {
        return "云端内核冷启动 WebSocket 握手超时断开（首次启动较慢）：请重试一次（内核已热启动，再次执行通常秒连），并确认代理畅通。".to_owned();
    }

    if lower.contains("service unavailable")
        || lower.contains("http 503")
        || lower.contains("status 503")
        || lower.contains("503 ")
    {
        return "当前区域该型号云端 GPU 算力池暂时无库存（503 Service Unavailable，非账号或额度问题），建议切换 L4 / T4 或稍后重试。".to_owned();
    }

    if lower.contains("bad request") && (lower.contains("400") || lower.contains("http")) {
        return "云端算力平台拒绝了当前运行时参数（400 Bad Request），请取消「高内存」或更换 GPU 型号后重试。".to_owned();
    }

    if lower.contains("backend rejected accelerator") {
        return "云端算力平台拒绝了该型号算力（当前账号等级/区域暂未开放或库存不足），建议改选 L4 / T4 / A100 重试。".to_owned();
    }

    for line in clean.lines().rev() {
        let t = line.trim();
        if t.contains("Error:")
            || t.contains("Exception:")
            || t.starts_with("ImportError")
            || t.starts_with("ModuleNotFoundError")
            || t.starts_with("RuntimeError")
            || t.starts_with("OSError")
            || t.starts_with("ValueError")
        {
            return t.chars().take(420).collect();
        }
    }

    let chars: Vec<char> = clean.chars().collect();
    if chars.len() > 420 {
        chars[chars.len() - 420..].iter().collect()
    } else {
        clean.to_owned()
    }
}

fn map_pip_alias(raw: &str) -> String {
    match raw.trim() {
        "cv2" => "opencv-python-headless".to_owned(),
        "PIL" => "Pillow".to_owned(),
        "yaml" => "PyYAML".to_owned(),
        "sklearn" => "scikit-learn".to_owned(),
        "bs4" => "beautifulsoup4".to_owned(),
        "flash_attn" => "flash-attn".to_owned(),
        "causal_conv1d" => "causal-conv1d".to_owned(),
        "mamba_ssm" => "mamba-ssm".to_owned(),
        "fla" => "flash-linear-attention".to_owned(),
        other => other.to_owned(),
    }
}

pub fn classify_colab_error(raw_text: &str) -> Value {
    let (clean, _) = strip_colab_update_banner(raw_text);
    let clean = clean.trim();
    if clean.is_empty() {
        return json!({ "errorKind": "", "missingPkgs": [] });
    }
    let lower = clean.to_ascii_lowercase();

    if !extract_lost_session_name(clean).is_empty()
        || lower.contains("appears to be lost")
        || (lower.contains("session") && lower.contains("not found"))
    {
        return json!({ "errorKind": "session_lost", "missingPkgs": [] });
    }

    let asks_trust_remote_code = lower.contains("contains custom code")
        || lower.contains("requires you to execute")
        || (lower.contains("trust_remote_code=true")
            && (lower.contains("pass ")
                || lower.contains("set ")
                || lower.contains("setting ")
                || lower.contains("explicitly ")));
    if asks_trust_remote_code {
        return json!({ "errorKind": "trust_remote_code", "missingPkgs": [] });
    }

    if lower.contains("does not recognize this architecture")
        || lower.contains("unrecognized configuration class")
        || (lower.contains("model_type") && lower.contains("keyerror"))
        || (lower.contains("transformers") && lower.contains("not recognized"))
    {
        return json!({ "errorKind": "transformers_arch", "missingPkgs": [] });
    }

    if let Some(pos) = lower.find("were not found in your environment:") {
        let rest = clean[pos + "were not found in your environment:".len()..].trim();
        let pkg_part = rest
            .split(['.', '\n', '\r'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| matches!(c, '`' | '\'' | '"' | ' '));
        let mut pkgs: Vec<String> = Vec::new();
        for tok in pkg_part.split(|c: char| c == ',' || c.is_whitespace()) {
            let s = tok.trim_matches(|c| matches!(c, '`' | '\'' | '"'));
            if !s.is_empty()
                && s.len() <= 64
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                let mapped = map_pip_alias(s);
                if !pkgs.iter().any(|p| p.eq_ignore_ascii_case(&mapped)) {
                    pkgs.push(mapped);
                }
            }
        }
        if !pkgs.is_empty() {
            return json!({ "errorKind": "missing_pkgs", "missingPkgs": pkgs });
        }
    }

    if let Some(pos) = lower.find("no module named") {
        let rest = clean[pos + "no module named".len()..].trim();
        let raw_mod = rest
            .split(['\n', '\r', ';'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| matches!(c, '\'' | '"' | '`' | ' ' | '.'));
        let root_mod = raw_mod.split('.').next().unwrap_or("").trim();
        if !root_mod.is_empty()
            && root_mod.len() <= 64
            && root_mod
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return json!({
                "errorKind": "missing_pkgs",
                "missingPkgs": [map_pip_alias(root_mod)],
            });
        }
    }

    if lower.contains("gatedrepoerror")
        || lower.contains("cannot access gated repo")
        || lower.contains("trying to access a gated repo")
        || lower.contains("restricted and you are not in the authorized list")
        || (lower.contains("401 client error") && lower.contains("huggingface"))
        || (lower.contains("403 client error") && lower.contains("huggingface"))
    {
        return json!({ "errorKind": "gated_repo", "missingPkgs": [] });
    }

    if lower.contains("cuda out of memory")
        || lower.contains("outofmemoryerror")
        || lower.contains("cannot be called on meta tensors")
        || lower.contains("meta tensor")
    {
        return json!({ "errorKind": "cuda_oom", "missingPkgs": [] });
    }

    json!({ "errorKind": "", "missingPkgs": [] })
}

pub fn build_pip_upgrade_python_script(packages: &[String], upgrade: bool) -> String {
    let cfg = json!({
        "packages": packages,
        "upgrade": upgrade,
    });
    let b64 = base64::engine::general_purpose::STANDARD.encode(cfg.to_string().as_bytes());
    format!(
        r#"import base64, json, subprocess, sys
cfg = json.loads(base64.b64decode('{b64}').decode('utf-8'))
pkgs = [str(p).strip() for p in cfg.get('packages', []) if str(p).strip()]
upgrade = bool(cfg.get('upgrade', True))
if not pkgs:
    raise SystemExit('No packages specified')
cmd = [sys.executable, '-m', 'pip', 'install', '--progress-bar', 'off']
if upgrade:
    cmd.append('--upgrade')
cmd.extend(pkgs)
print('[1/2] 正在云端执行: ' + ' '.join(cmd[3:]), flush=True)
subprocess.check_call(cmd)
try:
    import importlib.metadata as _im
    vers = []
    for _pkg in ('transformers', 'diffusers', 'accelerate', 'bitsandbytes', 'torch'):
        try:
            vers.append(f'{{_pkg}}=={{_im.version(_pkg)}}')
        except Exception:
            pass
    if vers:
        print('[信息] 云端磁盘当前已安装版本: ' + ', '.join(vers), flush=True)
except Exception:
    pass
print('[完成] 云端 Python 依赖安装/升级已完成。', flush=True)
"#
    )
}

pub fn sanitize_session_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
            if out.chars().count() >= 48 {
                break;
            }
        }
    }
    if out.is_empty() {
        "mipo-gpu".to_owned()
    } else {
        out
    }
}

pub fn sanitize_file_stem(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '/' | '.') && !out.ends_with('_') {
            out.push('_');
        }
        if out.chars().count() >= 36 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "colab_out".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn parse_session_lines(output: &str) -> Vec<Value> {
    // [name] endpoint | Hardware: T4 | Shape: Standard | Variant: GPU[ | Status: IDLE]
    let (clean, _) = strip_colab_update_banner(output);
    let mut result = Vec::new();
    for raw_line in clean.lines() {
        let line = raw_line.trim();
        if !line.starts_with('[') {
            continue;
        }
        let Some(close_br) = line.find(']') else {
            continue;
        };
        let name = line[1..close_br].trim();
        let rest = line[close_br + 1..].trim();
        let parts: Vec<&str> = rest.split('|').map(str::trim).collect();
        if parts.len() < 4 {
            continue;
        }
        let endpoint = parts[0];
        if endpoint.is_empty() || endpoint.contains(char::is_whitespace) {
            continue;
        }
        let Some(hardware) = parts[1].strip_prefix("Hardware:").map(str::trim) else {
            continue;
        };
        let Some(shape) = parts[2].strip_prefix("Shape:").map(str::trim) else {
            continue;
        };
        let Some(variant) = parts[3].strip_prefix("Variant:").map(str::trim) else {
            continue;
        };
        let raw_status = parts
            .get(4)
            .and_then(|s| s.strip_prefix("Status:"))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ACTIVE");
        let (status, status_detail) = normalize_session_status(raw_status);

        result.push(json!({
            "name": name,
            "endpoint": endpoint,
            "hardware": hardware,
            "shape": shape,
            "variant": variant,
            "status": status,
            "statusDetail": status_detail,
            "isOrphan": name == "?",
        }));
    }
    result
}

pub fn normalize_session_status(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("ACTIVE".to_owned(), String::new());
    }
    if let Some(open_idx) = trimmed.find('(') {
        let head = trimmed[..open_idx].trim();
        let tail = trimmed[open_idx + 1..]
            .trim()
            .trim_end_matches(')')
            .trim();
        let detail = tail
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(tail)
            .trim()
            .chars()
            .take(48)
            .collect::<String>();
        let clean_head = head
            .split_whitespace()
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("BUSY")
            .to_ascii_uppercase();
        return (clean_head, detail);
    }
    let clean = trimmed
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("ACTIVE")
        .to_ascii_uppercase();
    (clean, String::new())
}

pub fn parse_usage_output(output: &str) -> Value {
    let clean = strip_ansi(output);
    let mut out = Map::new();
    for line in clean.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Current balance:") {
            out.insert("balance".into(), Value::String(v.trim().to_owned()));
        } else if let Some(v) = t.strip_prefix("Usage rate:") {
            out.insert("rate".into(), Value::String(v.trim().to_owned()));
        } else if let Some(v) = t.strip_prefix("Active assignments:")
            && let Ok(n) = v.trim().parse::<i64>()
        {
            out.insert("activeAssignments".into(), json!(n));
        }
    }
    Value::Object(out)
}

pub fn parse_whoami_output(output: &str) -> Value {
    let clean = strip_ansi(output);
    let mut out = Map::new();
    for line in clean.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Auth provider:") {
            out.insert("provider".into(), Value::String(v.trim().to_owned()));
        } else if let Some(v) = t.strip_prefix("Email:") {
            let email = v.trim();
            if !email.starts_with('<') && !email.is_empty() {
                out.insert("email".into(), Value::String(email.to_owned()));
            }
        } else if let Some(v) = t.strip_prefix("Expires in:") {
            out.insert("expiresIn".into(), Value::String(v.trim().to_owned()));
        }
    }
    Value::Object(out)
}

pub fn parse_remote_ls_output(output: &str, base_path: &str) -> Vec<Value> {
    let mut clean_base = base_path.trim().trim_end_matches('/').to_owned();
    if clean_base.is_empty() {
        clean_base = "content".to_owned();
    }
    let (clean, _) = strip_colab_update_banner(output);
    let mut items = Vec::new();
    for raw_line in clean.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("[colab]") {
            continue;
        }
        let is_dir = line.ends_with('/');
        let name = if is_dir { &line[..line.len() - 1] } else { line };
        if name.is_empty() {
            continue;
        }
        let full_path = if clean_base.starts_with('/') {
            format!("{clean_base}/{name}")
        } else {
            format!("/{clean_base}/{name}")
        };
        items.push(json!({
            "name": name,
            "isDir": is_dir,
            "fullPath": full_path,
        }));
    }
    items
}

pub fn extract_marked_json(output: &str) -> Option<Value> {
    let clean = strip_ansi(output);
    let start_idx = clean.rfind(RESULT_MARKER_BEGIN)?;
    let json_start = start_idx + RESULT_MARKER_BEGIN.len();
    let end_rel = clean[json_start..].find(RESULT_MARKER_END)?;
    let payload = clean[json_start..json_start + end_rel].trim();
    match serde_json::from_str::<Value>(payload) {
        Ok(val) if val.is_object() => Some(val),
        _ => None,
    }
}

pub fn build_gpu_inspect_python_script() -> String {
    GPU_INSPECT_TMPL.to_owned()
}

pub fn build_unload_models_python_script() -> String {
    UNLOAD_MODELS_TMPL.to_owned()
}

pub fn build_llm_python_script(request: &Value) -> String {
    let model_id = request
        .get("modelId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Qwen/Qwen2.5-3B-Instruct");
    let quantization = request
        .get("quantization")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_owned());
    let system_prompt = request
        .get("systemPrompt")
        .and_then(Value::as_str)
        .unwrap_or("You are a helpful AI assistant running on a cloud GPU.");
    let temperature = request
        .get("temperature")
        .and_then(Value::as_f64)
        .unwrap_or(0.7);
    let max_new = request
        .get("maxNewTokens")
        .and_then(Value::as_i64)
        .unwrap_or(1024)
        .clamp(32, 8192);
    let preload_only = request
        .get("preloadOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let trust_remote_code = request
        .get("trustRemoteCode")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut msgs = Vec::new();
    if let Some(arr) = request.get("messages").and_then(Value::as_array) {
        for item in arr {
            let text = item.get("text").and_then(Value::as_str).unwrap_or("");
            if text.is_empty() {
                continue;
            }
            let role = if item.get("role").and_then(Value::as_str) == Some("assistant") {
                "assistant"
            } else {
                "user"
            };
            msgs.push(json!({ "role": role, "content": text }));
        }
    }

    let cfg = json!({
        "modelId": model_id,
        "quantization": quantization,
        "systemPrompt": system_prompt,
        "temperature": temperature,
        "maxNewTokens": max_new,
        "preloadOnly": preload_only,
        "trustRemoteCode": trust_remote_code,
        "messages": msgs,
    });
    let b64 = base64::engine::general_purpose::STANDARD.encode(cfg.to_string().as_bytes());
    LLM_RUN_TMPL.replace("__CFG_B64__", &b64)
}

pub fn build_media_python_script(
    request: &Value,
    remote_ref_path: &str,
    remote_output_path: &str,
) -> String {
    let preset_id = request
        .get("presetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("wan21-1.3b");
    let custom_model_id = request
        .get("customModelId")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let task_type = request
        .get("taskType")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("t2v");
    let prompt = request
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let neg = request
        .get("negativePrompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let width = request
        .get("width")
        .and_then(Value::as_i64)
        .unwrap_or(832)
        .clamp(256, 1280);
    let height = request
        .get("height")
        .and_then(Value::as_i64)
        .unwrap_or(480)
        .clamp(256, 1280);
    let num_frames = request
        .get("numFrames")
        .and_then(Value::as_i64)
        .unwrap_or(49)
        .clamp(9, 257);
    let fps = request
        .get("fps")
        .and_then(Value::as_i64)
        .unwrap_or(16)
        .clamp(6, 30);
    let steps = request
        .get("steps")
        .and_then(Value::as_i64)
        .unwrap_or(28)
        .clamp(1, 80);
    let guidance_scale = request
        .get("guidanceScale")
        .and_then(Value::as_f64)
        .unwrap_or(5.0);
    let seed = request.get("seed").and_then(Value::as_i64).unwrap_or(-1);
    let trust_remote_code = request
        .get("trustRemoteCode")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let cfg = json!({
        "presetId": preset_id,
        "customModelId": custom_model_id,
        "taskType": task_type,
        "prompt": prompt,
        "negativePrompt": neg,
        "width": width,
        "height": height,
        "numFrames": num_frames,
        "fps": fps,
        "steps": steps,
        "guidanceScale": guidance_scale,
        "seed": seed,
        "trustRemoteCode": trust_remote_code,
        "remoteRefPath": remote_ref_path,
        "remoteOutputPath": remote_output_path,
    });
    let b64 = base64::engine::general_purpose::STANDARD.encode(cfg.to_string().as_bytes());
    MEDIA_RUN_TMPL.replace("__CFG_B64__", &b64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ansi_sessions_usage_whoami_ls_and_markers() {
        assert_eq!(strip_ansi("\x1b[32mOK\x1b[0m\r\nLine2"), "OK\nLine2");

        let sess = parse_session_lines(
            "[mipo-gpu] m-s-abc123 | Hardware: T4 | Shape: Standard | Variant: GPU | Status: IDLE\n\
             [?] m-s-orphan9 | Hardware: A100 | Shape: High-RAM | Variant: GPU\n\
             [busy-vm] m-s-busy1 | Hardware: A100 | Shape: High-RAM | Variant: GPU | Status: BUSY (/var/folders/jy/yl4j0qq14k78xy64qrh535xm0000gn/T/mipo-colab-scripts/llm_run_22617d9dc767.py)\n",
        );
        assert_eq!(sess.len(), 3);
        assert_eq!(sess[0]["name"], "mipo-gpu");
        assert_eq!(sess[0]["hardware"], "T4");
        assert_eq!(sess[0]["status"], "IDLE");
        assert_eq!(sess[0]["isOrphan"], false);
        assert_eq!(sess[1]["isOrphan"], true);
        assert_eq!(sess[1]["hardware"], "A100");
        assert_eq!(sess[2]["status"], "BUSY");
        assert_eq!(sess[2]["statusDetail"], "llm_run_22617d9dc767.py");

        let usage = parse_usage_output(
            "Current balance: 85.40 compute units\nUsage rate: 1.96/hr\nActive assignments: 2\n",
        );
        assert_eq!(usage["balance"], "85.40 compute units");
        assert_eq!(usage["rate"], "1.96/hr");
        assert_eq!(usage["activeAssignments"], 2);

        let who = parse_whoami_output(
            "Auth provider: oauth2\nEmail:         dev@example.com\nExpires in:    58m\n",
        );
        assert_eq!(who["provider"], "oauth2");
        assert_eq!(who["email"], "dev@example.com");
        assert_eq!(who["expiresIn"], "58m");

        let ls = parse_remote_ls_output(
            "[colab] ok\nsample_data/\nmipo_outputs/\nvideo.mp4\n",
            "/content",
        );
        assert_eq!(ls.len(), 3);
        assert_eq!(ls[0]["isDir"], true);
        assert_eq!(ls[0]["fullPath"], "/content/sample_data");
        assert_eq!(ls[2]["isDir"], false);
        assert_eq!(ls[2]["fullPath"], "/content/video.mp4");

        let marked = extract_marked_json(
            "[1/4] loading...\n__MIPO_RESULT_JSON_BEGIN__\n{\"ok\":true,\"gpuName\":\"Tesla T4\",\"tokensOut\":42}\n__MIPO_RESULT_JSON_END__\n",
        )
        .expect("marked json");
        assert_eq!(marked["ok"], true);
        assert_eq!(marked["gpuName"], "Tesla T4");
        assert_eq!(marked["tokensOut"], 42);
    }

    #[test]
    fn diagnoses_errors_and_strips_update_banner() {
        let banner = "Update available: 0.7.0 -> 0.8.1\nRun: uv tool upgrade google-colab-cli\n\nError: Session 'mipo-gpu' appears to be lost (not found in Colab).\n";
        let (stripped, latest) = strip_colab_update_banner(banner);
        assert_eq!(latest.as_deref(), Some("0.8.1"));
        assert!(!stripped.contains("Update available"));
        assert!(!stripped.contains("uv tool upgrade"));
        assert_eq!(extract_lost_session_name(&stripped), "mipo-gpu");
        assert_eq!(extract_lost_session_name("Session 'demo_1' not found."), "demo_1");
        assert!(diagnose_colab_error(banner).contains("回收"));

        assert!(diagnose_colab_error("ValueError: Please pass the argument `trust_remote_code=True` because it contains custom code.").contains("trust_remote_code"));
        assert!(diagnose_colab_error(
            "[2/4] 正在加载模型 Foo/Bar (trust_remote_code=True)\n  tokenizer = AutoTokenizer.from_pretrained(model_id, token=hf_token, trust_remote_code=trust_rc)\nValueError: The checkpoint you are trying to load has model type `qwen4_moe` but Transformers does not recognize this architecture."
        ).contains("transformers"));
        assert!(diagnose_colab_error(
            "  tokenizer = AutoTokenizer.from_pretrained(model_id, token=hf_token, trust_remote_code=trust_rc)\nModuleNotFoundError: No module named 'tiktoken'"
        ).contains("tiktoken"));
        let xgrammar_tb = "File /usr/local/lib/python3.12/dist-packages/transformers/dynamic_module_utils.py, line 404, in get_class_from_dynamic_module\n--> 258 raise ImportError(\nImportError: This modeling file requires the following packages that were not found in your environment: xgrammar. Run `pip install xgrammar`";
        let xgrammar_diag = diagnose_colab_error(xgrammar_tb);
        assert!(xgrammar_diag.contains("xgrammar"), "expected xgrammar diagnosis, got: {xgrammar_diag}");
        assert!(!xgrammar_diag.contains("404"), "ImportError with line 404 must never be misclassified as HTTP 404: {xgrammar_diag}");
        assert!(diagnose_colab_error("torch.OutOfMemoryError: CUDA out of memory").contains("4-bit"));
        assert!(diagnose_colab_error("HTTP 404 Not Found: /content/mipo_outputs/video_1.mp4").contains("404"));
        assert!(diagnose_colab_error("GatedRepoError: 401 Client Error: cannot access gated repo").contains("HF_TOKEN"));
        assert!(diagnose_colab_error("RuntimeError: Connection was lost.").contains("WebSocket"));
        assert!(diagnose_colab_error("503 Service Unavailable").contains("503"));

        let c_arch = classify_colab_error(
            "ValueError: The checkpoint you are trying to load has model type `qwen4_moe` but Transformers does not recognize this architecture."
        );
        assert_eq!(c_arch["errorKind"], "transformers_arch");

        let c_missing = classify_colab_error(
            "ImportError: This modeling file requires the following packages that were not found in your environment: xgrammar, flash_attn. Run `pip install xgrammar`"
        );
        assert_eq!(c_missing["errorKind"], "missing_pkgs");
        assert_eq!(c_missing["missingPkgs"], json!(["xgrammar", "flash-attn"]));

        let c_mod = classify_colab_error("ModuleNotFoundError: No module named 'cv2.cv2'");
        assert_eq!(c_mod["errorKind"], "missing_pkgs");
        assert_eq!(c_mod["missingPkgs"], json!(["opencv-python-headless"]));

        assert_eq!(classify_colab_error("torch.OutOfMemoryError: CUDA out of memory")["errorKind"], "cuda_oom");
        assert_eq!(classify_colab_error("Please pass `trust_remote_code=True`")["errorKind"], "trust_remote_code");
        assert_eq!(classify_colab_error("Session 'mipo-gpu' appears to be lost")["errorKind"], "session_lost");
        assert_eq!(classify_colab_error("GatedRepoError: cannot access gated repo")["errorKind"], "gated_repo");

        let pip_script = build_pip_upgrade_python_script(
            &["git+https://github.com/huggingface/transformers.git".to_owned()],
            true,
        );
        assert!(pip_script.contains("pip") && pip_script.contains("--upgrade"));
    }

    #[test]
    fn parses_local_sessions_json_expiry() {
        assert!(parse_local_sessions_json(b"{}", 1_700_000_000).is_empty());
        let raw = br#"{
            "expired-vm": {"accelerator": "T4", "token_expires_at": 1699999000},
            "fresh-vm": {"accelerator": "L4", "token_expires_at": 1700009000}
        }"#;
        let parsed = parse_local_sessions_json(raw, 1_700_000_000);
        assert_eq!(parsed.len(), 2);
        let exp = parsed.iter().find(|v| v["name"] == "expired-vm").unwrap();
        let fresh = parsed.iter().find(|v| v["name"] == "fresh-vm").unwrap();
        assert_eq!(exp["tokenExpired"], true);
        assert_eq!(exp["status"], "CACHED");
        assert_eq!(fresh["tokenExpired"], false);
    }

    #[test]
    fn builds_valid_python_scripts() {
        let llm = build_llm_python_script(&json!({
            "modelId": "Qwen/Qwen4-35B-A3B",
            "quantization": "auto",
            "trustRemoteCode": true,
            "systemPrompt": "中文 '单引号' \"双引号\"\n换行",
            "messages": [{"role": "user", "text": "测试 '''三引号'''"}]
        }));
        assert!(llm.contains("_MIPO_LLM_CACHE"));
        assert!(llm.contains("BitsAndBytesConfig"));
        assert!(llm.contains("total_params_b"));
        assert!(llm.contains("trust_remote_code"));
        assert!(llm.contains("_load_with_auto_deps"));
        assert!(llm.contains("transformers.__version__"));
        assert!(llm.contains("_resolve_exec_device"));
        assert!(llm.contains("get_parameter_device"));
        assert!(llm.contains("HF_HUB_DISABLE_PROGRESS_BARS"));
        assert!(llm.contains("_patch_streaming_tqdm"));
        assert!(llm.contains("_MipoRepoDownloadMonitor"));
        assert!(llm.contains("__MIPO_PROGRESS__:"));

        let media = build_media_python_script(
            &json!({"presetId": "wan21-1.3b", "prompt": "Cyberpunk 'rain' \"neon\"", "numFrames": 161}),
            "",
            "/content/mipo_outputs/test.mp4",
        );
        assert!(media.contains("_MIPO_PIPE_CACHE"));
        assert!(media.contains("WanPipeline"));
        assert!(media.contains("encode_poster_b64"));
        assert!(media.contains("ensure_h264_faststart"));
        assert!(media.contains("_patch_streaming_tqdm"));
        assert!(media.contains("_watch_media_dl"));
        assert!(media.contains("__MIPO_PROGRESS__:"));
        assert!(media.contains("ModularPipeline"));
        assert!(media.contains("ComponentsManager"));
        assert!(media.contains("encode_video"));

        let hw = build_gpu_inspect_python_script();
        assert!(hw.contains("cpuModel") && hw.contains("--query-gpu=name,memory.total"));
        let unload = build_unload_models_python_script();
        assert!(unload.contains("_MIPO_LLM_CACHE"));
    }
}
