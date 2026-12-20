//! Native desktop file picker for playlist covers and portable playlist JSON imports.
//! Paths stay native; the renderer receives only basename, inferred MIME type and bounded bytes.
use crate::{browser::verification::require_main, state::RuntimeState};
use serde::{Deserialize, Serialize};
use tauri::{State, Webview};

#[cfg(desktop)]
const MAX_LOCAL_FILE_BYTES: usize = 5 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PickFileKind {
    PlaylistCover,
    PlaylistJson,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PickedLocalFile {
    pub name: String,
    pub mime_type: String,
    pub bytes_base64: String,
}

#[cfg(desktop)]
struct PickerSpec {
    title: &'static str,
    filter_name: &'static str,
    extensions: &'static [&'static str],
    max_bytes: usize,
    allow_empty: bool,
    size_error: &'static str,
}

#[cfg(desktop)]
fn picker_spec(kind: PickFileKind) -> PickerSpec {
    match kind {
        PickFileKind::PlaylistCover => PickerSpec {
            title: "选择歌单封面",
            filter_name: "图片文件",
            extensions: &["jpg", "jpeg", "png", "webp"],
            max_bytes: MAX_LOCAL_FILE_BYTES,
            allow_empty: false,
            size_error: "封面图片大小需在 5 MB 以内。",
        },
        PickFileKind::PlaylistJson => PickerSpec {
            title: "导入歌单",
            filter_name: "JSON 歌单文件",
            extensions: &["json"],
            max_bytes: MAX_LOCAL_FILE_BYTES,
            allow_empty: true,
            size_error: "歌单文件不能超过 5 MB。",
        },
    }
}

#[cfg(desktop)]
fn infer_mime_type(path: &std::path::Path) -> &'static str {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return "";
    };
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "json" => "application/json",
        _ => "",
    }
}

#[cfg(desktop)]
fn read_picked_file(path: &std::path::Path, kind: PickFileKind) -> Result<PickedLocalFile, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::io::Read;

    let spec = picker_spec(kind);
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or("所选文件名无效。")?
        .to_owned();
    let file = std::fs::File::open(path).map_err(|_| "无法读取所选文件。")?;
    let metadata = file.metadata().map_err(|_| "无法读取所选文件。")?;
    if !metadata.is_file() {
        return Err("请选择有效的文件。".into());
    }
    let mut bytes = Vec::new();
    file.take(spec.max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "无法读取所选文件。")?;
    if bytes.len() > spec.max_bytes || (!spec.allow_empty && bytes.is_empty()) {
        return Err(spec.size_error.into());
    }
    Ok(PickedLocalFile {
        name,
        mime_type: infer_mime_type(path).to_owned(),
        bytes_base64: STANDARD.encode(&bytes),
    })
}

#[tauri::command]
pub async fn pick_local_file(
    webview: Webview,
    state: State<'_, RuntimeState>,
    kind: PickFileKind,
) -> Result<Option<PickedLocalFile>, String> {
    require_main(&webview)?;
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;

        let _picker = state
            .downloads
            .picker
            .try_lock()
            .map_err(|_| "文件选择窗口已打开。")?;
        let spec = picker_spec(kind);
        let selected = tauri::async_runtime::spawn_blocking(move || {
            webview
                .dialog()
                .file()
                .set_title(spec.title)
                .add_filter(spec.filter_name, spec.extensions)
                .blocking_pick_file()
        })
        .await
        .map_err(|_| "文件选择窗口异常。")?;
        let Some(selected) = selected else {
            return Ok(None);
        };
        let path = selected
            .into_path()
            .map_err(|_| "此平台不支持当前文件入口。")?;
        tauri::async_runtime::spawn_blocking(move || read_picked_file(&path, kind))
            .await
            .map_err(|_| "读取所选文件失败。")?
            .map(Some)
    }
    #[cfg(mobile)]
    {
        let _ = (state, kind);
        Err("此运行端不支持桌面文件选择窗口。".into())
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[test]
    fn reads_bounded_cover_and_playlist_files_with_basename_only() {
        let root = std::env::temp_dir().join(format!("am-pick-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();

        let cover_path = root.join("Album Cover.PNG");
        let cover_bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        std::fs::write(&cover_path, &cover_bytes).unwrap();
        let cover = read_picked_file(&cover_path, PickFileKind::PlaylistCover).unwrap();
        assert_eq!(cover.name, "Album Cover.PNG");
        assert_eq!(cover.mime_type, "image/png");
        assert_eq!(STANDARD.decode(&cover.bytes_base64).unwrap(), cover_bytes);

        let json_path = root.join("playlist.json");
        let json_bytes = br#"{"format":"any-music-playlist"}"#;
        std::fs::write(&json_path, json_bytes).unwrap();
        let playlist = read_picked_file(&json_path, PickFileKind::PlaylistJson).unwrap();
        assert_eq!(playlist.name, "playlist.json");
        assert_eq!(playlist.mime_type, "application/json");
        assert_eq!(STANDARD.decode(&playlist.bytes_base64).unwrap(), json_bytes);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_empty_cover_oversized_files_and_directories() {
        let root = std::env::temp_dir().join(format!("am-pick-err-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();

        let empty_cover = root.join("empty.jpg");
        std::fs::write(&empty_cover, b"").unwrap();
        assert!(read_picked_file(&empty_cover, PickFileKind::PlaylistCover).is_err());

        let oversized_cover = root.join("big.webp");
        std::fs::write(&oversized_cover, vec![0u8; MAX_LOCAL_FILE_BYTES + 1]).unwrap();
        assert!(read_picked_file(&oversized_cover, PickFileKind::PlaylistCover).is_err());

        let oversized_json = root.join("big.json");
        std::fs::write(&oversized_json, vec![b' '; MAX_LOCAL_FILE_BYTES + 1]).unwrap();
        assert!(read_picked_file(&oversized_json, PickFileKind::PlaylistJson).is_err());

        assert!(read_picked_file(&root, PickFileKind::PlaylistJson).is_err());
        assert!(read_picked_file(&root.join("missing.json"), PickFileKind::PlaylistJson).is_err());

        std::fs::remove_dir_all(root).unwrap();
    }
}
