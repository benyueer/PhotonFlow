use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use crate::data::document::AdjustmentStack;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub description: String,
    pub adjustments: AdjustmentStack,
}

impl Preset {
    pub fn from_current(name: &str, stack: &AdjustmentStack) -> Self {
        Self {
            name: name.to_string(),
            description: String::new(),
            adjustments: stack.clone(),
        }
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> Result<(), String> {
        let bytes = rmp_serde::to_vec(self)
            .map_err(|e| format!("序列化预设失败: {}", e))?;
        std::fs::write(path, bytes)
            .map_err(|e| format!("写入预设文件失败: {}", e))
    }

    pub fn load_from_file(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("读取预设文件失败: {}", e))?;
        rmp_serde::from_slice(&bytes)
            .map_err(|e| format!("解析预设文件失败: {}", e))
    }

    pub fn presets_dir() -> PathBuf {
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("photonflow");
        let dir = base.join("presets");
        std::fs::create_dir_all(&dir).ok();
        dir
    }

    pub fn list_presets() -> Vec<Preset> {
        let dir = Self::presets_dir();
        let mut presets = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map_or(false, |e| e == "preset") {
                    if let Ok(preset) = Self::load_from_file(&path) {
                        presets.push(preset);
                    }
                }
            }
        }
        presets.sort_by(|a, b| a.name.cmp(&b.name));
        presets
    }

    pub fn delete_file(name: &str) -> Result<(), String> {
        let path = Self::presets_dir().join(format!("{}.preset", name));
        std::fs::remove_file(path)
            .map_err(|e| format!("删除预设失败: {}", e))
    }
}
