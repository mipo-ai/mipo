.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function videoModels() {
    return [
        { id: "veo-3.0-generate-preview", label: _tr("高画质视频模型 v3 Preview（含音频）") },
        { id: "veo-3.0-fast-generate-preview", label: _tr("极速视频模型 v3 Fast（快速生成）") },
        { id: "veo-2.0-generate-001", label: _tr("通用视频模型 v2（稳定版）") }
    ];
}
var VIDEO_MODELS = videoModels();

function llmModels() {
    return [
        { id: "gemini-2.5-pro", label: _tr("旗舰推理模型 2.5 Pro（深度思考与代码）") },
        { id: "gemini-2.5-flash", label: _tr("高速均衡模型 2.5 Flash") },
        { id: "gemini-2.5-flash-lite", label: _tr("轻量高吞吐模型 2.5 Flash-Lite") },
        { id: "gemini-2.0-flash", label: _tr("多模态通用模型 2.0 Flash") },
        { id: "gemma-3-27b-it", label: _tr("开放权重 27B 推理模型") },
        { id: "gemma-3-12b-it", label: _tr("轻量开放权重 12B 模型") }
    ];
}
var LLM_MODELS = llmModels();

var VERTEX_REGIONS = [
    "us-central1",
    "us-east4",
    "asia-northeast1",
    "asia-southeast1",
    "europe-west4",
    "global"
];

function colabAccelerators() {
    return [
        { kind: "gpu", accel: "T4", label: _tr("GPU T4（免费账号可用 · 16GB 显存）") },
        { kind: "gpu", accel: "L4", label: _tr("GPU L4（高级算力 · 24GB 显存）") },
        { kind: "gpu", accel: "A100", label: _tr("GPU A100（高性能 · 40/80GB 显存）") },
        { kind: "gpu", accel: "H100", label: _tr("GPU H100（旗舰算力 · 80GB 显存）") },
        { kind: "gpu", accel: "G4", label: _tr("GPU G4（高级算力）") },
        { kind: "tpu", accel: "V5E1", label: _tr("TPU v5e-1（张量加速）") },
        { kind: "tpu", accel: "V6E1", label: _tr("TPU v6e-1（新一代 TPU）") },
        { kind: "cpu", accel: "", label: _tr("CPU（免费通用运行时）") }
    ];
}
var COLAB_ACCELERATORS = colabAccelerators();

function colabMediaPresets() {
    return [
        {
            id: "wan21-1.3b",
            label: _tr("Wan2.1-T2V-1.3B（开源文生视频 · T4/L4/A100 通用）"),
            taskType: "t2v",
            width: 832, height: 480, frames: 33, fps: 16, steps: 28, guidance: 5.0,
            needsRefImage: false, supportsRefImage: false,
            vramHint: _tr("免费 T4 自动开启 CPU Offload + FP16（约 3~6 分钟）；L4/A100 极速")
        },
        {
            id: "ltx-video",
            label: _tr("LTX-Video（高速开源文生/图生视频 · 支持首帧图）"),
            taskType: "t2v",
            width: 704, height: 480, frames: 33, fps: 24, steps: 30, guidance: 3.0,
            needsRefImage: false, supportsRefImage: true,
            vramHint: _tr("高速视频扩散模型，传首帧图自动切 I2V，T4/L4 均可流畅运行")
        },
        {
            id: "cogvideox-2b",
            label: _tr("CogVideoX-2B（开源文生视频 · 自动 VAE 切片省显存）"),
            taskType: "t2v",
            width: 720, height: 480, frames: 33, fps: 8, steps: 30, guidance: 6.0,
            needsRefImage: false, supportsRefImage: false,
            vramHint: _tr("内置 CPU Offload + VAE Slicing/Tiling，免费 T4 16GB 可稳定运行")
        },
        {
            id: "svd-xt",
            label: _tr("Stable Video Diffusion XT（图生视频 I2V · 需首帧图）"),
            taskType: "i2v",
            width: 576, height: 320, frames: 25, fps: 7, steps: 25, guidance: 3.0,
            needsRefImage: true, supportsRefImage: true,
            vramHint: _tr("请先在下方选择本地首帧图，自动上传到云端 GPU 生成动态视频")
        },
        {
            id: "sdxl-turbo",
            label: _tr("SDXL-Turbo（极速文生图 PNG · T4 3秒验算力）"),
            taskType: "t2i",
            width: 512, height: 512, frames: 1, fps: 1, steps: 4, guidance: 0.0,
            needsRefImage: false, supportsRefImage: false,
            vramHint: _tr("仅需 4 步采样，免费 T4 数秒出图，最适合秒级验证云端 GPU 算力")
        },
        {
            id: "custom",
            label: _tr("自定义开源 Diffusers 模型仓库 ID"),
            taskType: "t2v",
            width: 832, height: 480, frames: 49, fps: 16, steps: 25, guidance: 5.0,
            needsRefImage: false, supportsRefImage: true,
            vramHint: _tr("填写任意 Diffusers 仓库 ID（如 Wan-AI/...、stabilityai/...）")
        }
    ];
}
var COLAB_MEDIA_PRESETS = colabMediaPresets();

function colabLlmPresets() {
    return [
        { id: "Qwen/Qwen2.5-3B-Instruct", label: _tr("Qwen2.5-3B-Instruct（T4 极速 · FP16 约 6GB）") },
        { id: "Qwen/Qwen2.5-7B-Instruct", label: _tr("Qwen2.5-7B-Instruct（中文均衡 · T4 自动 4-bit）") },
        { id: "deepseek-ai/DeepSeek-R1-Distill-Qwen-7B", label: _tr("DeepSeek-R1-Distill-Qwen-7B（深度推理 · 4-bit）") },
        { id: "Qwen/Qwen2.5-Coder-7B-Instruct", label: _tr("Qwen2.5-Coder-7B-Instruct（代码专精 · 4-bit）") },
        { id: "google/gemma-3-4b-it", label: _tr("开放权重 4B 轻量模型（需填访问令牌）") },
        { id: "google/gemma-3-12b-it", label: _tr("开放权重 12B 模型（需填访问令牌 · T4 4-bit / L4）") }
    ];
}
var COLAB_LLM_PRESETS = colabLlmPresets();

function colabQuantModes() {
    return [
        { id: "auto", label: _tr("智能适配（T4/L4 大模型自动 4-bit 防爆显存）") },
        { id: "4bit", label: _tr("强制 4-bit NF4（最省显存，T4/L4 稳跑 7B~14B）") },
        { id: "fp16", label: _tr("FP16 半精度（适合 3B~4B 轻量模型）") },
        { id: "bf16", label: _tr("BF16（推荐 A100 / H100 大显存）") }
    ];
}
var COLAB_QUANT_MODES = colabQuantModes();

function colabScriptPresets() {
    return [
        {
            id: "gpu_bench",
            label: _tr("PyTorch GPU 矩阵算力压测"),
            code: "import time, torch\nprint('CUDA available:', torch.cuda.is_available())\nif torch.cuda.is_available():\n    name = torch.cuda.get_device_name(0)\n    vram = torch.cuda.get_device_properties(0).total_memory / 1024**3\n    print(f'GPU: {name} ({vram:.2f} GB)')\n    a = torch.randn(4096, 4096, device='cuda', dtype=torch.float16)\n    b = torch.randn(4096, 4096, device='cuda', dtype=torch.float16)\n    torch.cuda.synchronize()\n    t0 = time.time()\n    for _ in range(20):\n        c = a @ b\n    torch.cuda.synchronize()\n    dt = time.time() - t0\n    tflops = (20 * 2 * 4096**3) / dt / 1e12\n    print(f'FP16 4096x4096 x20: {dt:.3f}s ({tflops:.1f} TFLOPS)')\n"
        },
        {
            id: "install_ai",
            label: _tr("升级 Diffusers + Transformers 依赖"),
            code: "import importlib.metadata, subprocess, sys\npkgs = ['diffusers', 'transformers', 'accelerate', 'bitsandbytes', 'sentencepiece', 'ftfy', 'imageio[ffmpeg]']\nprint('Upgrading:', ' '.join(pkgs), flush=True)\nsubprocess.check_call([sys.executable, '-m', 'pip', 'install', '--progress-bar', 'off', '--upgrade'] + pkgs)\nprint('Installed transformers:', importlib.metadata.version('transformers'), flush=True)\nprint('提示：升级完成后请点击下方「↻ 重启内核」，让新版库在内存中生效！', flush=True)\n"
        },
        {
            id: "upgrade_transformers_git",
            label: _tr("🚀 从源码仓库升级最新 Transformers"),
            code: "import importlib.metadata, subprocess, sys\nprint('Installing latest transformers from GitHub main...', flush=True)\nsubprocess.check_call([sys.executable, '-m', 'pip', 'install', '--progress-bar', 'off', '--upgrade', 'git+https://github.com/huggingface/transformers.git'])\nprint('Disk transformers version:', importlib.metadata.version('transformers'), flush=True)\nprint('提示：请点击「↻ 重启内核」使新版 transformers 在内存中生效！', flush=True)\n"
        },
        {
            id: "check_env_versions",
            label: _tr("🔎 检查当前内核 PyTorch / Transformers 版本"),
            code: "import importlib.metadata, sys, torch, transformers\nmem_v = getattr(transformers, '__version__', 'unknown')\ndisk_v = importlib.metadata.version('transformers')\nprint('Python:', sys.version.split()[0])\nprint('PyTorch:', torch.__version__, '| CUDA:', torch.cuda.is_available())\nprint('Transformers (当前内核内存):', mem_v)\nprint('Transformers (云端磁盘安装):', disk_v)\nif mem_v != disk_v:\n    print('⚠️ 内存版本与磁盘不一致！请点击「↻ 重启内核」让新版本生效。')\n"
        },
        {
            id: "disk_cache",
            label: _tr("查看磁盘空间与模型缓存"),
            code: "import os, shutil, subprocess\ndu = shutil.disk_usage('/content')\nprint(f'/content total={du.total/1024**3:.1f}GB used={du.used/1024**3:.1f}GB free={du.free/1024**3:.1f}GB')\nprint(subprocess.check_output(['du', '-sh', '/content', os.path.expanduser('~/.cache/huggingface')], stderr=subprocess.STDOUT, text=True))\n"
        },
        {
            id: "clear_cache",
            label: _tr("清理模型缓存释放磁盘"),
            code: "import os, shutil\ncache_dir = os.path.expanduser('~/.cache/huggingface/hub')\nif os.path.exists(cache_dir):\n    shutil.rmtree(cache_dir, ignore_errors=True)\n    print('Cleared', cache_dir)\nelse:\n    print('No HuggingFace hub cache found')\n"
        }
    ];
}
var COLAB_SCRIPT_PRESETS = colabScriptPresets();

function computePortals() {
    return [
        {
            id: "colab",
            title: _tr("云端 GPU/TPU 工作台"),
            badge: "T4 / L4 / A100 / TPU",
            desc: _tr("网页端挂载免费 T4 GPU 或 Pro L4/A100/H100，也可与上方 CLI 会话无缝联动。"),
            url: "https://colab.research.google.com/"
        },
        {
            id: "colab_cli",
            title: _tr("算力 CLI 工具文档"),
            badge: "CLI Docs",
            desc: _tr("开源命令行云端算力工具，支持直接申请 GPU、执行脚本与文件同步。"),
            url: "https://github.com/googlecolab/google-colab-cli"
        },
        {
            id: "kaggle",
            title: _tr("扩展云端 Notebook 算力"),
            badge: _tr("每周 30h 2×T4 GPU"),
            desc: _tr("每周免费 30 小时双卡 Tesla T4 与 TPU v3-8 额外免费云端算力配额。"),
            url: "https://www.kaggle.com/code"
        },
        {
            id: "aistudio",
            title: _tr("云端 API Key 控制台"),
            badge: _tr("免费额度 / API Key"),
            desc: _tr("申请云端推理与视频生成 API Key，管理免费层与按量算力额度。"),
            url: "https://aistudio.google.com/apikey"
        },
        {
            id: "vertex",
            title: _tr("企业级云算力控制台"),
            badge: _tr("企业项目配额"),
            desc: _tr("使用企业云项目配额调用云端视频生成与大模型推理服务。"),
            url: "https://console.cloud.google.com/vertex-ai/studio"
        },
        {
            id: "billing",
            title: _tr("云端订阅与算力配额"),
            badge: "Compute Units",
            desc: _tr("查看当前云端账号的算力单元余额、订阅状态与硬件配额。"),
            url: "https://colab.research.google.com/signup"
        }
    ];
}
var COMPUTE_PORTALS = computePortals();

function cleanStr(s) { return String(s || "").trim(); }

function formatBytes(n) {
    var b = Number(n || 0);
    if (b <= 0) return "0 B";
    if (b < 1024) return b + " B";
    if (b < 1024 * 1024) return (b / 1024).toFixed(1) + " KB";
    return (b / (1024 * 1024)).toFixed(2) + " MB";
}

function vertexModelBaseUrl(cfg, modelId) {
    var region = cleanStr(cfg.vertexRegion) || "us-central1";
    var project = cleanStr(cfg.vertexProjectId);
    var host = region === "global" ? "aiplatform.googleapis.com" : (region + "-aiplatform.googleapis.com");
    return "https://" + host + "/v1/projects/" + encodeURIComponent(project) + "/locations/" + encodeURIComponent(region) + "/publishers/google/models/" + encodeURIComponent(modelId);
}

function authHeaders(cfg, includeJson) {
    var h = {};
    if (includeJson !== false) h["Content-Type"] = "application/json";
    if (cfg.provider === "vertex") {
        h["Authorization"] = "Bearer " + cleanStr(cfg.vertexAccessToken);
    } else {
        h["x-goog-api-key"] = cleanStr(cfg.apiKey);
    }
    return h;
}

function buildModelsListRequest(cfg) {
    if (cfg.provider === "vertex") {
        var region = cleanStr(cfg.vertexRegion) || "us-central1";
        var project = cleanStr(cfg.vertexProjectId);
        var host = region === "global" ? "aiplatform.googleapis.com" : (region + "-aiplatform.googleapis.com");
        return {
            method: "GET",
            url: "https://" + host + "/v1/projects/" + encodeURIComponent(project) + "/locations/" + encodeURIComponent(region) + "/models",
            headers: authHeaders(cfg, false),
            body: ""
        };
    }
    return {
        method: "GET",
        url: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100",
        headers: authHeaders(cfg, false),
        body: ""
    };
}

function buildGenerateContentRequest(cfg, modelId, messages, systemPrompt, opts) {
    opts = opts || ({});
    var contents = [];
    var src = Array.isArray(messages) ? messages : [];
    for (var i = 0; i < src.length; i++) {
        var m = src[i];
        if (!m || !m.text) continue;
        contents.push({
            role: m.role === "assistant" ? "model" : "user",
            parts: [{ text: String(m.text) }]
        });
    }
    var payload = {
        contents: contents,
        generationConfig: {
            temperature: Number(opts.temperature !== undefined ? opts.temperature : 0.7),
            maxOutputTokens: Math.max(128, Math.round(Number(opts.maxTokens || 4096)))
        }
    };
    if (cleanStr(systemPrompt).length > 0) {
        payload.systemInstruction = { parts: [{ text: cleanStr(systemPrompt) }] };
    }
    if (opts.useSearch) {
        payload.tools = [{ google_search: {} }];
    }
    var url = cfg.provider === "vertex"
        ? (vertexModelBaseUrl(cfg, modelId) + ":generateContent")
        : ("https://generativelanguage.googleapis.com/v1beta/models/" + encodeURIComponent(modelId) + ":generateContent");
    return { method: "POST", url: url, headers: authHeaders(cfg, true), body: JSON.stringify(payload) };
}

function extractModelReply(rawBody) {
    try {
        var doc = JSON.parse(String(rawBody || "{}"));
        if (doc.error) {
            return { ok: false, error: doc.error.message || JSON.stringify(doc.error) };
        }
        var cands = Array.isArray(doc.candidates) ? doc.candidates : [];
        if (cands.length === 0) {
            return { ok: false, error: _tr("模型未返回候选回复（可能触发安全策略或请求参数无效）") };
        }
        var parts = (cands[0].content && Array.isArray(cands[0].content.parts)) ? cands[0].content.parts : [];
        var texts = [];
        var thoughts = [];
        for (var i = 0; i < parts.length; i++) {
            if (parts[i].thought && parts[i].text) thoughts.push(String(parts[i].text));
            else if (parts[i].text) texts.push(String(parts[i].text));
        }
        return {
            ok: true,
            text: texts.join("\n").trim(),
            thoughts: thoughts.join("\n").trim(),
            finishReason: String(cands[0].finishReason || ""),
            usage: doc.usageMetadata || ({})
        };
    } catch (e) {
        return { ok: false, error: _tr("响应解析失败：") + String(e && e.message ? e.message : e) };
    }
}

function buildVideoSubmitRequest(cfg, input) {
    var modelId = cleanStr(input.modelId) || "veo-3.0-generate-preview";
    var instanceObj = { prompt: cleanStr(input.prompt) };
    if (cleanStr(input.imageBase64).length > 0) {
        instanceObj.image = {
            bytesBase64Encoded: cleanStr(input.imageBase64),
            mimeType: cleanStr(input.imageMime) || "image/png"
        };
    }
    var params = {
        aspectRatio: cleanStr(input.aspectRatio) || "16:9",
        durationSeconds: Number(input.durationSeconds || 8)
    };
    if (cleanStr(input.negativePrompt).length > 0) {
        params.negativePrompt = cleanStr(input.negativePrompt);
    }
    if (cleanStr(input.resolution).length > 0 && modelId.indexOf("veo-3") >= 0) {
        params.resolution = cleanStr(input.resolution);
    }
    var payload = { instances: [instanceObj], parameters: params };
    var url = cfg.provider === "vertex"
        ? (vertexModelBaseUrl(cfg, modelId) + ":predictLongRunning")
        : ("https://generativelanguage.googleapis.com/v1beta/models/" + encodeURIComponent(modelId) + ":predictLongRunning");
    return { method: "POST", url: url, headers: authHeaders(cfg, true), body: JSON.stringify(payload) };
}

function buildVideoPollRequest(cfg, job) {
    var opName = cleanStr(job.operationName);
    if (cfg.provider === "vertex") {
        return {
            method: "POST",
            url: vertexModelBaseUrl(cfg, cleanStr(job.modelId) || "veo-3.0-generate-001") + ":fetchPredictOperation",
            headers: authHeaders(cfg, true),
            body: JSON.stringify({ operationName: opName })
        };
    }
    return {
        method: "GET",
        url: "https://generativelanguage.googleapis.com/v1beta/" + opName.replace(/^\/+/, ""),
        headers: authHeaders(cfg, false),
        body: ""
    };
}

function extractVideoResult(rawBody) {
    try {
        var doc = JSON.parse(String(rawBody || "{}"));
        if (doc.error) return { done: true, ok: false, error: doc.error.message || JSON.stringify(doc.error) };
        if (!doc.done) return { done: false, ok: true };
        var resp = doc.response || ({});
        var videoUri = "";
        var videoBase64 = "";
        var mimeType = "video/mp4";
        var samples = (resp.generateVideoResponse && Array.isArray(resp.generateVideoResponse.generatedSamples))
            ? resp.generateVideoResponse.generatedSamples : [];
        if (samples.length > 0 && samples[0].video) {
            videoUri = cleanStr(samples[0].video.uri);
            videoBase64 = cleanStr(samples[0].video.bytesBase64Encoded);
            if (samples[0].video.mimeType) mimeType = String(samples[0].video.mimeType);
        }
        if (!videoUri && !videoBase64 && Array.isArray(resp.videos) && resp.videos.length > 0) {
            videoUri = cleanStr(resp.videos[0].gcsUri || resp.videos[0].uri);
            videoBase64 = cleanStr(resp.videos[0].bytesBase64Encoded);
            if (resp.videos[0].mimeType) mimeType = String(resp.videos[0].mimeType);
        }
        return {
            done: true,
            ok: Boolean(videoUri || videoBase64),
            videoUri: videoUri,
            videoBase64: videoBase64,
            mimeType: mimeType,
            error: (videoUri || videoBase64) ? "" : _tr("任务完成但未返回可下载的视频地址")
        };
    } catch (e) {
        return { done: false, ok: false, error: String(e && e.message ? e.message : e) };
    }
}

function buildColabNotebookJson(templateId) {
    var cells = [];
    function md(lines) { return { cell_type: "markdown", metadata: {}, source: lines }; }
    function code(lines) { return { cell_type: "code", execution_count: null, metadata: {}, outputs: [], source: lines }; }

    if (templateId === "llm") {
        cells.push(md([
            _tr("# MIPO 云端算力工坊 — 开源大模型 GPU 推理站（免 API Key）\n"),
            _tr("切换云端运行时为 T4 / L4 / A100 后依次运行下方单元。免费 T4 自动开启 4-bit NF4 量化防爆显存。\n")
        ]));
        cells.push(code(["!nvidia-smi\n", "!pip install -q --upgrade transformers accelerate bitsandbytes sentencepiece\n"]));
        cells.push(code([
            "import torch\n",
            "from transformers import AutoModelForCausalLM, AutoTokenizer, BitsAndBytesConfig\n",
            _tr("MODEL_ID = 'Qwen/Qwen2.5-7B-Instruct'  # 也可替换为 Qwen/Qwen2.5-3B-Instruct 或 deepseek-ai/DeepSeek-R1-Distill-Qwen-7B\n"),
            "cc_major = torch.cuda.get_device_capability(0)[0]\n",
            "compute_dtype = torch.bfloat16 if cc_major >= 8 else torch.float16\n",
            "bnb = BitsAndBytesConfig(load_in_4bit=True, bnb_4bit_quant_type='nf4', bnb_4bit_compute_dtype=compute_dtype, bnb_4bit_use_double_quant=True)\n",
            "tok = AutoTokenizer.from_pretrained(MODEL_ID)\n",
            "model = AutoModelForCausalLM.from_pretrained(MODEL_ID, device_map='auto', quantization_config=bnb)\n",
            _tr("prompt = tok.apply_chat_template([{'role': 'user', 'content': '用中文总结如何利用免费 T4 GPU 高效推理开源大模型'}], tokenize=False, add_generation_prompt=True)\n"),
            "inputs = tok(prompt, return_tensors='pt').to(model.device)\n",
            "out = model.generate(**inputs, max_new_tokens=512, temperature=0.7, do_sample=True)\n",
            "print(tok.decode(out[0][inputs['input_ids'].shape[-1]:], skip_special_tokens=True))\n"
        ]));
    } else if (templateId === "video") {
        cells.push(md([
            _tr("# MIPO 云端算力工坊 — 开源 AI 视频生成工作流（免 API Key）\n"),
            _tr("基于 Diffusers Wan2.1-T2V-1.3B，自动开启 CPU Offload 与 VAE Tiling，免费 T4 16GB 与 L4/A100 均可运行。\n")
        ]));
        cells.push(code(["!nvidia-smi\n", "!pip install -q --upgrade diffusers>=0.32.2 transformers accelerate ftfy sentencepiece imageio[ffmpeg]\n"]));
        cells.push(code([
            "import torch\n",
            "from diffusers import AutoencoderKLWan, WanPipeline\n",
            "from diffusers.utils import export_to_video\n",
            "MODEL_ID = 'Wan-AI/Wan2.1-T2V-1.3B-Diffusers'\n",
            "dtype = torch.bfloat16 if torch.cuda.get_device_capability(0)[0] >= 8 else torch.float16\n",
            "vae = AutoencoderKLWan.from_pretrained(MODEL_ID, subfolder='vae', torch_dtype=torch.float32)\n",
            "pipe = WanPipeline.from_pretrained(MODEL_ID, vae=vae, torch_dtype=dtype)\n",
            "pipe.enable_model_cpu_offload()\n",
            "pipe.vae.enable_tiling()\n",
            "frames = pipe(prompt='A futuristic neon city skyline in heavy rain, cinematic camera pan, 4k', height=480, width=832, num_frames=33, num_inference_steps=28, guidance_scale=5.0).frames[0]\n",
            "export_to_video(frames, 'mipo_colab_video.mp4', fps=16)\n",
            "print('Saved mipo_colab_video.mp4')\n"
        ]));
    } else {
        cells.push(md([_tr("# MIPO 云端算力工坊 — 云端视频与大模型批量 API 脚本\n")]));
        cells.push(code(["!pip install -q google-genai\n"]));
        cells.push(code([
            "import time\n",
            "from google import genai\n",
            "client = genai.Client(api_key='YOUR_GOOGLE_AI_STUDIO_API_KEY')\n",
            "op = client.models.generate_videos(model='veo-2.0-generate-001', prompt='Aerial drone shot over glowing alpine lake at sunrise')\n",
            "while not op.done:\n",
            "    time.sleep(8)\n",
            "    op = client.operations.get(op)\n",
            "video = op.response.generated_videos[0]\n",
            "client.files.download(file=video.video)\n",
            "video.video.save('veo_output.mp4')\n"
        ]));
    }
    return JSON.stringify({
        nbformat: 4,
        nbformat_minor: 5,
        metadata: { kernelspec: { display_name: "Python 3", language: "python", name: "python3" } },
        cells: cells
    }, null, 2) + "\n";
}
