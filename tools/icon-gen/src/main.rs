//! Renders the Irys logo to PNG sizes and a Windows ICO.
//!
//! Usage: `cargo run -p irys-icon-gen -- assets/logo/irys.svg assets/logo/irys-small.svg assets/logo`
//!
//! The small variant (simpler shapes) is used for sizes up to 32 px, where
//! the full logo's details would blur together.

use std::error::Error;
use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};

const PNG_SIZES: [u32; 9] = [16, 24, 32, 48, 64, 128, 256, 512, 1024];
const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
const SMALL_MAX: u32 = 32;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [logo, small, out_dir] = args.as_slice() else {
        return Err("usage: irys-icon-gen <logo.svg> <logo-small.svg> <output-dir>".into());
    };
    let logo = load(Path::new(logo))?;
    let small = load(Path::new(small))?;
    let out_dir = PathBuf::from(out_dir);
    std::fs::create_dir_all(out_dir.join("png"))?;

    let tree_for = |size: u32| if size <= SMALL_MAX { &small } else { &logo };
    for size in PNG_SIZES {
        std::fs::write(out_dir.join("png").join(format!("irys-{size}.png")), render(tree_for(size), size)?)?;
    }
    let images: Vec<(u32, Vec<u8>)> =
        ICO_SIZES.iter().map(|&size| render(tree_for(size), size).map(|png| (size, png))).collect::<Result<_, _>>()?;
    std::fs::write(out_dir.join("irys.ico"), ico(&images))?;
    println!("wrote {} PNG files and irys.ico to {}", PNG_SIZES.len(), out_dir.display());
    Ok(())
}

fn load(path: &Path) -> Result<usvg::Tree, Box<dyn Error>> {
    let data = std::fs::read(path)?;
    Ok(usvg::Tree::from_data(&data, &usvg::Options::default())?)
}

fn render(tree: &usvg::Tree, size: u32) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or("invalid size")?;
    let scale = size as f32 / tree.size().width().max(tree.size().height());
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(pixmap.encode_png()?)
}

/// An ICO file with PNG-compressed images (supported since Windows Vista).
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        // A stored width or height of 0 means 256.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    out
}
