//! Android Virtual Device (AVD) lifecycle management, emulator launcher, and
//! Android Console TCP protocol (`127.0.0.1:<console_port>`) for GPS, battery,
//! shake accelerometer simulation, rotation, and snapshots.

use crate::driver::{BootOptions, CreateDeviceSpec, hidden_command, home_dir, recommended_mobile_abi};
use mipo_sidecar_rpc::RpcErr;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct AvdRecord {
    pub id: String,
    pub display_name: String,
    pub path: PathBuf,
    pub abi: String,
    pub api_level: String,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub ram_mb: u32,
}

pub fn preset_dimensions(preset: &str) -> (u32, u32, u32, u32) {
    match preset.trim().to_ascii_lowercase().as_str() {
        "pixel_8" | "phone_1080" => (1080, 2400, 420, 4096),
        "pixel_9_pro" | "flagship" => (1280, 2856, 480, 4096),
        "hd_720" | "lite" => (720, 1280, 320, 2048),
        "tablet_11" | "tablet" => (1600, 2560, 320, 6144),
        "foldable" => (1840, 2208, 420, 6144),
        _ => (1080, 2400, 420, 4096),
    }
}

pub fn list_avds(avd_home: &Path) -> Vec<AvdRecord> {
    let mut list = Vec::new();
    let Ok(rd) = fs::read_dir(avd_home) else {
        return list;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ini") {
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if id.is_empty() {
            continue;
        }
        let ini_kv = parse_ini_file(&path);
        let avd_dir = ini_kv
            .get("path")
            .map(PathBuf::from)
            .unwrap_or_else(|| avd_home.join(format!("{id}.avd")));
        let cfg_kv = parse_ini_file(&avd_dir.join("config.ini"));
        let display_name = cfg_kv
            .get("avd.ini.displayname")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let width = cfg_kv
            .get("hw.lcd.width")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1080);
        let height = cfg_kv
            .get("hw.lcd.height")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(2400);
        let dpi = cfg_kv
            .get("hw.lcd.density")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(420);
        let ram_mb = cfg_kv
            .get("hw.ramSize")
            .and_then(|v| v.trim_end_matches("MB").trim_end_matches('M').parse::<u32>().ok())
            .unwrap_or(4096);
        let abi = cfg_kv
            .get("abi.type")
            .cloned()
            .unwrap_or_else(|| recommended_mobile_abi().to_owned());
        let image_rel = cfg_kv
            .get("image.sysdir.1")
            .cloned()
            .unwrap_or_default();
        let api_level = ini_kv
            .get("target")
            .cloned()
            .or_else(|| {
                image_rel
                    .split(['/', '\\'])
                    .find(|seg| seg.starts_with("android-"))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "android-34".to_owned());

        list.push(AvdRecord {
            id,
            display_name,
            path: avd_dir,
            abi,
            api_level,
            width,
            height,
            dpi,
            ram_mb,
        });
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

pub fn parse_ini_file(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    map
}

pub fn sanitize_avd_id(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    if out.is_empty() {
        format!("MIPO_AVD_{}", mipo_sidecar_rpc::now_ms() % 100_000)
    } else {
        out
    }
}

/// Create an Android Virtual Device cleanly without requiring Android Studio UI.
pub fn create_avd(
    sdk_root: &Path,
    avd_home: &Path,
    spec: &CreateDeviceSpec,
    installed_images: &[String],
) -> Result<AvdRecord, RpcErr> {
    fs::create_dir_all(avd_home)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("无法创建 AVD 目录: {e}")))?;

    let image_pkg = if !spec.system_image.trim().is_empty() {
        spec.system_image.trim().to_owned()
    } else if let Some(first) = installed_images.first() {
        first.clone()
    } else {
        return Err(RpcErr::new(
            "NO_SYSTEM_IMAGE",
            "尚未安装 Android 系统镜像，请先在环境向导中一键安装系统镜像。",
        ));
    };

    // system-images;android-34;google_apis;arm64-v8a -> system-images/android-34/google_apis/arm64-v8a/
    let segs: Vec<&str> = image_pkg.split(';').collect();
    if segs.len() < 4 {
        return Err(RpcErr::new("INVALID_IMAGE", format!("无效系统镜像标识: {image_pkg}")));
    }
    let api_seg = segs[1];
    let tag_seg = segs[2];
    let abi_seg = segs[3];
    let image_rel = format!("system-images/{api_seg}/{tag_seg}/{abi_seg}/");
    let full_img_dir = sdk_root.join(&image_rel);
    if !full_img_dir.is_dir() {
        return Err(RpcErr::new(
            "IMAGE_DIR_MISSING",
            format!("镜像目录不存在: {}", full_img_dir.display()),
        ));
    }

    let id = sanitize_avd_id(&spec.name);
    let avd_dir = avd_home.join(format!("{id}.avd"));
    if avd_dir.exists() {
        return Err(RpcErr::new("AVD_EXISTS", format!("设备名称「{id}」已存在")));
    }
    fs::create_dir_all(&avd_dir)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("无法创建 AVD 目录: {e}")))?;

    let (def_w, def_h, def_dpi, def_ram) = preset_dimensions(&spec.preset);
    let width = if spec.width >= 320 { spec.width } else { def_w };
    let height = if spec.height >= 480 { spec.height } else { def_h };
    let dpi = if spec.dpi >= 120 { spec.dpi } else { def_dpi };
    let ram_mb = if spec.ram_mb >= 1024 { spec.ram_mb } else { def_ram };
    let disk_mb = if spec.disk_mb >= 2048 { spec.disk_mb } else { 6144 };
    let cpu_arch = if abi_seg.contains("arm64") { "arm64" } else { "x86_64" };
    let display_name = if spec.name.trim().is_empty() { id.clone() } else { spec.name.trim().to_owned() };

    let ini_content = format!(
        "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{id}.avd\ntarget={api_seg}\n",
        avd_dir.to_string_lossy()
    );
    fs::write(avd_home.join(format!("{id}.ini")), ini_content)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("写入 AVD .ini 失败: {e}")))?;

    let config_content = format!(
        "\
AvdId={id}
avd.ini.displayname={display_name}
avd.ini.encoding=UTF-8
abi.type={abi_seg}
hw.cpu.arch={cpu_arch}
hw.cpu.ncore=4
hw.ramSize={ram_mb}
disk.dataPartition.size={disk_mb}M
hw.lcd.width={width}
hw.lcd.height={height}
hw.lcd.density={dpi}
hw.gpu.enabled=yes
hw.gpu.mode=auto
hw.keyboard=yes
hw.audioInput=yes
hw.audioOutput=yes
hw.gps=yes
hw.sensors.orientation=yes
hw.sensors.proximity=yes
hw.sdCard=yes
sdcard.size=1024M
fastboot.forceColdBoot=no
fastboot.forceFastBoot=yes
image.sysdir.1={image_rel}
tag.id={tag_seg}
tag.display={tag_seg}
"
    );
    fs::write(avd_dir.join("config.ini"), config_content)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("写入 config.ini 失败: {e}")))?;

    Ok(AvdRecord {
        id,
        display_name,
        path: avd_dir,
        abi: abi_seg.to_owned(),
        api_level: api_seg.to_owned(),
        width,
        height,
        dpi,
        ram_mb,
    })
}

pub fn clone_avd(avd_home: &Path, src_id: &str, new_name: &str) -> Result<AvdRecord, RpcErr> {
    let list = list_avds(avd_home);
    let src = list
        .into_iter()
        .find(|a| a.id == src_id)
        .ok_or_else(|| RpcErr::new("AVD_NOT_FOUND", format!("找不到源设备: {src_id}")))?;
    let new_id = sanitize_avd_id(new_name);
    let dst_dir = avd_home.join(format!("{new_id}.avd"));
    if dst_dir.exists() {
        return Err(RpcErr::new("AVD_EXISTS", format!("目标设备「{new_id}」已存在")));
    }
    copy_dir_recursive(&src.path, &dst_dir)?;
    let ini_content = format!(
        "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{new_id}.avd\ntarget={}\n",
        dst_dir.to_string_lossy(),
        src.api_level
    );
    fs::write(avd_home.join(format!("{new_id}.ini")), ini_content)
        .map_err(|e| RpcErr::new("FS_ERROR", format!("写入克隆 .ini 失败: {e}")))?;

    let cfg_path = dst_dir.join("config.ini");
    if let Ok(raw) = fs::read_to_string(&cfg_path) {
        let mut lines = Vec::new();
        for line in raw.lines() {
            if line.starts_with("AvdId=") {
                lines.push(format!("AvdId={new_id}"));
            } else if line.starts_with("avd.ini.displayname=") {
                lines.push(format!("avd.ini.displayname={}", new_name.trim()));
            } else {
                lines.push(line.to_owned());
            }
        }
        let _ = fs::write(&cfg_path, lines.join("\n") + "\n");
    }

    list_avds(avd_home)
        .into_iter()
        .find(|a| a.id == new_id)
        .ok_or_else(|| RpcErr::new("CLONE_FAILED", "克隆完成但未能读取新设备配置"))
}

pub fn delete_avd(avd_home: &Path, id: &str) -> Result<(), RpcErr> {
    let ini = avd_home.join(format!("{id}.ini"));
    let dir = avd_home.join(format!("{id}.avd"));
    if ini.exists() {
        fs::remove_file(&ini).map_err(|e| RpcErr::new("FS_ERROR", format!("删除 .ini 失败: {e}")))?;
    }
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| RpcErr::new("FS_ERROR", format!("删除 .avd 目录失败: {e}")))?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), RpcErr> {
    fs::create_dir_all(dst).map_err(|e| RpcErr::new("FS_ERROR", format!("创建目录失败: {e}")))?;
    for entry in fs::read_dir(src).map_err(|e| RpcErr::new("FS_ERROR", e.to_string()))?.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // Skip runtime lock files
        if name_str.ends_with(".lock") || name_str == "multiinstance.lock" {
            continue;
        }
        let target = dst.join(&name);
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            fs::copy(&p, &target).map_err(|e| RpcErr::new("FS_ERROR", format!("复制文件失败: {e}")))?;
        }
    }
    Ok(())
}

pub fn spawn_emulator_process(
    emulator_bin: &Path,
    sdk_root: &Path,
    avd_home: &Path,
    avd_id: &str,
    console_port: u16,
    grpc_port: u16,
    opts: &BootOptions,
) -> Result<Child, RpcErr> {
    let mut cmd = hidden_command(&emulator_bin.to_string_lossy());
    cmd.arg("-avd")
        .arg(avd_id)
        .arg("-port")
        .arg(console_port.to_string())
        .arg("-grpc")
        .arg(grpc_port.to_string())
        .arg("-no-boot-anim")
        .arg("-no-metrics");

    let gpu = if opts.gpu_mode.trim().is_empty() {
        "auto"
    } else {
        opts.gpu_mode.trim()
    };
    cmd.arg("-gpu").arg(gpu);

    if !opts.native_window {
        cmd.arg("-no-window");
    }
    if opts.cold_boot {
        cmd.arg("-no-snapshot-load");
    }
    if !opts.snapshot.trim().is_empty() {
        cmd.arg("-snapshot").arg(opts.snapshot.trim());
    }

    cmd.env("ANDROID_HOME", sdk_root)
        .env("ANDROID_SDK_ROOT", sdk_root)
        .env("ANDROID_AVD_HOME", avd_home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    cmd.spawn()
        .map_err(|e| RpcErr::new("EMULATOR_SPAWN_FAILED", format!("启动 Android Emulator 失败: {e}")))
}

/// Send one command to the Android Emulator TCP console (`127.0.0.1:<console_port>`).
pub fn send_console_command(console_port: u16, command: &str) -> Result<String, RpcErr> {
    let addr: SocketAddr = format!("127.0.0.1:{console_port}")
        .parse::<SocketAddr>()
        .map_err(|e| RpcErr::new("CONSOLE_ADDR", e.to_string()))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|e| RpcErr::new("CONSOLE_CONNECT", format!("连接模拟器控制台 (:{console_port}) 失败: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let mut reader = BufReader::new(stream.try_clone().map_err(|e| RpcErr::new("CONSOLE_IO", e.to_string()))?);
    let _ = read_until_ok(&mut reader);

    let token_path = home_dir().join(".emulator_console_auth_token");
    if let Ok(token) = fs::read_to_string(&token_path) {
        let t = token.trim();
        if !t.is_empty() {
            let _ = writeln!(stream, "auth {t}");
            let _ = stream.flush();
            let _ = read_until_ok(&mut reader);
        }
    }

    writeln!(stream, "{command}")
        .map_err(|e| RpcErr::new("CONSOLE_WRITE", format!("发送控制台命令失败: {e}")))?;
    let _ = stream.flush();
    let reply = read_until_ok(&mut reader);
    let _ = writeln!(stream, "quit");
    let _ = stream.flush();
    Ok(reply)
}

fn read_until_ok(reader: &mut BufReader<TcpStream>) -> String {
    let mut out = String::new();
    for _ in 0..64 {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                out.push_str(&line);
                let trimmed = line.trim();
                if trimmed == "OK" || trimmed.starts_with("KO:") {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_lists_clones_and_deletes_avd() {
        let root = tempfile::tempdir().unwrap();
        let sdk = root.path().join("sdk");
        let avd_home = root.path().join("avd");
        let img = sdk.join("system-images/android-34/google_apis/arm64-v8a");
        fs::create_dir_all(&img).unwrap();

        let spec = CreateDeviceSpec {
            name: "Pixel Test 1".to_owned(),
            preset: "pixel_8".to_owned(),
            system_image: "system-images;android-34;google_apis;arm64-v8a".to_owned(),
            device_type: String::new(),
            runtime_id: String::new(),
            width: 1080,
            height: 2400,
            dpi: 420,
            ram_mb: 4096,
            disk_mb: 6144,
        };

        let created = create_avd(
            &sdk,
            &avd_home,
            &spec,
            &["system-images;android-34;google_apis;arm64-v8a".to_owned()],
        )
        .unwrap();
        assert_eq!(created.id, "Pixel_Test_1");
        assert_eq!(created.width, 1080);

        let listed = list_avds(&avd_home);
        assert_eq!(listed.len(), 1);

        let cloned = clone_avd(&avd_home, "Pixel_Test_1", "Pixel Clone 2").unwrap();
        assert_eq!(cloned.id, "Pixel_Clone_2");
        assert_eq!(list_avds(&avd_home).len(), 2);

        delete_avd(&avd_home, "Pixel_Clone_2").unwrap();
        assert_eq!(list_avds(&avd_home).len(), 1);
    }
}
