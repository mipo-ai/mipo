import gc, json
freed = []
for key in ('_MIPO_LLM_CACHE', '_MIPO_PIPE_CACHE'):
    if key in globals() and globals()[key]:
        freed.append(key)
        globals()[key].clear()
gc.collect()
vram_alloc = 0.0
try:
    import torch
    if torch.cuda.is_available():
        torch.cuda.empty_cache()
        torch.cuda.ipc_collect()
        vram_alloc = round(torch.cuda.memory_allocated(0) / (1024 ** 3), 2)
except Exception:
    pass
print(f'[MIPO] 已卸载缓存模型 ({freed})，当前显存占用: {vram_alloc} GB', flush=True)
print('__MIPO_RESULT_JSON_BEGIN__', flush=True)
print(json.dumps({'ok': True, 'freed': freed, 'vramAllocatedGb': vram_alloc}, ensure_ascii=False), flush=True)
print('__MIPO_RESULT_JSON_END__', flush=True)
