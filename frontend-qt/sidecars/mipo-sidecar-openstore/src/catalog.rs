//! Offline-first curated catalog of cross-platform open-source applications with real releases.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuratedApp {
    pub forge: String,
    pub forge_base_url: String,
    pub repo_slug: String,
    pub name: String,
    pub summary: String,
    pub category: String,
    pub license: String,
    pub platforms: Vec<String>,
    pub stars_hint: u64,
}

fn app(
    forge: &str,
    base: &str,
    slug: &str,
    name: &str,
    summary: &str,
    category: &str,
    license: &str,
    platforms: &[&str],
    stars_hint: u64,
) -> CuratedApp {
    CuratedApp {
        forge: forge.to_string(),
        forge_base_url: base.to_string(),
        repo_slug: slug.to_string(),
        name: name.to_string(),
        summary: summary.to_string(),
        category: category.to_string(),
        license: license.to_string(),
        platforms: platforms.iter().map(|s| s.to_string()).collect(),
        stars_hint,
    }
}

pub fn curated_catalog() -> Vec<CuratedApp> {
    let gh = "https://api.github.com";
    let cb = "https://codeberg.org/api/v1";
    vec![
        app("github", gh, "zed-industries/zed", "Zed 极速编辑器", "Rust 编写的高性能多人协作代码编辑器，原生 GPU 渲染", "developer", "GPL-3.0 / Apache-2.0", &["macos-arm64", "macos-x64", "linux-x64", "windows-x64"], 58000),
        app("github", gh, "vscodium/vscodium", "VSCodium", "无遥测统计的社区纯正开源版 VS Code 发行版", "developer", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 27000),
        app("github", gh, "obsidianmd/obsidian-releases", "Obsidian", "本地优先的双链 Markdown 知识库与关系图谱笔记工作台", "productivity", "Freeware", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 24000),
        app("github", gh, "siyuan-note/siyuan", "思源笔记 SiYuan", "隐私优先的本地知识管理系统，支持块级引用与 Markdown 所见即所得", "productivity", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 31000),
        app("github", gh, "logseq/logseq", "Logseq", "以本地文件为核心的大纲笔记与双链知识管理平台", "productivity", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 35000),
        app("github", gh, "jgraph/drawio-desktop", "draw.io 桌面版", "离线流程图、系统架构图与 ER 建模绘图工具", "productivity", "Apache-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 54000),
        app("github", gh, "localsend/localsend", "LocalSend 局域网快传", "无需互联网的零配置跨平台局域网文件与文本互传工具", "utilities", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 60000),
        app("github", gh, "keepassxreboot/keepassxc", "KeePassXC", "本地加密密码库与硬件密钥管理客户端", "privacy", "GPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 22000),
        app("github", gh, "ollama/ollama", "Ollama", "在本地桌面环境零门槛运行各类开源大语言模型", "ai", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 135000),
        app("github", gh, "CherryHQ/cherry-studio", "Cherry Studio", "支持多模型服务商的跨平台桌面端 AI 对话与知识库工作台", "ai", "Apache-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 26000),
        app("github", gh, "jan-hq/jan", "Jan AI", "100% 离线开源本地大模型桌面对话与 OpenAI 兼容服务端", "ai", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 27000),
        app("github", gh, "usebruno/bruno", "Bruno API 客户端", "基于本地纯文本存储集合、对 Git 友好的离线 API 调试工具", "developer", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 33000),
        app("github", gh, "hoppscotch/hoppscotch", "Hoppscotch 桌面端", "轻量高性能的开源 REST / GraphQL / WebSocket 接口测试套件", "developer", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 69000),
        app("github", gh, "DBeaver/dbeaver", "DBeaver 社区版", "通用跨平台 SQL 数据库管理客户端与 ER 图工具", "developer", "Apache-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 42000),
        app("github", gh, "jesseduffield/lazygit", "Lazygit", "高效简洁的终端 Git 交互式可视化管理界面", "developer", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 57000),
        app("github", gh, "wezterm/wezterm", "WezTerm 终端", "Rust 构建、支持 GPU 加速与多路复用的跨平台现代化终端", "terminal", "MIT", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 20000),
        app("github", gh, "alacritty/alacritty", "Alacritty", "专注极致响应速度的跨平台 OpenGL 终端模拟器", "terminal", "Apache-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 58000),
        app("github", gh, "qbittorrent/qBittorrent", "qBittorrent", "轻量无广告的跨平台开源 BT/磁力下载客户端", "network", "GPL-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 30000),
        app("github", gh, "aria2/aria2", "aria2 下载引擎", "支持 HTTP/HTTPS/FTP/BT/Metalink 的超轻量多协议命令行下载器", "network", "GPL-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 36000),
        app("github", gh, "rustdesk/rustdesk", "RustDesk 远程桌面", "支持自建中继节点的全平台开源远程桌面控制工具", "network", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 85000),
        app("github", gh, "syncthing/syncthing", "Syncthing 文件同步", "去中心化点对点持续文件同步，无需第三方云盘中转", "privacy", "MPL-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 69000),
        app("github", gh, "ente-io/ente", "Ente 加密相册与验证器", "端到端加密开源照片备份与离线双因素认证工具", "privacy", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64", "android"], 18000),
        app("github", gh, "cryptomator/cryptomator", "Cryptomator", "跨平台客户端透明文件加密库，为云盘与本地目录提供安全保险箱", "privacy", "GPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 13000),
        app("github", gh, "iina/iina", "IINA 播放器", "基于 mpv 为 macOS 打造的现代化开源高清视频播放器", "media", "GPL-3.0", &["macos-arm64", "macos-x64"], 40000),
        app("github", gh, "HandBrake/HandBrake", "HandBrake 转码器", "开源跨平台视频格式批量转码与压制工具", "media", "GPL-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 19000),
        app("github", gh, "obsproject/obs-studio", "OBS Studio", "行业标准的开源跨平台屏幕录制与高清直播推流软件", "media", "GPL-2.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 62000),
        app("github", gh, "KDE/krita", "Krita 开源绘画", "面向概念设计、插画与漫画的专业级跨平台自由绘图软件", "media", "GPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 8000),
        app("github", gh, "AlistGo/alist", "AList 网盘挂载", "支持多存储后端的开源文件列表与 WebDAV 统一挂载程序", "utilities", "AGPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 46000),
        app("github", gh, "flameshot-org/flameshot", "Flameshot 截图标注", "强大易用的跨平台开源截图与即时标注工具", "utilities", "GPL-3.0", &["macos-arm64", "macos-x64", "windows-x64", "linux-x64"], 25000),
        app("github", gh, "Files-Community/Files", "Files 文件管理器", "现代化标签页界面与云盘集成的 Windows 开源文件管理器", "utilities", "MIT", &["windows-x64"], 36000),
        app("github", gh, "ImranR98/Obtainium", "Obtainium", "直接从上游发行页跟踪并更新 Android 开源安装包", "utilities", "GPL-3.0", &["android"], 10500),
        app("codeberg", cb, "Freeyourgadget/Gadgetbridge", "Gadgetbridge", "尊重隐私的可穿戴手环与蓝牙音频设备开源伴侣应用", "privacy", "AGPL-3.0", &["android"], 3200),
    ]
}

pub fn filter_curated_catalog(category: &str, query: &str, platform: &str) -> Vec<CuratedApp> {
    let cat = category.trim().to_ascii_lowercase();
    let q = query.trim().to_ascii_lowercase();
    let plat = platform.trim().to_ascii_lowercase();
    curated_catalog()
        .into_iter()
        .filter(|item| {
            if !cat.is_empty() && cat != "all" && item.category != cat {
                return false;
            }
            if !plat.is_empty()
                && plat != "all"
                && !item.platforms.iter().any(|p| p == &plat)
            {
                return false;
            }
            if !q.is_empty() {
                let blob = format!(
                    "{} {} {} {}",
                    item.name, item.repo_slug, item.summary, item.category
                )
                .to_ascii_lowercase();
                if !blob.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_catalog_filters_by_category_and_platform() {
        let all = curated_catalog();
        assert!(all.len() >= 30);
        assert!(!all.iter().any(|a| a.repo_slug.contains("clash")));
        let android_only = filter_curated_catalog("all", "", "android");
        assert!(android_only.iter().any(|a| a.repo_slug.contains("localsend")));
        let codeberg_items: Vec<_> = all.into_iter().filter(|a| a.forge == "codeberg").collect();
        assert!(!codeberg_items.is_empty());
    }
}
