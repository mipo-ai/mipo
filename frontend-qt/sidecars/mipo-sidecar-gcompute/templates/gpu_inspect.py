import json, os, platform, shutil, subprocess, sys
print('=== [MIPO] 检查 Colab 云端硬件规格 (CPU / GPU / 显存 / 内存 / 磁盘) ===', flush=True)
info = {
    'ok': True,
    'python': sys.version.split()[0],
    'cuda': False,
    'gpuName': '',
    'gpuCount': 0,
    'vramTotalGb': 0.0,
    'vramAllocatedGb': 0.0,
    'vramFreeGb': 0.0,
    'driverVersion': '',
    'tpuName': '',
    'cpuModel': '',
    'cpuCores': int(os.cpu_count() or 0),
    'ramTotalGb': 0.0,
    'ramAvailableGb': 0.0,
    'ramUsedGb': 0.0,
    'diskTotalGb': 0.0,
    'diskFreeGb': 0.0,
    'diskUsedGb': 0.0,
}
# 1. CPU model & logical core count
try:
    if os.path.exists('/proc/cpuinfo'):
        with open('/proc/cpuinfo', 'r', encoding='utf-8', errors='ignore') as f:
            for line in f:
                if line.lower().startswith('model name') and ':' in line:
                    info['cpuModel'] = ' '.join(line.split(':', 1)[1].strip().split())
                    break
    if not info['cpuModel']:
        info['cpuModel'] = platform.processor() or platform.machine() or 'Unknown CPU'
except Exception:
    pass
# 2. System RAM from /proc/meminfo
try:
    if os.path.exists('/proc/meminfo'):
        mem = {}
        with open('/proc/meminfo', 'r', encoding='utf-8', errors='ignore') as f:
            for line in f:
                parts = line.split()
                if len(parts) >= 2:
                    mem[parts[0].rstrip(':')] = int(parts[1])
        total_kb = mem.get('MemTotal', 0)
        avail_kb = mem.get('MemAvailable', mem.get('MemFree', 0))
        if total_kb > 0:
            info['ramTotalGb'] = round(total_kb / (1024 ** 2), 1)
            info['ramAvailableGb'] = round(avail_kb / (1024 ** 2), 1)
            info['ramUsedGb'] = round(max(0, total_kb - avail_kb) / (1024 ** 2), 1)
except Exception:
    pass
# 3. Disk usage
try:
    du = shutil.disk_usage('/content' if os.path.exists('/content') else '/')
    info['diskTotalGb'] = round(du.total / (1024 ** 3), 1)
    info['diskFreeGb'] = round(du.free / (1024 ** 3), 1)
    info['diskUsedGb'] = round(du.used / (1024 ** 3), 1)
except Exception:
    pass
# 4. Fast GPU & VRAM detection via nvidia-smi
try:
    q = subprocess.check_output([
        'nvidia-smi',
        '--query-gpu=name,memory.total,memory.used,memory.free,driver_version',
        '--format=csv,noheader,nounits'
    ], stderr=subprocess.STDOUT, text=True).strip()
    lines = [ln.strip() for ln in q.splitlines() if ln.strip()]
    if lines:
        cols = [c.strip() for c in lines[0].split(',')]
        info['cuda'] = True
        info['gpuCount'] = len(lines)
        info['gpuName'] = cols[0] if len(cols) > 0 else 'NVIDIA GPU'
        if len(cols) > 1:
            info['vramTotalGb'] = round(float(cols[1]) / 1024.0, 1)
        if len(cols) > 2:
            info['vramAllocatedGb'] = round(float(cols[2]) / 1024.0, 1)
        if len(cols) > 3:
            info['vramFreeGb'] = round(float(cols[3]) / 1024.0, 1)
        if len(cols) > 4:
            info['driverVersion'] = cols[4]
except Exception:
    pass
# 5. TPU environment detection
if not info['cuda']:
    tpu_env = os.environ.get('TPU_NAME') or os.environ.get('COLAB_TPU_ADDR') or os.environ.get('PJRT_DEVICE') or ''
    if tpu_env:
        info['tpuName'] = os.environ.get('TPU_ACCELERATOR_TYPE') or 'Google Cloud TPU'
# 6. Optional PyTorch supplement (compute capability & fallback GPU check)
try:
    import torch
    info['torch'] = torch.__version__
    if torch.cuda.is_available():
        props = torch.cuda.get_device_properties(0)
        info['cuda'] = True
        if not info['gpuName']:
            info['gpuName'] = props.name
        if info['gpuCount'] <= 0:
            info['gpuCount'] = int(torch.cuda.device_count() or 1)
        if info['vramTotalGb'] <= 0:
            info['vramTotalGb'] = round(props.total_memory / (1024 ** 3), 1)
        info['computeCapability'] = f'{props.major}.{props.minor}'
except Exception:
    pass
if not info['gpuName']:
    info['gpuName'] = info['tpuName'] if info['tpuName'] else 'CPU'
accel_desc = f"{info['gpuName']} ({info['vramTotalGb']} GB VRAM)" if info['cuda'] else (info['tpuName'] or 'CPU 运行时')
print(f"硬件规格 | 加速: {accel_desc} | CPU: {info['cpuModel']} ({info['cpuCores']} 核) | 内存: {info['ramTotalGb']} GB (可用 {info['ramAvailableGb']} GB) | 磁盘: 可用 {info['diskFreeGb']}/{info['diskTotalGb']} GB", flush=True)
print('__MIPO_RESULT_JSON_BEGIN__', flush=True)
print(json.dumps(info, ensure_ascii=False), flush=True)
print('__MIPO_RESULT_JSON_END__', flush=True)
