import base64, gc, importlib.util, json, os, subprocess, sys, threading, time
os.environ['HF_HUB_DISABLE_PROGRESS_BARS'] = '1'
os.environ['HF_XET_HIGH_PERFORMANCE'] = '1'
cfg = json.loads(base64.b64decode('__CFG_B64__').decode('utf-8'))
preset = cfg['presetId']
out_path = cfg['remoteOutputPath']
os.makedirs(os.path.dirname(out_path), exist_ok=True)
t0 = time.time()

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
                tot = self.total or 0
                cur = self.n or 0
                now = time.time()
                if tot > 0:
                    pct = min(100.0, cur * 100.0 / tot)
                    if not final and (now - self._mipo_last_ts) < 2.0 and (pct - self._mipo_last_pct) < 5.0:
                        return
                    self._mipo_last_ts = now
                    self._mipo_last_pct = pct
                    desc = (self.desc or '生成中').strip().rstrip(':')
                    dt = max(0.1, now - self._mipo_start)
                    detail = f'{int(cur)}/{int(tot)} ({pct:.0f}%) · {dt:.0f}s'
                    print(f'[进度] {desc}: {detail}', flush=True)
                    _emit_progress('generate', pct, desc, detail)
        _tauto.tqdm = _MipoStreamTqdm
        try:
            import tqdm.notebook as _tnb
            _tnb.tqdm = _MipoStreamTqdm
        except Exception:
            pass
    except Exception:
        pass

_patch_streaming_tqdm()

def ensure_pkgs(pkgs):
    missing = [pkg for mod, pkg in pkgs if importlib.util.find_spec(mod) is None]
    if missing:
        print(f'[1/4] 安装缺失推理依赖: {" ".join(missing)} ...', flush=True)
        subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '--upgrade'] + missing)

ensure_pkgs([
    ('diffusers', 'diffusers>=0.32.2'),
    ('transformers', 'transformers>=4.46.0'),
    ('accelerate', 'accelerate'),
    ('sentencepiece', 'sentencepiece'),
    ('ftfy', 'ftfy'),
    ('imageio', 'imageio[ffmpeg]'),
])

import torch
from diffusers.utils import export_to_video, load_image

if not torch.cuda.is_available():
    raise RuntimeError('当前 Colab 会话没有可用的 CUDA GPU，请先新建 T4 / L4 / A100 GPU 会话')

gpu_name = torch.cuda.get_device_name(0)
vram_total = round(torch.cuda.get_device_properties(0).total_memory / (1024 ** 3), 2)
cc_major = torch.cuda.get_device_capability(0)[0]
dtype = torch.bfloat16 if cc_major >= 8 else torch.float16
hf_token = os.environ.get('HF_TOKEN') or None
print(f'[1/4] 检测到云端 GPU: {gpu_name} ({vram_total} GB VRAM, dtype={dtype})', flush=True)

model_map = {
    'wan21-1.3b': 'Wan-AI/Wan2.1-T2V-1.3B-Diffusers',
    'ltx-video': 'Lightricks/LTX-Video',
    'cogvideox-2b': 'THUDM/CogVideoX-2b',
    'svd-xt': 'stabilityai/stable-video-diffusion-img2vid-xt',
    'sdxl-turbo': 'stabilityai/sdxl-turbo',
}
model_id = cfg['customModelId'] if (preset == 'custom' and cfg['customModelId']) else model_map.get(preset, 'Wan-AI/Wan2.1-T2V-1.3B-Diffusers')
ref_path = cfg.get('remoteRefPath') or ''
is_i2v = (preset == 'svd-xt') or (preset == 'ltx-video' and bool(ref_path))
cache_key = f'{preset}::{model_id}::{"i2v" if is_i2v else "base"}'

if '_MIPO_LLM_CACHE' in globals() and globals()['_MIPO_LLM_CACHE']:
    globals()['_MIPO_LLM_CACHE'].clear()
    gc.collect()
    torch.cuda.empty_cache()

cache = globals().setdefault('_MIPO_PIPE_CACHE', {})
if cache.get('key') != cache_key:
    if cache:
        cache.clear()
        gc.collect()
        torch.cuda.empty_cache()
    print(f'[2/4] 正在加载模型 {model_id}（首次需下载权重到 Colab 磁盘）...', flush=True)
    _dl_stop = threading.Event()
    def _watch_media_dl():
        total_b = 0
        try:
            from huggingface_hub import HfApi
            info = HfApi().model_info(model_id, files_metadata=True, token=hf_token, timeout=8)
            total_b = sum(getattr(s, 'size', 0) or 0 for s in (getattr(info, 'siblings', None) or []))
            if total_b > 0:
                print(f'[下载] 仓库 {model_id} 总权重体积约 {total_b / (1024**3):.2f} GB', flush=True)
        except Exception:
            pass
        hub_root = os.environ.get('HF_HUB_CACHE') or os.path.join(os.path.expanduser('~'), '.cache', 'huggingface', 'hub')
        repo_dir = os.path.join(hub_root, 'models--' + model_id.replace('/', '--'))
        xet_dir = os.environ.get('HF_XET_CACHE') or os.path.join(os.path.expanduser('~'), '.cache', 'huggingface', 'xet')
        def _cur_b():
            s = 0
            for sub in ('blobs', 'snapshots'):
                p = os.path.join(repo_dir, sub)
                if os.path.isdir(p):
                    try:
                        for e in os.scandir(p):
                            if e.is_file(follow_symlinks=False):
                                s += e.stat(follow_symlinks=False).st_size
                    except Exception:
                        pass
            return s
        def _cur_xet():
            if not os.path.isdir(xet_dir):
                return 0
            s = 0
            try:
                for rd, _, files in os.walk(xet_dir):
                    for fn in files:
                        try:
                            s += os.lstat(os.path.join(rd, fn)).st_size
                        except Exception:
                            pass
            except Exception:
                pass
            return s
        pb = _cur_b()
        ix = _cur_xet()
        px = ix
        pt = time.time()
        st_t = pt
        while not _dl_stop.wait(2.5):
            nt = time.time()
            cb = _cur_b()
            cx = _cur_xet()
            db = cb - pb
            dx = cx - px
            if db > 256 * 1024 or dx > 256 * 1024:
                spd = max(db, dx) / max(0.1, nt - pt) / (1024 * 1024)
                el = int(nt - st_t)
                eff = max(cb, cb + max(0, cx - ix))
                if total_b > 0:
                    eff = min(eff, total_b)
                    pct = min(99.5, eff * 100.0 / total_b)
                    detail = f'{eff/(1024**3):.2f} / {total_b/(1024**3):.2f} GB ({pct:.1f}%) · {spd:.0f} MB/s · {el}s'
                    print(f'[下载进度] {detail}', flush=True)
                    _emit_progress('download', pct, '下载模型权重', detail)
                else:
                    detail = f'已下载 {eff/(1024**3):.2f} GB · {spd:.0f} MB/s · {el}s'
                    print(f'[下载进度] {detail}', flush=True)
                    _emit_progress('download', -1, '下载模型权重', detail)
            pb = cb
            px = cx
            pt = nt
    _dl_thr = threading.Thread(target=_watch_media_dl, daemon=True)
    _dl_thr.start()
    try:
        if preset == 'wan21-1.3b':
            from diffusers import AutoencoderKLWan, WanPipeline
            vae = AutoencoderKLWan.from_pretrained(model_id, subfolder='vae', torch_dtype=torch.float32, token=hf_token)
            pipe = WanPipeline.from_pretrained(model_id, vae=vae, torch_dtype=dtype, token=hf_token)
            pipe.enable_model_cpu_offload()
            if hasattr(pipe, 'vae') and hasattr(pipe.vae, 'enable_tiling'):
                pipe.vae.enable_tiling()
        elif preset == 'ltx-video':
            if is_i2v:
                from diffusers import LTXImageToVideoPipeline
                pipe = LTXImageToVideoPipeline.from_pretrained(model_id, torch_dtype=dtype, token=hf_token)
            else:
                from diffusers import LTXPipeline
                pipe = LTXPipeline.from_pretrained(model_id, torch_dtype=dtype, token=hf_token)
            pipe.enable_model_cpu_offload()
            if hasattr(pipe, 'vae') and hasattr(pipe.vae, 'enable_tiling'):
                pipe.vae.enable_tiling()
        elif preset == 'cogvideox-2b':
            from diffusers import CogVideoXPipeline
            pipe = CogVideoXPipeline.from_pretrained(model_id, torch_dtype=torch.float16, token=hf_token)
            pipe.enable_model_cpu_offload()
            pipe.vae.enable_slicing()
            pipe.vae.enable_tiling()
        elif preset == 'svd-xt':
            from diffusers import StableVideoDiffusionPipeline
            pipe = StableVideoDiffusionPipeline.from_pretrained(model_id, torch_dtype=torch.float16, variant='fp16', token=hf_token)
            pipe.enable_model_cpu_offload()
        elif preset == 'sdxl-turbo':
            from diffusers import AutoPipelineForText2Image
            pipe = AutoPipelineForText2Image.from_pretrained(model_id, torch_dtype=torch.float16, variant='fp16', token=hf_token)
            pipe.to('cuda')
        else:
            import inspect, re as _re
            trust_rc = bool(cfg.get('trustRemoteCode', False))
            def _detect_modular(repo_id, tok):
                try:
                    from huggingface_hub import hf_hub_download
                    for fname in ('modular_model_index.json', 'model_index.json'):
                        try:
                            fp = hf_hub_download(repo_id, fname, token=tok)
                            with open(fp, 'r', encoding='utf-8') as f:
                                idx = json.load(f)
                            cname = str(idx.get('_class_name', ''))
                            if fname == 'modular_model_index.json' or 'modular' in cname.lower() or 'blocks' in idx:
                                return True, cname, idx
                            return False, cname, idx
                        except Exception:
                            continue
                except Exception:
                    pass
                return False, '', {}
            def _load_custom_with_auto_deps(fn):
                tried = set()
                for _ in range(4):
                    try:
                        return fn()
                    except (ImportError, ModuleNotFoundError) as e:
                        msg = str(e)
                        pkgs = []
                        m = _re.search(r"No module named ['\"]([A-Za-z0-9_.-]+)['\"]", msg)
                        if m:
                            pkgs.append(m.group(1).split('.')[0])
                        m2 = _re.search(r"not found in your environment:\s*([^\.\n]+)", msg, _re.I)
                        if m2:
                            for p in _re.split(r"[,\s]+", m2.group(1).strip()):
                                if p and _re.match(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$", p):
                                    pkgs.append(p)
                        alias = {'cv2': 'opencv-python-headless', 'PIL': 'pillow', 'yaml': 'pyyaml', 'skimage': 'scikit-image', 'einops': 'einops', 'soundfile': 'soundfile', 'scipy': 'scipy'}
                        to_install = [alias.get(p, p) for p in dict.fromkeys(pkgs) if p not in tried]
                        if not to_install:
                            raise
                        tried.update(pkgs)
                        print(f'[2/4] 自动补装自定义模型依赖: {" ".join(to_install)} ...', flush=True)
                        subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '--upgrade'] + to_install)
                return fn()
            def _load_modular():
                import diffusers as _df
                if not hasattr(_df, 'ModularPipeline'):
                    print('[2/4] 当前 diffusers 版本暂不含 ModularPipeline，正在升级最新 diffusers...', flush=True)
                    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', '--upgrade', 'git+https://github.com/huggingface/diffusers.git'])
                    raise RuntimeError('已升级最新 diffusers 以支持 ModularPipeline，请点击顶部「↻ 重启内核」使新版 diffusers 生效后重试。')
                from diffusers import ModularPipeline
                mgr = None
                if hasattr(_df, 'ComponentsManager'):
                    try:
                        mgr = _df.ComponentsManager()
                        if hasattr(mgr, 'enable_auto_cpu_offload'):
                            mgr.enable_auto_cpu_offload(device='cuda')
                    except Exception:
                        mgr = None
                fp_kwargs = {'token': hf_token, 'trust_remote_code': trust_rc}
                try:
                    sig_fp = inspect.signature(ModularPipeline.from_pretrained)
                    if mgr is not None and ('components_manager' in sig_fp.parameters or any(p.kind == inspect.Parameter.VAR_KEYWORD for p in sig_fp.parameters.values())):
                        fp_kwargs['components_manager'] = mgr
                except Exception:
                    pass
                print(f'[2/4] 检测到 Diffusers ModularPipeline 架构，使用 ModularPipeline 加载 {model_id} ...', flush=True)
                mp = ModularPipeline.from_pretrained(model_id, **fp_kwargs)
                if hasattr(mp, 'load_components'):
                    lc_kwargs = {}
                    try:
                        sig_lc = inspect.signature(mp.load_components)
                        has_vk = any(p.kind == inspect.Parameter.VAR_KEYWORD for p in sig_lc.parameters.values())
                        if 'dtype' in sig_lc.parameters or has_vk:
                            lc_kwargs['dtype'] = dtype
                        elif 'torch_dtype' in sig_lc.parameters:
                            lc_kwargs['torch_dtype'] = dtype
                        if 'workflow' in sig_lc.parameters:
                            wf_map = getattr(mp, 'workflows', None) or {}
                            if isinstance(wf_map, dict) and wf_map:
                                if ref_path and 'fl2va' in wf_map:
                                    lc_kwargs['workflow'] = 'fl2va'
                                elif 't2va' in wf_map:
                                    lc_kwargs['workflow'] = 't2va'
                    except Exception:
                        lc_kwargs = {'dtype': dtype}
                    mp.load_components(**lc_kwargs)
                return mp
            is_mod, mod_cls, _mod_idx = _detect_modular(model_id, hf_token)
            if is_mod:
                pipe = _load_custom_with_auto_deps(_load_modular)
            else:
                from diffusers import DiffusionPipeline
                try:
                    pipe = _load_custom_with_auto_deps(
                        lambda: DiffusionPipeline.from_pretrained(model_id, torch_dtype=dtype, token=hf_token, trust_remote_code=trust_rc)
                    )
                    if hasattr(pipe, 'enable_model_cpu_offload'):
                        pipe.enable_model_cpu_offload()
                    elif hasattr(pipe, 'to'):
                        pipe.to('cuda')
                except AttributeError as _ae:
                    if '_is_onnx' in str(_ae) or 'ModularPipeline' in str(_ae):
                        pipe = _load_custom_with_auto_deps(_load_modular)
                    else:
                        raise
    finally:
        _dl_stop.set()
        _dl_thr.join(timeout=1.0)
    cache['key'] = cache_key
    cache['pipe'] = pipe
    print('[2/4] 模型加载完成并已缓存到当前会话内核', flush=True)
else:
    pipe = cache['pipe']
    print(f'[2/4] 复用已缓存的 Diffusers 管线: {model_id}', flush=True)

seed = int(cfg.get('seed', -1))
if seed < 0:
    seed = int(time.time()) % 2147483647
generator = torch.Generator(device='cpu').manual_seed(seed)
w = max(256, (int(cfg['width']) // 32) * 32)
h = max(256, (int(cfg['height']) // 32) * 32)
num_frames = int(cfg['numFrames'])
fps = int(cfg['fps'])
steps = int(cfg['steps'])
guidance = float(cfg['guidanceScale'])
prompt = cfg['prompt']
neg = cfg.get('negativePrompt') or ''

print(f'[3/4] 开始在 {gpu_name} 上生成 ({w}x{h}, frames={num_frames}, steps={steps}, seed={seed}) ...', flush=True)
kind = 'video'
poster_img = None
def to_pil(frame):
    from PIL import Image
    if isinstance(frame, Image.Image):
        return frame.convert('RGB')
    import numpy as np
    arr = np.asarray(frame)
    if arr.dtype != np.uint8:
        arr = (np.clip(arr, 0, 1) * 255).astype(np.uint8) if arr.max() <= 1.0 else np.clip(arr, 0, 255).astype(np.uint8)
    return Image.fromarray(arr).convert('RGB')
def encode_poster_b64(img_obj):
    if img_obj is None:
        return ''
    try:
        import io
        p = img_obj.copy()
        p.thumbnail((640, 640))
        buf = io.BytesIO()
        p.save(buf, format='JPEG', quality=82, optimize=True)
        return base64.b64encode(buf.getvalue()).decode('ascii')
    except Exception:
        return ''
def ensure_h264_faststart(mp4_path):
    import shutil
    ff = shutil.which('ffmpeg')
    if not ff or not os.path.exists(mp4_path):
        return
    tmp_mp4 = mp4_path + '.h264.mp4'
    try:
        subprocess.run([ff, '-y', '-i', mp4_path, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '192k', '-movflags', '+faststart', '-preset', 'veryfast', '-crf', '21', tmp_mp4], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if os.path.exists(tmp_mp4) and os.path.getsize(tmp_mp4) > 0:
            os.replace(tmp_mp4, mp4_path)
    except Exception:
        if os.path.exists(tmp_mp4):
            os.remove(tmp_mp4)
if preset == 'sdxl-turbo':
    kind = 'image'
    img = pipe(prompt=prompt, num_inference_steps=max(1, min(steps, 8)), guidance_scale=0.0, width=w, height=h, generator=generator).images[0]
    img.save(out_path)
    poster_img = to_pil(img)
elif preset == 'svd-xt':
    if not ref_path or not os.path.exists(ref_path):
        raise RuntimeError('Stable Video Diffusion (I2V) 需要先上传首帧参考图片')
    init_img = load_image(ref_path).convert('RGB')
    target_w, target_h = (576, 320) if vram_total <= 18.0 else (1024, 576)
    init_img = init_img.resize((target_w, target_h))
    frames = pipe(init_img, decode_chunk_size=4, num_frames=min(num_frames, 25), num_inference_steps=steps, generator=generator).frames[0]
    export_to_video(frames, out_path, fps=fps)
    ensure_h264_faststart(out_path)
    if len(frames) > 0:
        poster_img = to_pil(frames[len(frames) // 2])
elif preset == 'ltx-video':
    nf = max(9, ((num_frames - 1) // 8) * 8 + 1)
    if is_i2v:
        init_img = load_image(ref_path).convert('RGB').resize((w, h))
        frames = pipe(image=init_img, prompt=prompt, negative_prompt=neg, width=w, height=h, num_frames=nf, num_inference_steps=steps, guidance_scale=guidance, generator=generator).frames[0]
    else:
        frames = pipe(prompt=prompt, negative_prompt=neg, width=w, height=h, num_frames=nf, num_inference_steps=steps, guidance_scale=guidance, generator=generator).frames[0]
    export_to_video(frames, out_path, fps=fps)
    ensure_h264_faststart(out_path)
    if len(frames) > 0:
        poster_img = to_pil(frames[len(frames) // 2])
elif preset == 'wan21-1.3b':
    nf = max(17, ((num_frames - 1) // 4) * 4 + 1)
    frames = pipe(prompt=prompt, negative_prompt=neg, height=h, width=w, num_frames=nf, num_inference_steps=steps, guidance_scale=guidance, generator=generator).frames[0]
    export_to_video(frames, out_path, fps=fps)
    ensure_h264_faststart(out_path)
    if len(frames) > 0:
        poster_img = to_pil(frames[len(frames) // 2])
elif preset == 'cogvideox-2b':
    frames = pipe(prompt=prompt, num_videos_per_prompt=1, num_inference_steps=steps, num_frames=min(num_frames, 49), guidance_scale=guidance, generator=generator).frames[0]
    export_to_video(frames, out_path, fps=fps)
    ensure_h264_faststart(out_path)
    if len(frames) > 0:
        poster_img = to_pil(frames[len(frames) // 2])
else:
    import inspect, shutil
    is_modular_pipe = 'modular' in type(pipe).__name__.lower() or hasattr(pipe, 'load_components')
    call_kwargs = {'prompt': prompt}
    accepted = set()
    has_varkw = False
    try:
        in_names = getattr(pipe, 'input_names', None)
        if in_names:
            accepted.update(str(x) for x in in_names)
        sig = inspect.signature(pipe.__call__)
        for pname, pval in sig.parameters.items():
            accepted.add(pname)
            if pval.kind == inspect.Parameter.VAR_KEYWORD:
                has_varkw = True
    except Exception:
        has_varkw = True
    def _can_pass(k):
        return (k in accepted) or (not is_modular_pipe and has_varkw)
    if _can_pass('num_inference_steps'):
        call_kwargs['num_inference_steps'] = steps
    if _can_pass('num_frames'):
        call_kwargs['num_frames'] = num_frames
    if _can_pass('width') and _can_pass('height'):
        call_kwargs['width'] = w
        call_kwargs['height'] = h
    if neg and _can_pass('negative_prompt'):
        call_kwargs['negative_prompt'] = neg
    if _can_pass('guidance_scale'):
        call_kwargs['guidance_scale'] = guidance
    if _can_pass('generator'):
        call_kwargs['generator'] = generator
    if ref_path and os.path.exists(ref_path):
        _ref_img = load_image(ref_path).convert('RGB')
        if _can_pass('image'):
            call_kwargs['image'] = _ref_img
        elif _can_pass('first_frame'):
            call_kwargs['first_frame'] = _ref_img
    if is_modular_pipe and ('output' in accepted or has_varkw):
        out_names = [str(x) for x in (getattr(pipe, 'output_names', None) or [])]
        want_out = [k for k in ('videos', 'frames', 'images', 'audio', 'sampling_rate') if (not out_names or k in out_names)]
        if want_out:
            call_kwargs['output'] = want_out
    result = pipe(**call_kwargs)
    def _extract_field(obj, key):
        if obj is None:
            return None
        if isinstance(obj, dict):
            return obj.get(key)
        if hasattr(obj, 'get'):
            try:
                v = obj.get(key)
                if v is not None:
                    return v
            except Exception:
                pass
        return getattr(obj, key, None)
    def _frames_list(v):
        if v is None:
            return None
        if isinstance(v, (list, tuple)):
            if len(v) == 0:
                return None
            if isinstance(v[0], (list, tuple)) or (hasattr(v[0], 'ndim') and getattr(v[0], 'ndim', 0) >= 4):
                return v[0]
            return v
        if hasattr(v, 'ndim'):
            arr = v.detach().cpu().numpy() if hasattr(v, 'detach') else v
            if arr.ndim == 5:
                arr = arr[0]
            if arr.ndim == 4 and arr.shape[1] in (1, 3, 4) and arr.shape[-1] not in (1, 3, 4):
                arr = arr.transpose(0, 2, 3, 1)
            return [to_pil(arr[i]) for i in range(arr.shape[0])]
        return None
    raw_vid = _extract_field(result, 'videos')
    if raw_vid is None:
        raw_vid = _extract_field(result, 'frames')
    raw_audio = _extract_field(result, 'audio')
    raw_sr = _extract_field(result, 'sampling_rate')
    if isinstance(raw_sr, (list, tuple)) and len(raw_sr) > 0:
        raw_sr = raw_sr[0]
    raw_imgs = _extract_field(result, 'images')
    vid_frames = _frames_list(raw_vid)
    if vid_frames is not None and len(vid_frames) > 0:
        aud0 = raw_audio[0] if isinstance(raw_audio, (list, tuple)) and len(raw_audio) > 0 else raw_audio
        if hasattr(aud0, 'ndim') and getattr(aud0, 'ndim', 0) >= 3:
            aud0 = aud0[0]
        encoded = False
        if aud0 is not None:
            try:
                from diffusers.utils.export_utils import encode_video
                sr_val = int(raw_sr) if raw_sr else 24000
                vid_for_enc = raw_vid[0] if isinstance(raw_vid, (list, tuple)) else raw_vid
                encode_video(vid_for_enc, fps=fps, output_path=out_path, audio=aud0, audio_sample_rate=sr_val)
                encoded = os.path.exists(out_path) and os.path.getsize(out_path) > 0
            except Exception as _ev_err:
                print(f'[警告] encode_video 合成音视频回退到 ffmpeg: {_ev_err}', flush=True)
        if not encoded:
            pil_frames = [to_pil(f) for f in vid_frames]
            export_to_video(pil_frames, out_path, fps=fps)
            if aud0 is not None and shutil.which('ffmpeg'):
                try:
                    import numpy as np
                    a_np = aud0.detach().cpu().float().numpy() if hasattr(aud0, 'detach') else np.asarray(aud0, dtype=np.float32)
                    if a_np.ndim == 2 and a_np.shape[0] <= 2 and a_np.shape[1] > a_np.shape[0]:
                        a_np = a_np.T
                    a_int16 = (np.clip(a_np, -1.0, 1.0) * 32767.0).astype(np.int16)
                    wav_tmp = out_path + '.tmp.wav'
                    mux_tmp = out_path + '.mux.mp4'
                    sr_val = int(raw_sr) if raw_sr else 24000
                    try:
                        from scipy.io import wavfile
                        wavfile.write(wav_tmp, sr_val, a_int16)
                    except Exception:
                        import wave
                        ch = 1 if a_int16.ndim == 1 else a_int16.shape[1]
                        with wave.open(wav_tmp, 'wb') as wf:
                            wf.setnchannels(ch); wf.setsampwidth(2); wf.setframerate(sr_val); wf.writeframes(a_int16.tobytes())
                    subprocess.run([shutil.which('ffmpeg'), '-y', '-i', out_path, '-i', wav_tmp, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '192k', '-shortest', '-movflags', '+faststart', mux_tmp], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    if os.path.exists(mux_tmp) and os.path.getsize(mux_tmp) > 0:
                        os.replace(mux_tmp, out_path)
                    if os.path.exists(wav_tmp):
                        os.remove(wav_tmp)
                except Exception as _mux_err:
                    print(f'[警告] 音频合流失败（已保留无声视频）: {_mux_err}', flush=True)
        ensure_h264_faststart(out_path)
        poster_img = to_pil(vid_frames[len(vid_frames) // 2])
    elif raw_imgs is not None and len(raw_imgs) > 0:
        kind = 'image'
        if out_path.endswith('.mp4'):
            out_path = out_path[:-4] + '.png'
        img0 = to_pil(raw_imgs[0])
        img0.save(out_path)
        poster_img = img0
    else:
        raise RuntimeError('自定义模型未返回 videos / frames / images 输出')

size_bytes = os.path.getsize(out_path) if os.path.exists(out_path) else 0
elapsed = round(time.time() - t0, 2)
poster_b64 = encode_poster_b64(poster_img)
print(f'[4/4] 已在云端生成文件: {out_path} ({round(size_bytes / 1024, 1)} KB, 耗时 {elapsed}s)', flush=True)
res = {
    'ok': True,
    'kind': kind,
    'modelId': model_id,
    'remotePath': out_path,
    'fileSizeBytes': size_bytes,
    'gpuName': gpu_name,
    'seed': seed,
    'width': w,
    'height': h,
    'fps': fps,
    'numFrames': num_frames,
    'elapsedSec': elapsed,
    'posterBase64': poster_b64,
}
print('__MIPO_RESULT_JSON_BEGIN__', flush=True)
print(json.dumps(res, ensure_ascii=False), flush=True)
print('__MIPO_RESULT_JSON_END__', flush=True)
