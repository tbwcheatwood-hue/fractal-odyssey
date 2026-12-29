#![allow(clippy::field_reassign_with_default)]
//! Integration coverage for export tile math, PNG scene metadata round trips
//! and export control clamping. No GPU is required here.

mod common;

use fractal_odyssey::export::{
    self, read_scene_document_from_png, tile_rects, write_png, write_png_with_scene, ExportControl,
    ExportProgress, PNG_SCENE_METADATA_KEY,
};
use fractal_odyssey::model::{FormulaId, ScenePreset};
use fractal_odyssey::state::{
    CustomFormulaRef, PresetMorph, SceneDocument, SCENE_DOCUMENT_SCHEMA_VERSION,
};
use image::RgbaImage;

fn sample_doc() -> SceneDocument {
    let mut scene = ScenePreset::default();
    scene.id = "png-round-trip".into();
    scene.name = "Cathédrale Étoilée ✨".into();
    scene.description = "Non-ASCII scene name for the metadata round trip".into();
    scene.formula = FormulaId::Mandelbulb;
    scene.fractal.power = 6.75;
    scene.camera.position = [1.5, -2.25, 3.125];
    let mut doc = SceneDocument::from_scene(scene);
    doc.preset_morph = Some(PresetMorph {
        from: "golden-cathedral".into(),
        to: "emerald-labyrinth".into(),
        t: 0.6,
        playing: false,
    });
    doc.custom_formula = Some(CustomFormulaRef {
        id: "sphere".into(),
        name: "Sphere".into(),
        source: "fn custom_de(p: vec3<f32>) -> Field { return Field(length(p) - 1.0, 0.0, 0.0, 1.0, 0.0); }".into(),
        revision: 2,
    });
    doc
}

fn sample_image(width: u32, height: u32) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            img.put_pixel(
                x,
                y,
                image::Rgba([
                    (x * 37 % 256) as u8,
                    (y * 53 % 256) as u8,
                    ((x + y) * 29 % 256) as u8,
                    if x == 0 && y == 0 { 128 } else { 255 },
                ]),
            );
        }
    }
    img
}

#[test]
fn tile_rects_cover_images_without_overlap_or_gaps() {
    let (w, h, tile) = (1000u32, 700u32, 256u32);
    let tiles = tile_rects(w, h, tile);
    assert_eq!(tiles.len(), 4 * 3);
    assert_eq!(tiles[0], [0, 0, 256, 256]);
    assert_eq!(*tiles.last().unwrap(), [768, 512, 232, 188]);
    let mut covered = vec![0u32; (w * h) as usize];
    for [x0, y0, tw, th] in &tiles {
        assert!(*x0 + *tw <= w && *y0 + *th <= h, "tile outside image");
        assert!(*tw > 0 && *th > 0, "empty tile");
        assert!(*tw <= tile && *th <= tile, "tile exceeds tile size");
        for y in *y0..(*y0 + *th) {
            for x in *x0..(*x0 + *tw) {
                let cell = &mut covered[(y * w + x) as usize];
                *cell += 1;
                assert_eq!(*cell, 1, "pixel ({x},{y}) covered more than once");
            }
        }
    }
    assert!(
        covered.iter().all(|c| *c == 1),
        "every pixel must be covered exactly once"
    );

    // Sum of tile areas equals the image area (no gaps, no overlaps).
    let area: u64 = tiles.iter().map(|r| r[2] as u64 * r[3] as u64).sum();
    assert_eq!(area, w as u64 * h as u64);

    // Exact multiple, single pixel, and tile-size clamping.
    let exact = tile_rects(1024, 512, 512);
    assert_eq!(exact, vec![[0, 0, 512, 512], [512, 0, 512, 512]]);

    let single = tile_rects(64, 64, 1); // clamped up to MIN_EXPORT_TILE (64)
    assert_eq!(single, vec![[0, 0, 64, 64]]);

    let clamped_high = tile_rects(8200, 1, 99_999); // clamped down to 2048
    assert_eq!(clamped_high.len(), 5);
    assert_eq!(*clamped_high.last().unwrap(), [8192, 0, 8, 1]);

    // 8K tile partition math: 8192x4320 at 512 px tiles -> 16 x 9 tiles.
    let eight_k = tile_rects(8192, 4320, 512);
    assert_eq!(eight_k.len(), 16 * 9);
    let area_8k: u64 = eight_k.iter().map(|r| r[2] as u64 * r[3] as u64).sum();
    assert_eq!(area_8k, 8192u64 * 4320u64);
    let zero = tile_rects(0, 0, 512);
    assert_eq!(zero, vec![[0, 0, 1, 1]]);
}

#[test]
fn png_scene_metadata_round_trip_preserves_scene_pixels_and_unicode() {
    let dir = common::temp_dir("png-meta");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("with-scene.png");
    let img = sample_image(37, 23);
    let mut doc = sample_doc();
    let fixes = doc.validate();
    assert!(
        fixes.is_empty(),
        "sample document needed validation fixes: {fixes:?}"
    );
    let bytes = write_png_with_scene(&path, &img, &doc).expect("write PNG with scene metadata");
    assert!(bytes > 0);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), bytes);

    let loaded = read_scene_document_from_png(&path).expect("read metadata from PNG");
    assert_eq!(loaded.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    assert_eq!(loaded.scene.id, "png-round-trip");
    assert_eq!(loaded.scene.name, "Cathédrale Étoilée ✨");
    assert_eq!(loaded.scene.formula, FormulaId::Mandelbulb);
    assert!((loaded.scene.fractal.power - 6.75).abs() < 1.0e-5);
    assert_eq!(loaded.scene.camera.position, [1.5, -2.25, 3.125]);
    assert_eq!(loaded.preset_morph, doc.preset_morph);
    assert_eq!(loaded.custom_formula, doc.custom_formula);

    let decoded = image::open(&path).expect("decode PNG").to_rgba8();
    assert_eq!(decoded.dimensions(), (37, 23));
    assert_eq!(decoded.as_raw(), img.as_raw(), "pixels must be unchanged");

    // The metadata key is the documented chunk keyword.
    let raw = std::fs::read(&path).unwrap();
    let key = PNG_SCENE_METADATA_KEY.as_bytes();
    assert!(
        raw.windows(key.len()).any(|w| w == key),
        "PNG should contain the {PNG_SCENE_METADATA_KEY} metadata keyword"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn png_without_or_with_corrupt_metadata_returns_readable_errors() {
    let dir = common::temp_dir("png-meta-errors");
    std::fs::create_dir_all(&dir).unwrap();
    let img = sample_image(8, 8);

    // Plain PNG (old write_png path) has no scene metadata.
    let plain = dir.join("plain.png");
    write_png(&plain, &img).expect("write plain PNG");
    let err = read_scene_document_from_png(&plain).expect_err("plain PNG has no scene metadata");
    assert!(!err.trim().is_empty());
    assert!(
        err.to_ascii_lowercase().contains("metadata") || err.to_ascii_lowercase().contains("scene"),
        "error should explain the missing metadata: {err}"
    );

    // Corrupt the embedded JSON in a valid PNG and make sure parsing fails
    // cleanly (either the chunk CRC or the JSON check rejects it).
    let with_meta = dir.join("with-meta.png");
    let doc = sample_doc();
    write_png_with_scene(&with_meta, &img, &doc).expect("write PNG with metadata");
    let mut raw = std::fs::read(&with_meta).unwrap();
    let key = PNG_SCENE_METADATA_KEY.as_bytes();
    let pos = raw
        .windows(key.len())
        .position(|w| w == key)
        .expect("metadata keyword present")
        + key.len();
    // The byte after the keyword is the NUL separator; the next byte starts
    // the JSON text (`{`). Replace the start of the JSON with invalid data.
    let corrupt_at = (pos + 1).min(raw.len() - 1);
    raw[corrupt_at] = b'X';
    let corrupt = dir.join("corrupt.png");
    std::fs::write(&corrupt, &raw).unwrap();
    let err =
        read_scene_document_from_png(&corrupt).expect_err("corrupt metadata must be rejected");
    assert!(!err.trim().is_empty());

    // Missing file is an error, never a panic.
    let missing = read_scene_document_from_png(&dir.join("does-not-exist.png"));
    assert!(missing.is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn write_png_with_scene_matches_plain_png_contract() {
    let dir = common::temp_dir("png-api");
    std::fs::create_dir_all(&dir).unwrap();
    let img = sample_image(5, 4);
    let doc = SceneDocument::default();
    let path_a = dir.join("scene.png");
    let path_b = dir.join("scene.alt.png");
    let bytes = write_png_with_scene(&path_a, &img, &doc).unwrap();
    assert_eq!(std::fs::metadata(&path_a).unwrap().len(), bytes);
    write_png_with_scene(&path_b, &img, &doc).unwrap();
    let a = read_scene_document_from_png(&path_a).unwrap();
    let b = read_scene_document_from_png(&path_b).unwrap();
    assert_eq!(a.scene.id, b.scene.id);
    assert_eq!(a.schema_version, SCENE_DOCUMENT_SCHEMA_VERSION);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_control_clamps_tile_size_motion_blur_and_cancel_flags() {
    let control = ExportControl::new();
    assert_eq!(control.tile_size(), 512);
    assert_eq!(control.motion_blur_subframes(), 1);
    assert!(!control.is_cancelled());
    assert!(!control.is_paused());

    control.set_tile_size(1);
    assert_eq!(control.tile_size(), 64);
    control.set_tile_size(65_536);
    assert_eq!(control.tile_size(), 2048);
    control.set_tile_size(768);
    assert_eq!(control.tile_size(), 768);

    control.set_motion_blur_subframes(0);
    assert_eq!(control.motion_blur_subframes(), 1);
    control.set_motion_blur_subframes(999);
    assert_eq!(control.motion_blur_subframes(), 16);
    control.set_motion_blur_subframes(4);
    assert_eq!(control.motion_blur_subframes(), 4);

    control.set_paused(true);
    assert!(control.is_paused());
    control.set_paused(false);
    control.cancel();
    assert!(control.is_cancelled());

    // Snapshot is readable and defaults are non-panicking.
    let snap = control.snapshot();
    assert_eq!(snap.tile_index, 0);
    assert!(!snap.active);
    let default_progress = ExportProgress::default();
    assert!(default_progress.eta_s().is_none());
    assert_eq!(default_progress.elapsed_s(), 0.0);
}

#[test]
fn encoder_listing_parsing_and_fallback_preference() {
    let listing = " V....D h264_nvenc          NVIDIA NVENC H.264 encoder\n \
                   V....D h264_vaapi          VAAPI H.264 encoder\n \
                   V....D h264_videotoolbox   VideoToolbox H.264 encoder\n \
                   V....D libx264             libx264 H.264 encoder\n";
    let listed = export::parse_available_h264_encoders(listing);
    assert!(listed.contains(&"h264_nvenc"));
    assert!(listed.contains(&"libx264"));
    assert_eq!(listed.first().copied(), Some("h264_nvenc"));

    // Preference is NVENC -> VAAPI -> VideoToolbox -> libx264, and a failed
    // smoke test skips that candidate.
    let chosen = export::preferred_h264_encoder(&listed, |enc| enc == "h264_vaapi");
    assert_eq!(chosen, "h264_vaapi");
    let fallback = export::preferred_h264_encoder(&listed, |_| false);
    assert_eq!(fallback, "libx264");
    let soft_only = export::preferred_h264_encoder(&["libx264"], |_| true);
    assert_eq!(soft_only, "libx264");
    let empty = export::preferred_h264_encoder(&[], |_| false);
    assert_eq!(empty, "libx264");
}
