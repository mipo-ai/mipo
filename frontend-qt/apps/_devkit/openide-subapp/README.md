# MIPO openIDE Sub-App (`mipo.openide`)

`openIDE` is MIPO's official native IDE sub-application, adapted from the open-source
**OpenIDEA** project (`l0ng-ai/openidea`, licensed under the Apache License 2.0) for the
MIPO Application Platform Standard (MAPS v3).

## Upstream & License Compliance

- Upstream project: OpenIDEA (`v0.1.56`, Apache-2.0)
- `LICENSE` and `NOTICE` are preserved verbatim inside every packaged `.mipoapp` archive per Apache License 2.0 Section 4.
- OpenIDEA is not affiliated with, endorsed by, or sponsored by JetBrains s.r.o.

## Packaging

```bash
bash frontend-qt/apps/_devkit/openide-subapp/package-openide.sh 1.7.0 /tmp/openide-out
```

Produces deterministic platform-specific `.mipoapp` archives under `<out-dir>`:
- `MIPO-<release>-app-mipo.openide-0.1.56-macos-arm64.mipoapp`
- `MIPO-<release>-app-mipo.openide-0.1.56-macos-x64.mipoapp`
- `MIPO-<release>-app-mipo.openide-0.1.56-windows-x64.mipoapp`
- `MIPO-<release>-app-mipo.openide-0.1.56-linux-x64.mipoapp`
