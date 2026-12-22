use crate::error::HostError;
use serde_json::{Value, json};
use std::fs;
use std::path::{Component, Path, PathBuf};

const FILES_MAX: usize = 20;
const FILE_MAX_BYTES: u64 = 64 * 1024;

/// Reads a browser-compatible SKILL.md and its small text attachments.
pub fn read_skill(path: &Path, folder: bool) -> Result<Value, HostError> {
    let folder_path = if folder {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| HostError::new("SKILL_INVALID", "Skill file has no parent"))?
    };
    let markdown = if folder {
        folder_path.join("SKILL.md")
    } else {
        path.to_path_buf()
    };
    let text = read_text(&markdown, "SKILL_MD_NOT_FOUND")?;
    let parsed = parse_skill_markdown(
        &text,
        folder_path
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("skill"),
    );
    let mut files = Vec::new();
    if folder {
        collect_files(&folder_path, &markdown, &mut files)?;
    }
    Ok(json!({
        "name": parsed.name,
        "description": parsed.description,
        "triggers": parsed.triggers,
        "body": parsed.body,
        "files": files,
    }))
}

/// Writes a skill draft to `<parent>/<normalized-name>/`.
pub fn write_skill(parent: &Path, skill: &Value) -> Result<Value, HostError> {
    let raw_name = skill.get("name").and_then(Value::as_str).unwrap_or("skill");
    let name = skill_name(raw_name);
    if name.is_empty() {
        return Err(HostError::new("SKILL_INVALID", "Skill name is invalid"));
    }
    let folder = parent.join(&name);
    fs::create_dir_all(&folder)
        .map_err(|error| HostError::new("FILE_WRITE_FAILED", error.to_string()))?;
    let description = skill
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let body = skill
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let triggers = string_list(skill.get("triggers"));
    let markdown = skill_markdown(&name, description, &triggers, body);
    write_file(&folder.join("SKILL.md"), markdown.as_bytes())?;

    let Some(files) = skill.get("files").and_then(Value::as_array) else {
        return Ok(json!({"saved": true, "path": folder.to_string_lossy()}));
    };
    if files.len() > FILES_MAX {
        return Err(HostError::new(
            "SKILL_TOO_MANY_FILES",
            "A skill has at most 20 attached files",
        ));
    }
    for item in files {
        let relative = item.get("path").and_then(Value::as_str).unwrap_or("");
        let target = safe_child(&folder, relative)?;
        let content = item.get("content").and_then(Value::as_str).unwrap_or("");
        if content.len() as u64 > FILE_MAX_BYTES {
            return Err(HostError::new(
                "SKILL_FILE_TOO_LARGE",
                "A skill attachment is at most 64 KB",
            ));
        }
        if content.contains('\0') {
            return Err(HostError::new(
                "SKILL_BINARY_FILE",
                "Binary skill attachments are not allowed",
            ));
        }
        write_file(&target, content.as_bytes())?;
    }
    Ok(json!({"saved": true, "path": folder.to_string_lossy()}))
}

#[derive(Debug)]
struct ParsedSkill {
    name: String,
    description: String,
    triggers: Vec<String>,
    body: String,
}

fn parse_skill_markdown(text: &str, fallback: &str) -> ParsedSkill {
    let (front, body) = split_frontmatter(text);
    let values = front.unwrap_or_default();
    let name = skill_name(values.get("name").map(String::as_str).unwrap_or(fallback));
    let body = body.trim().to_owned();
    let description = values
        .get("description")
        .cloned()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            body.lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| name.clone());
    ParsedSkill {
        name,
        description,
        triggers: values
            .get("triggers")
            .map_or_else(Vec::new, |value| parse_list(value)),
        body,
    }
}

fn split_frontmatter(text: &str) -> (Option<std::collections::BTreeMap<String, String>>, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (None, text);
    };
    let Some(end) = rest.find("\n---") else {
        return (None, text);
    };
    let front = &rest[..end];
    let body_start = end + "\n---".len();
    let body = rest[body_start..]
        .strip_prefix('\n')
        .or_else(|| rest[body_start..].strip_prefix("\r\n"))
        .unwrap_or(&rest[body_start..]);
    let mut values = std::collections::BTreeMap::new();
    let mut current_list = String::new();
    let mut current_key = String::new();
    for line in front.lines() {
        let trimmed = line.trim();
        if let Some(item) = trimmed.strip_prefix("- ") {
            if !current_key.is_empty() {
                if !current_list.is_empty() {
                    current_list.push('|');
                }
                current_list.push_str(item.trim().trim_matches(['\'', '"']));
            }
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            if !current_key.is_empty() && !current_list.is_empty() {
                values.insert(current_key.clone(), current_list.clone());
            }
            current_key = key.trim().to_lowercase();
            current_list.clear();
            values.insert(
                current_key.clone(),
                value.trim().trim_matches(['\'', '"']).to_owned(),
            );
        }
    }
    if !current_key.is_empty() && !current_list.is_empty() {
        values.insert(current_key, current_list);
    }
    (Some(values), body)
}

fn parse_list(value: &str) -> Vec<String> {
    let value = value.trim();
    let value = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(value);
    value
        .split(['|', ','])
        .map(|item| item.trim().trim_matches(['\'', '"']).to_owned())
        .filter(|item| !item.is_empty())
        .take(30)
        .collect()
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .take(30)
            .collect(),
        Some(Value::String(value)) => parse_list(value),
        _ => Vec::new(),
    }
}

fn skill_name(raw: &str) -> String {
    let mut name = String::new();
    let mut dash = false;
    for ch in raw.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            if name.len() < 64 {
                name.push(ch);
            }
            dash = false;
        } else if !name.is_empty() && !dash && name.len() < 64 {
            name.push('-');
            dash = true;
        }
    }
    name.trim_end_matches('-').to_owned()
}

fn skill_markdown(name: &str, description: &str, triggers: &[String], body: &str) -> String {
    let mut result = format!(
        "---\nname: {name}\ndescription: {}\n",
        yaml_text(description)
    );
    if !triggers.is_empty() {
        result.push_str("triggers:\n");
        for trigger in triggers {
            result.push_str("  - ");
            result.push_str(&yaml_text(trigger));
            result.push('\n');
        }
    }
    result.push_str("---\n\n");
    result.push_str(body);
    result.push('\n');
    result
}

fn yaml_text(value: &str) -> String {
    if value.chars().any(|ch| ":#[]{}\n\r\t".contains(ch))
        || value.starts_with(['-', '@', '`', '%'])
    {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        value.to_owned()
    }
}

fn collect_files(folder: &Path, markdown: &Path, output: &mut Vec<Value>) -> Result<(), HostError> {
    let mut paths = Vec::new();
    collect_paths(folder, &mut paths)?;
    paths.sort();
    for file in paths {
        if file == markdown {
            continue;
        }
        if output.len() >= FILES_MAX {
            return Err(HostError::new(
                "SKILL_TOO_MANY_FILES",
                "A skill has at most 20 attached files",
            ));
        }
        let metadata = fs::metadata(&file)
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        if metadata.len() > FILE_MAX_BYTES {
            return Err(HostError::new(
                "SKILL_FILE_TOO_LARGE",
                "A skill attachment is at most 64 KB",
            ));
        }
        let content = read_text(&file, "FILE_READ_FAILED")?;
        if content.contains('\0') {
            continue;
        }
        let relative = file
            .strip_prefix(folder)
            .map_err(|_| HostError::new("SKILL_INVALID", "Skill attachment path is invalid"))?;
        output.push(
            json!({"path": relative.to_string_lossy().replace('\\', "/"), "content": content}),
        );
    }
    Ok(())
}

fn collect_paths(folder: &Path, output: &mut Vec<PathBuf>) -> Result<(), HostError> {
    let mut entries = fs::read_dir(folder)
        .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if matches!(name.as_ref(), ".git" | "node_modules" | ".DS_Store") {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())
            .map_err(|error| HostError::new("FILE_READ_FAILED", error.to_string()))?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            collect_paths(&entry.path(), output)?;
        } else if metadata.is_file() {
            output.push(entry.path());
        }
    }
    Ok(())
}

fn read_text(path: &Path, code: &str) -> Result<String, HostError> {
    let bytes = fs::read(path).map_err(|error| HostError::new(code, error.to_string()))?;
    String::from_utf8(bytes)
        .map_err(|_| HostError::new("SKILL_BINARY_FILE", "Skill files must be UTF-8 text"))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), HostError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| HostError::new("FILE_WRITE_FAILED", error.to_string()))?;
    }
    fs::write(path, bytes).map_err(|error| HostError::new("FILE_WRITE_FAILED", error.to_string()))
}

fn safe_child(root: &Path, relative: &str) -> Result<PathBuf, HostError> {
    let path = Path::new(relative);
    if path.is_absolute()
        || relative.trim().is_empty()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(HostError::new(
            "SKILL_PATH_INVALID",
            "Skill attachment path escapes its folder",
        ));
    }
    Ok(root.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_frontmatter_and_lists_text_files() {
        let root = std::env::temp_dir().join(format!("mipo-skill-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(
            root.join("SKILL.md"),
            "---\nname: My Skill\ndescription: demo\ntriggers:\n  - one\n  - two\n---\n\n# Body\n",
        )
        .unwrap();
        fs::write(root.join("nested/a.txt"), "hello").unwrap();
        let result = read_skill(&root, true).unwrap();
        assert_eq!(result["name"], "my-skill");
        assert_eq!(result["files"][0]["path"], "nested/a.txt");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_attachment_traversal() {
        let result = safe_child(Path::new("/tmp/skill"), "../secret");
        assert!(result.is_err());
    }
}
