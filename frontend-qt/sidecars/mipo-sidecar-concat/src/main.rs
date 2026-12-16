//! MIPO Concat (`mipo.concat`) MAPS v4 native sidecar.
//! Full FFmpeg/FFprobe media probing, thumbnail frame extraction, multi-track
//! non-linear video export with real-time progress notifications, and project persistence.

use mipo_sidecar_rpc::{
    RpcContext, RpcErr, SidecarHandler, find_binary, hide_console_window, local_path_to_file_url,
    normalize_local_path, serve_stdio,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const EXTRA_FFMPEG_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
    "C:/ffmpeg/bin",
    "C:/Program Files/ffmpeg/bin",
];

struct ExportState {
    exporting: bool,
    cancel_requested: bool,
    progress: f64,
    total_sec: f64,
    output_path: String,
    error: String,
    started: Option<Instant>,
    child: Option<Arc<Mutex<Child>>>,
}

impl Default for ExportState {
    fn default() -> Self {
        Self {
            exporting: false,
            cancel_requested: false,
            progress: 0.0,
            total_sec: 0.0,
            output_path: String::new(),
            error: String::new(),
            started: None,
            child: None,
        }
    }
}

struct ConcatSidecar {
    state: Arc<Mutex<ExportState>>,
    cache_dir: PathBuf,
}

impl ConcatSidecar {
    fn new() -> Self {
        let cache_dir = std::env::temp_dir().join("mipo-concat-cache");
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            state: Arc::new(Mutex::new(ExportState::default())),
            cache_dir,
        }
    }

    fn find_ffmpeg() -> Option<PathBuf> {
        let mut dirs: Vec<String> = EXTRA_FFMPEG_DIRS.iter().map(|s| (*s).to_owned()).collect();
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(format!("{home}/.local/bin"));
        }
        let refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
        find_binary("ffmpeg", &refs)
    }

    fn find_ffprobe() -> Option<PathBuf> {
        let mut dirs: Vec<String> = EXTRA_FFMPEG_DIRS.iter().map(|s| (*s).to_owned()).collect();
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(format!("{home}/.local/bin"));
        }
        let refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
        find_binary("ffprobe", &refs)
    }

    fn environment(&self) -> Value {
        let ffmpeg = Self::find_ffmpeg();
        let ffprobe = Self::find_ffprobe();
        let mut version = String::new();
        if let Some(ref bin) = ffmpeg {
            let mut cmd = Command::new(bin);
            cmd.arg("-version");
            hide_console_window(&mut cmd);
            if let Ok(out) = cmd.output()
                && out.status.success()
            {
                version = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
            }
        }
        json!({
            "ffmpegAvailable": ffmpeg.is_some(),
            "ffprobeAvailable": ffprobe.is_some(),
            "ffmpegPath": ffmpeg.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            "ffprobePath": ffprobe.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            "version": version,
            "encoders": ["libx264", "libx265", "libvpx-vp9"]
        })
    }

    fn extract_frame(&self, file_path: &str, time_sec: f64, max_width: i64) -> Value {
        let path = normalize_local_path(file_path);
        if !Path::new(&path).exists() {
            return json!({ "ok": false, "code": "FILE_NOT_FOUND" });
        }
        let Some(ffmpeg) = Self::find_ffmpeg() else {
            return json!({ "ok": false, "code": "FFMPEG_MISSING" });
        };
        let _ = fs::create_dir_all(&self.cache_dir);
        let snapped = ((time_sec * 20.0).round() / 20.0).max(0.0);
        let width_cap = max_width.clamp(160, 1280);
        let mut hasher = Sha256::new();
        hasher.update(format!("{path}|{snapped:.2}|{width_cap}").as_bytes());
        let digest = hasher.finalize();
        let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let out_file = self.cache_dir.join(format!("frame_{hex}.jpg"));

        if !out_file.exists() {
            let mut cmd = Command::new(&ffmpeg);
            cmd.arg("-y");
            if snapped > 0.0 {
                cmd.arg("-ss").arg(format!("{snapped:.2}"));
            }
            cmd.arg("-i")
                .arg(&path)
                .arg("-frames:v")
                .arg("1")
                .arg("-vf")
                .arg(format!("scale='min({width_cap},iw)':-2"))
                .arg("-q:v")
                .arg("3")
                .arg(&out_file);
            hide_console_window(&mut cmd);
            match cmd.output() {
                Ok(out) if out.status.success() && out_file.exists() => {}
                Ok(out) => {
                    return json!({
                        "ok": false,
                        "code": "FRAME_EXTRACT_FAILED",
                        "message": String::from_utf8_lossy(&out.stderr).trim()
                    });
                }
                Err(e) => {
                    return json!({
                        "ok": false,
                        "code": "FRAME_EXTRACT_FAILED",
                        "message": e.to_string()
                    });
                }
            }
        }

        json!({
            "ok": true,
            "imageUrl": local_path_to_file_url(&out_file),
            "filePath": out_file.to_string_lossy(),
            "timeSec": snapped
        })
    }

    fn probe_media(&self, file_path: &str) -> Value {
        let path = normalize_local_path(file_path);
        let p = Path::new(&path);
        let Ok(meta) = fs::metadata(p) else {
            return json!({
                "ok": false,
                "code": "FILE_NOT_FOUND",
                "message": format!("媒体文件不存在：{path}")
            });
        };
        if !meta.is_file() {
            return json!({
                "ok": false,
                "code": "FILE_NOT_FOUND",
                "message": format!("媒体文件不存在：{path}")
            });
        }
        let Some(ffprobe) = Self::find_ffprobe() else {
            return json!({
                "ok": false,
                "code": "FFPROBE_MISSING",
                "message": "未检测到 ffprobe，请先安装 FFmpeg（macOS: brew install ffmpeg）"
            });
        };

        let mut cmd = Command::new(&ffprobe);
        cmd.args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(&path);
        hide_console_window(&mut cmd);
        let out = match cmd.output() {
            Ok(o) if o.status.success() => o,
            Ok(o) => {
                return json!({
                    "ok": false,
                    "code": "PROBE_FAILED",
                    "message": format!("解析媒体元数据失败：{}", String::from_utf8_lossy(&o.stderr).trim())
                });
            }
            Err(e) => {
                return json!({
                    "ok": false,
                    "code": "PROBE_FAILED",
                    "message": format!("解析媒体元数据失败：{e}")
                });
            }
        };

        let root: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| json!({}));
        let format = &root["format"];
        let streams = root["streams"].as_array().cloned().unwrap_or_default();

        let mut width: i64 = 0;
        let mut height: i64 = 0;
        let mut fps: f64 = 30.0;
        let mut video_codec = String::new();
        let mut audio_codec = String::new();
        let mut has_video = false;
        let mut has_audio = false;

        for st in streams {
            let ct = st["codec_type"].as_str().unwrap_or("");
            if ct == "video" && !has_video {
                has_video = true;
                width = st["width"].as_i64().unwrap_or(0);
                height = st["height"].as_i64().unwrap_or(0);
                video_codec = st["codec_name"].as_str().unwrap_or("").to_owned();
                if let Some(rate) = st["avg_frame_rate"].as_str() {
                    let parts: Vec<&str> = rate.split('/').collect();
                    if parts.len() == 2
                        && let (Ok(num), Ok(den)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>())
                        && den > 0.0
                    {
                        fps = (num / den).clamp(1.0, 120.0);
                    }
                }
            } else if ct == "audio" && !has_audio {
                has_audio = true;
                audio_codec = st["codec_name"].as_str().unwrap_or("").to_owned();
            }
        }

        let mut duration_sec = format["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .or_else(|| format["duration"].as_f64())
            .unwrap_or(0.0);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let media_type = if !has_video && has_audio {
            "audio"
        } else if has_video
            && (matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") || duration_sec <= 0.05)
        {
            if duration_sec <= 0.05 {
                duration_sec = 5.0;
            }
            "image"
        } else {
            "video"
        };

        let mut thumb_url = String::new();
        if media_type != "audio" {
            let seek_pos = if media_type == "video" {
                (duration_sec * 0.15).min(1.0)
            } else {
                0.0
            };
            let frame = self.extract_frame(&path, seek_pos, 320);
            if frame["ok"].as_bool() == Some(true) {
                thumb_url = frame["imageUrl"].as_str().unwrap_or("").to_owned();
            }
        }

        let canonical = fs::canonicalize(p)
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_else(|_| path.clone());
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();

        json!({
            "ok": true,
            "path": canonical,
            "name": name,
            "mediaType": media_type,
            "durationSec": (duration_sec.max(0.1) * 100.0).round() / 100.0,
            "width": width,
            "height": height,
            "fps": (fps * 100.0).round() / 100.0,
            "videoCodec": video_codec,
            "audioCodec": audio_codec,
            "hasAudio": has_audio,
            "fileSize": meta.len(),
            "thumbnailUrl": thumb_url
        })
    }

    fn start_export(&self, ctx: &RpcContext, project_spec: &Value) -> Value {
        {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.exporting {
                return json!({
                    "ok": false,
                    "code": "EXPORT_IN_PROGRESS",
                    "message": "当前已有视频导出任务正在进行"
                });
            }
        }

        let Some(ffmpeg) = Self::find_ffmpeg() else {
            return json!({
                "ok": false,
                "code": "FFMPEG_MISSING",
                "message": "未检测到 ffmpeg，无法执行视频渲染导出"
            });
        };

        let output_path = normalize_local_path(
            project_spec["outputPath"].as_str().unwrap_or(""),
        );
        if output_path.is_empty() {
            return json!({
                "ok": false,
                "code": "INVALID_OUTPUT",
                "message": "请选择有效的视频导出路径"
            });
        }

        let clips = project_spec["clips"].as_array().cloned().unwrap_or_default();
        if clips.is_empty() {
            return json!({
                "ok": false,
                "code": "EMPTY_TIMELINE",
                "message": "请先向时间轴添加至少一个视频或图片片段"
            });
        }

        let target_w = (project_spec["width"].as_i64().unwrap_or(1920).clamp(320, 3840)) & !1;
        let target_h = (project_spec["height"].as_i64().unwrap_or(1080).clamp(240, 2160)) & !1;
        let fps = project_spec["fps"].as_i64().unwrap_or(30).clamp(15, 60);
        let codec_key = project_spec["codec"]
            .as_str()
            .unwrap_or("h264")
            .trim()
            .to_ascii_lowercase();
        let quality_key = project_spec["quality"]
            .as_str()
            .unwrap_or("high")
            .trim()
            .to_ascii_lowercase();

        let mut args: Vec<String> = vec!["-y".into(), "-progress".into(), "pipe:1".into()];
        let mut filter_parts: Vec<String> = Vec::new();
        let mut concat_labels: Vec<String> = Vec::new();
        let mut total_sec: f64 = 0.0;

        for (i, clip) in clips.iter().enumerate() {
            let clip_path = normalize_local_path(clip["path"].as_str().unwrap_or(""));
            if !Path::new(&clip_path).exists() {
                return json!({
                    "ok": false,
                    "code": "CLIP_NOT_FOUND",
                    "message": format!("找不到时间轴素材：{clip_path}")
                });
            }
            let media_type = clip["mediaType"].as_str().unwrap_or("video");
            let trim_in = clip["trimIn"].as_f64().unwrap_or(0.0).max(0.0);
            let raw_dur = clip["duration"].as_f64().unwrap_or(3.0).max(0.2);
            let trim_out = clip["trimOut"]
                .as_f64()
                .unwrap_or(trim_in + raw_dur)
                .max(trim_in + 0.1);
            let speed = clip["speed"].as_f64().unwrap_or(1.0).clamp(0.25, 4.0);
            let reverse = clip["reverse"].as_bool().unwrap_or(false);
            let has_audio = clip["hasAudio"].as_bool().unwrap_or(false);
            let mute_audio = clip["muteAudio"].as_bool().unwrap_or(false);
            let volume = clip["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 2.5);
            let voice_clean = clip["voiceClean"].as_bool().unwrap_or(false);
            let fade_in = clip["fadeIn"].as_f64().unwrap_or(0.0).clamp(0.0, 3.0);
            let fade_out = clip["fadeOut"].as_f64().unwrap_or(0.0).clamp(0.0, 3.0);
            let rotation = clip["rotation"].as_i64().unwrap_or(0);
            let flip_h = clip["flipH"].as_bool().unwrap_or(false);
            let flip_v = clip["flipV"].as_bool().unwrap_or(false);
            let filter_preset = clip["filter"].as_str().unwrap_or("");
            let brightness = clip["brightness"].as_f64().unwrap_or(0.0);
            let contrast = clip["contrast"].as_f64().unwrap_or(1.0);
            let saturation = clip["saturation"].as_f64().unwrap_or(1.0);
            let title_text = clip["titleText"].as_str().unwrap_or("").trim();

            let span_sec = ((trim_out - trim_in) / speed).max(0.1);
            total_sec += span_sec;

            if media_type == "image" {
                args.push("-loop".into());
                args.push("1".into());
                args.push("-t".into());
                args.push(format!("{span_sec:.3}"));
                args.push("-i".into());
                args.push(clip_path);
            } else {
                args.push("-i".into());
                args.push(clip_path);
            }

            let mut vf: Vec<String> = Vec::new();
            if media_type == "video" {
                vf.push(format!(
                    "trim=start={trim_in:.3}:end={trim_out:.3},setpts=PTS-STARTPTS"
                ));
                if (speed - 1.0).abs() > 0.01 {
                    vf.push(format!("setpts=(PTS-STARTPTS)/{speed:.3}"));
                }
                if reverse {
                    vf.push("reverse".into());
                }
            } else {
                vf.push("setpts=PTS-STARTPTS".into());
            }
            if rotation == 90 {
                vf.push("transpose=1".into());
            } else if rotation == 180 {
                vf.push("hflip,vflip".into());
            } else if rotation == 270 {
                vf.push("transpose=2".into());
            }
            if flip_h {
                vf.push("hflip".into());
            }
            if flip_v {
                vf.push("vflip".into());
            }
            vf.push(format!(
                "scale={target_w}:{target_h}:force_original_aspect_ratio=decrease,pad={target_w}:{target_h}:(ow-iw)/2:(oh-ih)/2:black,setsar=1,fps={fps}"
            ));
            let color_fx = filter_expression_for_preset(filter_preset, brightness, contrast, saturation);
            if !color_fx.is_empty() {
                vf.push(color_fx);
            }
            if !title_text.is_empty() {
                let fs_px = (target_h / 24).max(24);
                vf.push(format!(
                    "drawtext=text='{}':fontcolor=white:fontsize={fs_px}:x=(w-text_w)/2:y=h-text_h-48:box=1:boxcolor=black@0.55:boxborderw=10",
                    escape_drawtext(title_text)
                ));
            }
            if fade_in > 0.05 {
                vf.push(format!("fade=t=in:st=0:d={fade_in:.2}"));
            }
            if fade_out > 0.05 && span_sec > fade_out {
                vf.push(format!(
                    "fade=t=out:st={:.2}:d={fade_out:.2}",
                    span_sec - fade_out
                ));
            }
            vf.push("format=yuv420p".into());
            filter_parts.push(format!("[{i}:v]{}[v{i}]", vf.join(",")));

            if has_audio && !mute_audio && media_type == "video" {
                let mut af: Vec<String> = vec![format!(
                    "atrim=start={trim_in:.3}:end={trim_out:.3},asetpts=PTS-STARTPTS"
                )];
                if (speed - 1.0).abs() > 0.01 {
                    af.push(build_atempo_chain(speed));
                }
                if reverse {
                    af.push("areverse".into());
                }
                if voice_clean {
                    af.push("highpass=f=85,afftdn,loudnorm".into());
                }
                if (volume - 1.0).abs() > 0.01 {
                    af.push(format!("volume={volume:.2}"));
                }
                af.push("aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo".into());
                filter_parts.push(format!("[{i}:a]{}[a{i}]", af.join(",")));
            } else {
                filter_parts.push(format!(
                    "anullsrc=channel_layout=stereo:sample_rate=48000,atrim=duration={span_sec:.3}[a{i}]"
                ));
            }
            concat_labels.push(format!("[v{i}][a{i}]"));
        }

        filter_parts.push(format!(
            "{}concat=n={}:v=1:a=1[vconcat][aconcat]",
            concat_labels.join(""),
            clips.len()
        ));

        let audio_tracks = project_spec["audioClips"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut next_idx = clips.len();
        let mut final_audio_label = "[aconcat]".to_owned();
        if !audio_tracks.is_empty() {
            let mut mix_inputs = vec!["[aconcat]".to_owned()];
            for a_clip in audio_tracks {
                let a_path = normalize_local_path(a_clip["path"].as_str().unwrap_or(""));
                if !Path::new(&a_path).exists() {
                    continue;
                }
                let start_ms = (a_clip["startAt"].as_f64().unwrap_or(0.0).max(0.0) * 1000.0).round() as i64;
                let trim_in = a_clip["trimIn"].as_f64().unwrap_or(0.0).max(0.0);
                let trim_out = a_clip["trimOut"]
                    .as_f64()
                    .unwrap_or(trim_in + total_sec)
                    .max(trim_in + 0.1);
                let vol = a_clip["volume"].as_f64().unwrap_or(0.85).clamp(0.0, 2.5);
                args.push("-i".into());
                args.push(a_path);
                let af = format!(
                    "atrim=start={trim_in:.3}:end={trim_out:.3},asetpts=PTS-STARTPTS,volume={vol:.2},adelay={start_ms}|{start_ms},aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo"
                );
                filter_parts.push(format!("[{next_idx}:a]{af}[at{next_idx}]"));
                mix_inputs.push(format!("[at{next_idx}]"));
                next_idx += 1;
            }
            if mix_inputs.len() > 1 {
                filter_parts.push(format!(
                    "{}amix=inputs={}:duration=first:normalize=0[amix]",
                    mix_inputs.join(""),
                    mix_inputs.len()
                ));
                final_audio_label = "[amix]".to_owned();
            }
        }

        args.push("-filter_complex".into());
        args.push(filter_parts.join(";"));
        args.push("-map".into());
        args.push("[vconcat]".into());
        args.push("-map".into());
        args.push(final_audio_label);

        let vcodec = match codec_key.as_str() {
            "hevc" => "libx265",
            "vp9" => "libvpx-vp9",
            _ => "libx264",
        };
        args.push("-c:v".into());
        args.push(vcodec.into());
        let crf = match quality_key.as_str() {
            "fast" => "26",
            "medium" => "21",
            _ => "18",
        };
        args.push("-crf".into());
        args.push(crf.into());
        if codec_key != "vp9" {
            args.extend([
                "-preset".into(),
                "medium".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                "-movflags".into(),
                "+faststart".into(),
            ]);
        } else {
            args.extend(["-c:a".into(), "libopus".into()]);
        }
        args.push(output_path.clone());

        if let Some(parent) = Path::new(&output_path).parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut cmd = Command::new(&ffmpeg);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        hide_console_window(&mut cmd);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                return json!({
                    "ok": false,
                    "code": "FFMPEG_START_FAILED",
                    "message": format!("无法启动 FFmpeg：{e}")
                });
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child_arc = Arc::new(Mutex::new(child));
        let total_clamped = total_sec.max(0.2);

        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.exporting = true;
            st.cancel_requested = false;
            st.progress = 0.0;
            st.total_sec = total_clamped;
            st.output_path = output_path.clone();
            st.error.clear();
            st.started = Some(Instant::now());
            st.child = Some(child_arc.clone());
        }

        ctx.notify("exportProgressChanged", self.export_status());

        let state_arc = self.state.clone();
        let ctx_clone = ctx.clone();
        let out_path_w = output_path.clone();

        thread::spawn(move || {
            let stderr_buf = Arc::new(Mutex::new(String::new()));
            let stderr_buf_r = stderr_buf.clone();
            let stderr_handle = stderr.map(|mut err_pipe| {
                thread::spawn(move || {
                    let mut raw = Vec::new();
                    let _ = err_pipe.read_to_end(&mut raw);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Ok(mut guard) = stderr_buf_r.lock() {
                        *guard = text;
                    }
                })
            });

            if let Some(out_pipe) = stdout {
                let reader = BufReader::new(out_pipe);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(raw_us) = line.strip_prefix("out_time_ms=")
                        && let Ok(us) = raw_us.trim().parse::<f64>()
                    {
                        let pct = ((us / 1e6) / total_clamped * 100.0).clamp(0.0, 99.5);
                        let rounded = (pct * 10.0).round() / 10.0;
                        let snap = {
                            let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                            st.progress = rounded;
                            json!({
                                "exporting": st.exporting,
                                "progress": st.progress,
                                "outputPath": st.output_path,
                                "elapsedMs": st.started.map(|t| t.elapsed().as_millis() as i64).unwrap_or(0),
                                "error": st.error
                            })
                        };
                        ctx_clone.notify("exportProgressChanged", snap);
                    }
                }
            }

            let exit_code = {
                let mut ch = child_arc.lock().unwrap_or_else(|e| e.into_inner());
                ch.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
            };
            if let Some(h) = stderr_handle {
                let _ = h.join();
            }
            let last_stderr = stderr_buf.lock().map(|s| s.clone()).unwrap_or_default();

            let (result, status_snap) = {
                let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                st.exporting = false;
                st.child = None;
                let file_exists = Path::new(&out_path_w).exists();
                let ok = !st.cancel_requested && exit_code == 0 && file_exists;
                if ok {
                    st.progress = 100.0;
                } else if !st.cancel_requested {
                    let trimmed = last_stderr.trim();
                    st.error = if trimmed.is_empty() {
                        format!("FFmpeg 渲染退出码 {exit_code}")
                    } else {
                        let chars: Vec<char> = trimmed.chars().collect();
                        let start = chars.len().saturating_sub(400);
                        chars[start..].iter().collect()
                    };
                }
                let file_size = if ok {
                    fs::metadata(&out_path_w).map(|m| m.len()).unwrap_or(0)
                } else {
                    0
                };
                let duration_ms = st.started.map(|t| t.elapsed().as_millis() as i64).unwrap_or(0);
                let msg = if ok {
                    "视频导出完成".to_owned()
                } else if st.cancel_requested {
                    "已取消导出".to_owned()
                } else {
                    st.error.clone()
                };
                let res = json!({
                    "ok": ok,
                    "cancelled": st.cancel_requested,
                    "outputPath": out_path_w,
                    "fileSize": file_size,
                    "durationMs": duration_ms,
                    "message": msg
                });
                let snap = json!({
                    "exporting": false,
                    "progress": st.progress,
                    "outputPath": st.output_path,
                    "elapsedMs": duration_ms,
                    "error": st.error
                });
                (res, snap)
            };

            ctx_clone.notify("exportProgressChanged", status_snap);
            ctx_clone.notify("exportFinished", result);
        });

        json!({ "ok": true, "outputPath": output_path })
    }

    fn cancel_export(&self) -> Value {
        let child_opt = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !st.exporting {
                return json!({ "ok": true, "exporting": false });
            }
            st.cancel_requested = true;
            st.child.clone()
        };
        if let Some(ch_arc) = child_opt
            && let Ok(mut ch) = ch_arc.lock()
        {
            let _ = ch.kill();
        }
        json!({ "ok": true, "cancelled": true })
    }

    fn export_status(&self) -> Value {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        json!({
            "exporting": st.exporting,
            "progress": st.progress,
            "outputPath": st.output_path,
            "elapsedMs": st.started.map(|t| t.elapsed().as_millis() as i64).unwrap_or(0),
            "error": st.error
        })
    }

    fn save_project(&self, file_path: &str, project: &Value) -> Value {
        let path = normalize_local_path(file_path);
        if path.is_empty() {
            return json!({ "ok": false, "message": "工程文件路径为空" });
        }
        if let Some(parent) = Path::new(&path).parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut obj = project.as_object().cloned().unwrap_or_default();
        obj.insert("schema".into(), json!("mipo-concat-project-v1"));
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        obj.insert("savedAt".into(), json!(ts));
        match serde_json::to_vec_pretty(&Value::Object(obj)) {
            Ok(bytes) => match fs::write(&path, bytes) {
                Ok(()) => json!({ "ok": true, "path": path }),
                Err(e) => json!({ "ok": false, "message": e.to_string() }),
            },
            Err(e) => json!({ "ok": false, "message": e.to_string() }),
        }
    }

    fn load_project(&self, file_path: &str) -> Value {
        let path = normalize_local_path(file_path);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) => return json!({ "ok": false, "message": format!("无法读取工程文件：{e}") }),
        };
        let Ok(mut val) = serde_json::from_slice::<Value>(&bytes) else {
            return json!({ "ok": false, "message": "工程文件格式无效" });
        };
        let Some(obj) = val.as_object_mut() else {
            return json!({ "ok": false, "message": "工程文件格式无效" });
        };
        let proj_clone = Value::Object(obj.clone());
        obj.insert("ok".into(), json!(true));
        obj.insert("path".into(), json!(path));
        obj.insert("project".into(), proj_clone);
        val
    }
}

impl SidecarHandler for ConcatSidecar {
    fn handle(&self, ctx: &RpcContext, method: &str, params: Value) -> Result<Value, RpcErr> {
        match method {
            "environment" => Ok(self.environment()),
            "probeMedia" => Ok(self.probe_media(params["filePath"].as_str().unwrap_or(""))),
            "extractFrame" => Ok(self.extract_frame(
                params["filePath"].as_str().unwrap_or(""),
                params["timeSec"].as_f64().unwrap_or(0.0),
                params["maxWidth"].as_i64().unwrap_or(720),
            )),
            "startExport" => {
                let spec = params.get("projectSpec").unwrap_or(&params);
                Ok(self.start_export(ctx, spec))
            }
            "cancelExport" => Ok(self.cancel_export()),
            "exportStatus" => Ok(self.export_status()),
            "saveProject" => Ok(self.save_project(
                params["filePath"].as_str().unwrap_or(""),
                params.get("project").unwrap_or(&json!({})),
            )),
            "loadProject" => Ok(self.load_project(params["filePath"].as_str().unwrap_or(""))),
            "app.invoke" => {
                let action = params["action"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match action {
                    "concat.probe_media" => Ok(self.probe_media(
                        args["path"]
                            .as_str()
                            .or_else(|| args["filePath"].as_str())
                            .unwrap_or(""),
                    )),
                    "concat.export_video" => Ok(self.start_export(ctx, &args)),
                    "concat.get_project" => Ok(json!({
                        "ok": true,
                        "environment": self.environment(),
                        "exportStatus": self.export_status()
                    })),
                    _ => Err(RpcErr::new(
                        "ACTION_NOT_SUPPORTED",
                        format!("Unsupported concat action: {action}"),
                    )),
                }
            }
            _ => Err(RpcErr::new("UNKNOWN_METHOD", format!("Unknown method: {method}"))),
        }
    }

    fn on_shutdown(&self) {
        let _ = self.cancel_export();
    }
}

fn escape_drawtext(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace('\n', " ")
}

fn build_atempo_chain(speed: f64) -> String {
    let mut s = speed.clamp(0.25, 4.0);
    let mut parts = Vec::new();
    while s > 2.0 + 1e-6 {
        parts.push("atempo=2.0".to_owned());
        s /= 2.0;
    }
    while s < 0.5 - 1e-6 {
        parts.push("atempo=0.5".to_owned());
        s *= 2.0;
    }
    parts.push(format!("atempo={s:.3}"));
    parts.join(",")
}

fn filter_expression_for_preset(
    preset: &str,
    brightness: f64,
    contrast: f64,
    saturation: f64,
) -> String {
    let b = brightness.clamp(-0.5, 0.5);
    let mut c = contrast.clamp(0.5, 2.0);
    let mut sat = saturation.clamp(0.0, 2.5);
    let mut extra = "";
    match preset.trim().to_ascii_lowercase().as_str() {
        "cinema" => {
            c = (c * 1.12).clamp(0.5, 2.0);
            sat = (sat * 0.92).clamp(0.0, 2.5);
            extra = "colorbalance=rs=-0.04:gs=0.01:bs=0.06:rh=0.04:gh=0.01:bh=-0.04";
        }
        "warm" => {
            extra = "colorbalance=rs=0.08:gs=0.03:bs=-0.06:rm=0.06:bm=-0.05";
        }
        "cool" => {
            extra = "colorbalance=rs=-0.06:gs=0.01:bs=0.09:rm=-0.04:bm=0.07";
        }
        "vintage" => {
            sat = (sat * 0.72).clamp(0.0, 2.5);
            extra = "curves=vintage";
        }
        "bw" => {
            sat = 0.0;
            c = (c * 1.15).clamp(0.5, 2.0);
        }
        "vivid" => {
            sat = (sat * 1.35).clamp(0.0, 2.5);
            c = (c * 1.08).clamp(0.5, 2.0);
        }
        _ => {}
    }
    let mut list = Vec::new();
    if b.abs() > 0.005 || (c - 1.0).abs() > 0.005 || (sat - 1.0).abs() > 0.005 {
        list.push(format!("eq=brightness={b:.3}:contrast={c:.3}:saturation={sat:.3}"));
    }
    if !extra.is_empty() {
        list.push(extra.to_owned());
    }
    list.join(",")
}

fn main() {
    serve_stdio(ConcatSidecar::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_and_project_roundtrip() {
        assert_eq!(build_atempo_chain(4.0), "atempo=2.0,atempo=2.000");
        assert_eq!(build_atempo_chain(0.25), "atempo=0.5,atempo=0.500");
        assert!(filter_expression_for_preset("bw", 0.0, 1.0, 1.0).contains("saturation=0.000"));
        assert_eq!(escape_drawtext("a:b'c\nd"), "a\\:b\\'c d");

        let sidecar = ConcatSidecar::new();
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("demo.mipoconcat");
        let saved = sidecar.save_project(&proj.to_string_lossy(), &json!({ "name": "Demo", "fps": 30 }));
        assert_eq!(saved["ok"], true);
        let loaded = sidecar.load_project(&proj.to_string_lossy());
        assert_eq!(loaded["ok"], true);
        assert_eq!(loaded["name"], "Demo");
        assert_eq!(loaded["schema"], "mipo-concat-project-v1");
    }

    #[test]
    fn probes_and_exports_real_clip_when_ffmpeg_installed() {
        let sidecar = ConcatSidecar::new();
        let env = sidecar.environment();
        if env["ffmpegAvailable"].as_bool() != Some(true) || env["ffprobeAvailable"].as_bool() != Some(true) {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let sample = tmp.path().join("sample.mp4");
        let ffmpeg = env["ffmpegPath"].as_str().unwrap();
        let status = Command::new(ffmpeg)
            .args([
                "-y", "-f", "lavfi", "-i", "color=c=blue:s=320x180:d=1",
                "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
                "-t", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
            ])
            .arg(&sample)
            .status()
            .unwrap();
        assert!(status.success());

        let probed = sidecar.probe_media(&sample.to_string_lossy());
        assert_eq!(probed["ok"], true);
        assert_eq!(probed["width"], 320);
        assert_eq!(probed["height"], 180);

        let out_mp4 = tmp.path().join("exported.mp4");
        let ctx = RpcContext::new(Box::new(std::io::sink()));
        let start = sidecar.start_export(
            &ctx,
            &json!({
                "outputPath": out_mp4.to_string_lossy(),
                "width": 320,
                "height": 180,
                "fps": 24,
                "codec": "h264",
                "quality": "fast",
                "clips": [{
                    "path": sample.to_string_lossy(),
                    "mediaType": "video",
                    "trimIn": 0.0,
                    "trimOut": 0.8,
                    "duration": 1.0,
                    "speed": 1.0,
                    "hasAudio": true,
                    "filter": "cinema"
                }]
            }),
        );
        assert_eq!(start["ok"], true);
        for _ in 0..100 {
            if sidecar.export_status()["exporting"].as_bool() == Some(false) {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(out_mp4.exists(), "expected exported mp4");
        assert!(fs::metadata(&out_mp4).unwrap().len() > 0);
    }
}
