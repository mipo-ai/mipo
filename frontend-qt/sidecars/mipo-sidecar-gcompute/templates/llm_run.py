import base64, gc, importlib.util, json, os, re, subprocess, sys, threading, time
os.environ['HF_HUB_DISABLE_PROGRESS_BARS'] = '1'
os.environ['HF_XET_HIGH_PERFORMANCE'] = '1'
cfg = json.loads(base64.b64decode('__CFG_B64__').decode('utf-8'))
model_id = cfg['modelId']
quant_req = cfg.get('quantization', 'auto')
preload_only = bool(cfg.get('preloadOnly', False))
trust_rc = bool(cfg.get('trustRemoteCode', False))
t0 = time.time()

_LAST_TQDM_TS = 0.0

def _emit_progress(phase, percent, label, detail=''):
    try:
        payload = {'phase': phase, 'percent': round(float(percent), 1), 'label': str(label), 'detail': str(detail)}
        print('__MIPO_PROGRESS__:' + json.dumps(payload, ensure_ascii=False), flush=True)
    except Exception:
        pass

def _patch_streaming_tqdm():
    try:
        import tqdm, tqdm.std
        import tqdm.auto as _tauto
        class _MipoStreamTqdm(tqdm.std.tqdm):
            def __init__(self, *args, **kwargs):
                kwargs['disable'] = False
                kwargs['leave'] = False
                kwargs['file'] = open(os.devnull, 'w')
                self._mipo_last_ts = 0.0
                self._mipo_last_pct = -10.0
                self._mipo_start = time.time()
                super().__init__(*args, **kwargs)
            def update(self, n=1):
                res = super().update(n)
                self._mipo_report(False)
                return res
            def close(self):
                self._mipo_report(True)
                try:
                    if hasattr(self, 'fp') and self.fp and self.fp not in (sys.stdout, sys.stderr):
                        self.fp.close()
                except Exception:
                    pass
                super().close()
            def _mipo_report(self, final):
                global _LAST_TQDM_TS
                tot = self.total or 0
                cur = self.n or 0
                now = time.time()
                if tot > 0:
                    pct = min(100.0, cur * 100.0 / tot)
                    if not final and (now - self._mipo_last_ts) < 2.0 and (pct - self._mipo_last_pct) < 5.0:
                        return
                    self._mipo_last_ts = now
                    self._mipo_last_pct = pct
                    _LAST_TQDM_TS = now
                    desc = (self.desc or '处理中').strip().rstrip(':')
                    dt = max(0.1, now - self._mipo_start)
                    detail = f'{int(cur)}/{int(tot)} ({pct:.0f}%) · {dt:.0f}s'
                    print(f'[进度] {desc}: {detail}', flush=True)
                    _emit_progress('load', pct, desc, detail)
        _tauto.tqdm = _MipoStreamTqdm
        try:
            import tqdm.notebook as _tnb
            _tnb.tqdm = _MipoStreamTqdm
        except Exception:
            pass
    except Exception:
        pass

_patch_streaming_tqdm()

class _MipoRepoDownloadMonitor:
    def __init__(self, repo_id, token, has_cuda, vram_total):
        self.repo_id = repo_id
        self.token = token
        self.has_cuda = has_cuda
        self.vram_total = vram_total
        self.stop_ev = threading.Event()
        self.thread = None
        self.total_bytes = 0
        self.start_ts = time.time()
    def _dir_bytes(self, root_path):
        if not os.path.isdir(root_path):
            return 0
        total = 0
        try:
            for r_d, _, files in os.walk(root_path):
                for fn in files:
                    try:
                        total += os.lstat(os.path.join(r_d, fn)).st_size
                    except Exception:
                        pass
        except Exception:
            pass
        return total
    def _repo_blobs_bytes(self):
        hub_root = os.environ.get('HF_HUB_CACHE') or os.path.join(os.path.expanduser('~'), '.cache', 'huggingface', 'hub')
        repo_dir = os.path.join(hub_root, 'models--' + self.repo_id.replace('/', '--'))
        total = 0
        for sub in ('blobs', 'snapshots'):
            p = os.path.join(repo_dir, sub)
            if not os.path.isdir(p):
                continue
            try:
                for entry in os.scandir(p):
                    if entry.is_file(follow_symlinks=False):
                        total += entry.stat(follow_symlinks=False).st_size
            except Exception:
                pass
        return total
    def _xet_cache_bytes(self):
        xet_dir = os.environ.get('HF_XET_CACHE') or os.path.join(os.path.expanduser('~'), '.cache', 'huggingface', 'xet')
        return self._dir_bytes(xet_dir)
    def _rss_gb(self):
        try:
            with open('/proc/self/status', 'r', encoding='utf-8') as f:
                for line in f:
                    if line.startswith('VmRSS:'):
                        return int(line.split()[1]) / (1024 * 1024)
        except Exception:
            pass
        return 0.0
    def _run(self):
        try:
            from huggingface_hub import HfApi
            info = HfApi().model_info(self.repo_id, files_metadata=True, token=self.token, timeout=8)
            self.total_bytes = sum(getattr(s, 'size', 0) or 0 for s in (getattr(info, 'siblings', None) or []))
            if self.total_bytes > 0:
                print(f'[下载] 仓库 {self.repo_id} 总权重体积约 {self.total_bytes / (1024**3):.2f} GB', flush=True)
        except Exception:
            pass
        prev_blobs = self._repo_blobs_bytes()
        init_xet = self._xet_cache_bytes()
        prev_xet = init_xet
        prev_ts = time.time()
        last_vram = -1.0
        while not self.stop_ev.wait(2.5):
            now = time.time()
            cur_blobs = self._repo_blobs_bytes()
            cur_xet = self._xet_cache_bytes()
            dt = max(0.1, now - prev_ts)
            d_blobs = cur_blobs - prev_blobs
            d_xet = cur_xet - prev_xet
            elapsed = int(now - self.start_ts)
            if d_blobs > 256 * 1024 or d_xet > 256 * 1024:
                step_delta = max(d_blobs, d_xet)
                spd_mb = step_delta / dt / (1024 * 1024)
                eff_bytes = max(cur_blobs, cur_blobs + max(0, cur_xet - init_xet))
                if self.total_bytes > 0:
                    eff_bytes = min(eff_bytes, self.total_bytes)
                    cur_gb = eff_bytes / (1024 ** 3)
                    tot_gb = self.total_bytes / (1024 ** 3)
                    pct = min(99.5, eff_bytes * 100.0 / self.total_bytes)
                    detail = f'{cur_gb:.2f} / {tot_gb:.2f} GB ({pct:.1f}%) · {spd_mb:.0f} MB/s · {elapsed}s'
                    print(f'[下载进度] {detail}', flush=True)
                    _emit_progress('download', pct, '下载模型权重', detail)
                else:
                    cur_gb = eff_bytes / (1024 ** 3)
                    detail = f'已下载 {cur_gb:.2f} GB · {spd_mb:.0f} MB/s · {elapsed}s'
                    print(f'[下载进度] {detail}', flush=True)
                    _emit_progress('download', -1, '下载模型权重', detail)
            else:
                vram_gb = (torch.cuda.memory_allocated(0) / (1024 ** 3)) if self.has_cuda else 0.0
                rss_gb = self._rss_gb()
                if abs(vram_gb - last_vram) >= 0.3 or elapsed % 10 < 3:
                    last_vram = vram_gb
                    detail = f'显存 {vram_gb:.1f}/{self.vram_total:.1f} GB · 内存 {rss_gb:.1f} GB · {elapsed}s'
                    print(f'[加载状态] {detail}', flush=True)
                    if (now - _LAST_TQDM_TS) > 4.0:
                        _emit_progress('load', -1, '加载/量化模型权重', detail)
            prev_blobs = cur_blobs
            prev_xet = cur_xet
            prev_ts = now
    def __enter__(self):
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()
        return self
    def __exit__(self, *exc):
        self.stop_ev.set()
        if self.thread:
            self.thread.join(timeout=1.0)

def ensure_pkgs(pkgs):
    missing = [p for mod, p in pkgs if importlib.util.find_spec(mod) is None]
    if missing:
        print(f'[1/4] 安装缺失依赖: {" ".join(missing)} ...', flush=True)
        subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '--upgrade'] + missing)

need_bnb = quant_req in ('auto', '4bit')
req_pkgs = [('transformers', 'transformers>=4.46.0'), ('accelerate', 'accelerate'), ('sentencepiece', 'sentencepiece')]
if need_bnb:
    req_pkgs.append(('bitsandbytes', 'bitsandbytes'))
ensure_pkgs(req_pkgs)

import torch
import transformers as _tf_mod
_tf_mem_ver = getattr(_tf_mod, '__version__', 'unknown')
try:
    import importlib.metadata as _im
    _tf_disk_ver = _im.version('transformers')
except Exception:
    _tf_disk_ver = _tf_mem_ver
print(f'[1/4] 云端环境: torch {torch.__version__}, transformers {_tf_mem_ver}' + (f' (磁盘已安装 {_tf_disk_ver}，需重启内核生效)' if _tf_disk_ver != _tf_mem_ver else ''), flush=True)

has_cuda = torch.cuda.is_available()
gpu_name = torch.cuda.get_device_name(0) if has_cuda else 'CPU'
vram_total = round(torch.cuda.get_device_properties(0).total_memory / (1024 ** 3), 2) if has_cuda else 0.0
cc_major = torch.cuda.get_device_capability(0)[0] if has_cuda else 0
compute_dtype = torch.bfloat16 if (has_cuda and cc_major >= 8) else (torch.float16 if has_cuda else torch.float32)

lower_id = model_id.lower()
param_matches = re.findall(r'(?<![a-z0-9])(\d+(?:\.\d+)?)b(?![a-z0-9])', lower_id)
total_params_b = max((float(x) for x in param_matches), default=0.0)
is_small_model = (0.0 < total_params_b <= 4.5)
is_large_model = (total_params_b >= 10.0)
is_xl_model = (total_params_b >= 22.0)
if quant_req == '4bit':
    effective_quant = '4bit' if has_cuda else 'cpu'
elif quant_req == 'bf16':
    effective_quant = 'bf16'
    compute_dtype = torch.bfloat16 if has_cuda else torch.float32
elif quant_req == 'fp16':
    effective_quant = 'fp16'
    compute_dtype = torch.float16 if has_cuda else torch.float32
else:
    if not has_cuda:
        effective_quant = 'cpu'
    elif vram_total <= 18.0 and not is_small_model:
        effective_quant = '4bit'
    elif vram_total <= 28.0 and is_large_model:
        effective_quant = '4bit'
    elif vram_total <= 48.0 and is_xl_model:
        effective_quant = '4bit'
    else:
        effective_quant = 'bf16' if cc_major >= 8 else 'fp16'

cache = globals().setdefault('_MIPO_LLM_CACHE', {})
cache_key = f'{model_id}::{effective_quant}::rc={int(trust_rc)}::nm2'
hf_token = os.environ.get('HF_TOKEN') or None
load_sec = 0.0

if cache.get('key') != cache_key:
    if cache:
        print('[2/4] 释放上一个模型显存...', flush=True)
        cache.clear()
        gc.collect()
        if has_cuda:
            torch.cuda.empty_cache()
    if '_MIPO_PIPE_CACHE' in globals() and globals()['_MIPO_PIPE_CACHE']:
        globals()['_MIPO_PIPE_CACHE'].clear()
        gc.collect()
        if has_cuda:
            torch.cuda.empty_cache()
    print(f'[2/4] 正在加载模型 {model_id} (设备: {gpu_name}, 参数量: {total_params_b or "?"}B, 精度: {effective_quant}, 自定义代码: {"开" if trust_rc else "关"}) ... 首次加载需下载权重', flush=True)
    t_load = time.time()
    _PIP_ALIAS = {
        'cv2': 'opencv-python-headless',
        'PIL': 'Pillow',
        'yaml': 'PyYAML',
        'sklearn': 'scikit-learn',
        'bs4': 'beautifulsoup4',
        'flash_attn': 'flash-attn',
        'causal_conv1d': 'causal-conv1d',
        'mamba_ssm': 'mamba-ssm',
        'fla': 'flash-linear-attention',
    }
    def _extract_missing_pkgs(err_msg):
        pkgs = []
        m = re.search(r'not found in your environment:\s*([^\n.]+)', err_msg, re.I)
        if m:
            for tok in re.split(r'[,\s]+', m.group(1).strip()):
                tok = tok.strip("`'\"")
                if re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]{0,63}', tok):
                    pkgs.append(_PIP_ALIAS.get(tok, tok))
        if not pkgs:
            m2 = re.search(r'pip install\s+([A-Za-z0-9._\-\s]+)', err_msg)
            if m2:
                for tok in m2.group(1).split():
                    tok = tok.strip("`'\"")
                    if re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]{0,63}', tok):
                        pkgs.append(_PIP_ALIAS.get(tok, tok))
        if not pkgs:
            m3 = re.search(r"No module named ['\"]([A-Za-z0-9_.-]+)['\"]", err_msg)
            if m3:
                root_mod = m3.group(1).split('.')[0]
                if re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]{0,63}', root_mod):
                    pkgs.append(_PIP_ALIAS.get(root_mod, root_mod))
        return list(dict.fromkeys(pkgs))
    def _load_with_auto_deps(loader_fn):
        import importlib
        tried = set()
        for _ in range(4):
            try:
                return loader_fn()
            except (ImportError, ModuleNotFoundError) as _dep_err:
                pkgs = [p for p in _extract_missing_pkgs(str(_dep_err)) if p.lower() not in tried]
                if not pkgs:
                    raise
                tried.update(p.lower() for p in pkgs)
                print(f'[2/4] 检测到模型缺少云端依赖: {" ".join(pkgs)}，正在自动 pip install 并重试...', flush=True)
                subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q'] + pkgs)
                importlib.invalidate_caches()
            except (ValueError, KeyError) as _arch_err:
                _msg = str(_arch_err).lower()
                _unrec = (
                    'does not recognize this architecture' in _msg
                    or 'unrecognized configuration class' in _msg
                    or ('transformers' in _msg and 'not recognize' in _msg)
                    or ('model_type' in _msg and isinstance(_arch_err, KeyError))
                )
                if _unrec:
                    import transformers as _cur_tf
                    _mem_v = getattr(_cur_tf, '__version__', 'unknown')
                    print(f'[诊断] 当前 Colab 内核内存已加载 transformers.__version__ = {_mem_v}，磁盘版本 = {_tf_disk_ver}，暂不支持该模型架构。', flush=True)
                    if _tf_disk_ver != _mem_v:
                        print(f'[提示] 磁盘已安装较新版本 ({_tf_disk_ver})，但当前内核仍缓存旧版 ({_mem_v})，请在界面点击「重启内核并重试」。', flush=True)
                    else:
                        print('[提示] 请在界面直接点击「源码升级 Transformers 并重启内核」一键完成升级。', flush=True)
                raise
        return loader_fn()
    def _load_tokenizer():
        import transformers as _tf
        return _tf.AutoTokenizer.from_pretrained(model_id, token=hf_token, trust_remote_code=trust_rc)
    with _MipoRepoDownloadMonitor(model_id, hf_token, has_cuda, vram_total):
        tokenizer = _load_with_auto_deps(_load_tokenizer)
        def _load_model():
            import transformers as _tf
            load_kwargs = {'device_map': 'auto' if has_cuda else None, 'token': hf_token, 'low_cpu_mem_usage': True, 'trust_remote_code': trust_rc}
            if effective_quant == '4bit':
                need_offload = has_cuda and total_params_b >= 22.0 and vram_total <= 26.0
                bnb_kwargs = {
                    'load_in_4bit': True,
                    'bnb_4bit_quant_type': 'nf4',
                    'bnb_4bit_compute_dtype': compute_dtype,
                    'bnb_4bit_use_double_quant': True,
                }
                if need_offload:
                    import tempfile
                    bnb_kwargs['llm_int8_enable_fp32_cpu_offload'] = True
                    load_kwargs['offload_folder'] = tempfile.mkdtemp(prefix='mipo_offload_')
                    ram_avail_gb = 32.0
                    try:
                        with open('/proc/meminfo', 'r', encoding='utf-8') as _mf:
                            for _line in _mf:
                                if _line.startswith('MemAvailable:'):
                                    ram_avail_gb = int(_line.split()[1]) / (1024 * 1024)
                                    break
                    except Exception:
                        pass
                    vram_budget = max(4, int(vram_total - 2.5))
                    cpu_budget = max(8, int(ram_avail_gb - 6.0))
                    load_kwargs['max_memory'] = {0: f'{vram_budget}GiB', 'cpu': f'{cpu_budget}GiB'}
                load_kwargs['quantization_config'] = _tf.BitsAndBytesConfig(**bnb_kwargs)
            else:
                load_kwargs['torch_dtype'] = compute_dtype
            try:
                return _tf.AutoModelForCausalLM.from_pretrained(model_id, **load_kwargs)
            except ValueError as _load_err:
                if 'Unrecognized configuration class' in str(_load_err):
                    return _tf.AutoModelForImageTextToText.from_pretrained(model_id, **load_kwargs)
                raise
        model = _load_with_auto_deps(_load_model)
    _emit_progress('ready', 100.0, '模型加载完成', f'{model_id} ({effective_quant})')
    cache['key'] = cache_key
    cache['tokenizer'] = tokenizer
    cache['model'] = model
    load_sec = round(time.time() - t_load, 2)
    print(f'[2/4] 模型已常驻 Colab GPU 显存（加载耗时 {load_sec}s，后续对话将秒回）', flush=True)
else:
    tokenizer = cache['tokenizer']
    model = cache['model']
    print(f'[2/4] 命中常驻显存模型缓存: {model_id} ({effective_quant})', flush=True)

reply_text = ''
tokens_out = 0
gen_sec = 0.0
if not preload_only:
    print('[3/4] 正在 Colab GPU 上生成回复...', flush=True)
    t_gen = time.time()
    chat = []
    sys_prompt = (cfg.get('systemPrompt') or '').strip()
    if sys_prompt:
        chat.append({'role': 'system', 'content': sys_prompt})
    chat.extend(cfg.get('messages', []))
    if hasattr(tokenizer, 'apply_chat_template') and tokenizer.chat_template:
        prompt_str = tokenizer.apply_chat_template(chat, tokenize=False, add_generation_prompt=True)
    else:
        prompt_str = '\n'.join(f"{m['role']}: {m['content']}" for m in chat) + '\nassistant: '
    def _resolve_exec_device(_m):
        _dmap = getattr(_m, 'hf_device_map', None)
        if isinstance(_dmap, dict):
            for _v in _dmap.values():
                if isinstance(_v, int):
                    return torch.device(f'cuda:{_v}')
                if isinstance(_v, str) and _v not in ('disk', 'meta'):
                    return torch.device(_v)
        for _p in _m.parameters():
            if getattr(_p.device, 'type', '') != 'meta':
                return _p.device
        return torch.device('cuda:0' if has_cuda else 'cpu')
    inputs = tokenizer(prompt_str, return_tensors='pt')
    target_dev = _resolve_exec_device(model)
    inputs = {k: v.to(target_dev) for k, v in inputs.items()}
    temp = float(cfg.get('temperature', 0.7))
    max_new = int(cfg.get('maxNewTokens', 1024))
    gen_kwargs = {'max_new_tokens': max_new, 'do_sample': temp > 0.05}
    if temp > 0.05:
        gen_kwargs['temperature'] = temp
        gen_kwargs['top_p'] = 0.9
    if tokenizer.eos_token_id is not None:
        gen_kwargs['pad_token_id'] = tokenizer.pad_token_id if tokenizer.pad_token_id is not None else tokenizer.eos_token_id
    _orig_get_param_dev = None
    _mu_mod = None
    if getattr(getattr(model, 'device', None), 'type', '') == 'meta':
        try:
            import transformers.modeling_utils as _mu_mod
            _orig_get_param_dev = getattr(_mu_mod, 'get_parameter_device', None)
            if callable(_orig_get_param_dev):
                def _safe_get_param_dev(_mod, _orig=_orig_get_param_dev, _fallback=target_dev):
                    _d = _orig(_mod)
                    return _fallback if getattr(_d, 'type', '') == 'meta' else _d
                _mu_mod.get_parameter_device = _safe_get_param_dev
        except Exception:
            _orig_get_param_dev = None
    try:
        with torch.inference_mode():
            output_ids = model.generate(**inputs, **gen_kwargs)
    finally:
        if _mu_mod is not None and _orig_get_param_dev is not None:
            _mu_mod.get_parameter_device = _orig_get_param_dev
    new_ids = output_ids[0][inputs['input_ids'].shape[-1]:]
    tokens_out = int(new_ids.shape[-1])
    reply_text = tokenizer.decode(new_ids, skip_special_tokens=True).strip()
    gen_sec = round(time.time() - t_gen, 2)
    print(f'[4/4] 生成完成: {tokens_out} tokens, 耗时 {gen_sec}s', flush=True)
else:
    reply_text = f'模型 {model_id} 已成功预加载到 {gpu_name} ({effective_quant})'

vram_alloc = round(torch.cuda.memory_allocated(0) / (1024 ** 3), 2) if has_cuda else 0.0
res = {
    'ok': True,
    'reply': reply_text,
    'modelId': model_id,
    'gpuName': gpu_name,
    'quantMode': effective_quant,
    'vramAllocatedGb': vram_alloc,
    'vramTotalGb': vram_total,
    'loadSec': load_sec,
    'genSec': gen_sec,
    'tokensOut': tokens_out,
    'totalSec': round(time.time() - t0, 2),
    'preloadOnly': preload_only,
}
print('__MIPO_RESULT_JSON_BEGIN__', flush=True)
print(json.dumps(res, ensure_ascii=False), flush=True)
print('__MIPO_RESULT_JSON_END__', flush=True)
