use crate::error::{AppError, AppResult};
use crate::fs_utils::copy_dir_recursive;
use crate::models::TemplateMeta;
use std::path::Path;

pub fn list_templates(templates_dir: &Path) -> AppResult<Vec<TemplateMeta>> {
    let manifest_path = templates_dir.join("manifest.json");
    if !manifest_path.exists() {
        return Ok(vec![]);
    }
    let raw = std::fs::read_to_string(&manifest_path)?;
    let list: Vec<TemplateMeta> = serde_json::from_str(&raw)
        .map_err(|e| AppError::Internal(format!("解析模板清单失败: {e}")))?;
    Ok(list)
}

pub fn instantiate_template(
    templates_dir: &Path,
    template_code: &str,
    dest_workspace: &Path,
) -> AppResult<TemplateMeta> {
    let templates = list_templates(templates_dir)?;
    let meta = templates
        .into_iter()
        .find(|t| t.code == template_code)
        .ok_or_else(|| AppError::NotFound(format!("未找到模板: {template_code}")))?;

    let src = templates_dir.join(&meta.code);
    if !src.exists() {
        return Err(AppError::NotFound(format!(
            "模板目录缺失: {}",
            src.display()
        )));
    }
    if !src.join(&meta.main_file).is_file() {
        return Err(AppError::NotFound(format!("模板缺少主文件 {}", meta.main_file)));
    }
    copy_dir_recursive(&src, dest_workspace)?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_manifest_entry_has_a_clean_standalone_skeleton() {
        let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../templates");
        let root = std::env::temp_dir().join(format!("matchtex-template-{}", uuid::Uuid::new_v4()));
        let entries = list_templates(&templates).unwrap();
        assert!(!entries.is_empty());
        for entry in entries {
            let dst = root.join(&entry.code);
            let meta = instantiate_template(&templates, &entry.code, &dst).unwrap();
            let content = std::fs::read_to_string(dst.join(meta.main_file)).unwrap();
            assert!(content.contains(r"\end{document}"));
            for marker in ["0.942", "14.6", "2022000000", "2600000", "92.8"] {
                assert!(!content.contains(marker), "{} contains {marker}", entry.code);
            }
        }
        assert!(instantiate_template(&templates, "does-not-exist", &root.join("missing")).is_err());
        assert!(!root.join("missing").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
