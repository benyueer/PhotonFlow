use anyhow::Result;
use std::path::Path;
use crate::data::document::Document;
use crate::engine::pipeline::AdjustmentPipeline;

pub struct ExportOptions {
    pub format: ExportFormat,
    pub quality: u8,
}

pub enum ExportFormat {
    Jpeg,
    Png,
    Tiff,
}

/// Export document using the SAME pipeline as preview.
/// This ensures preview == export (no divergence).
pub fn export_document(
    doc: &Document,
    pipeline: &mut AdjustmentPipeline,
    path: &Path,
    options: &ExportOptions,
) -> Result<()> {
    let image_data = doc.image().as_rgba();

    // Use the same pipeline as preview rendering
    let processed = pipeline.execute(image_data);

    let width = doc.width();
    let height = doc.height();
    let img = image::RgbaImage::from_raw(width, height, processed)
        .ok_or_else(|| anyhow::anyhow!("Failed to create image"))?;

    match options.format {
        ExportFormat::Jpeg => {
            img.save_with_format(path, image::ImageFormat::Jpeg)?;
        }
        ExportFormat::Png => {
            img.save(path)?;
        }
        ExportFormat::Tiff => {
            img.save_with_format(path, image::ImageFormat::Tiff)?;
        }
    }

    Ok(())
}
