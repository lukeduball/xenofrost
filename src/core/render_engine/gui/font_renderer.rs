use std::{collections::HashMap, error::Error, fs::File, io::BufReader};

use glam::{Vec2, Vec4};
use serde::{Deserialize, Serialize};

use crate::{
    core::render_engine::{
        gui::{GuiContext, GuiRenderer},
        texture::{Texture, create_texture_bind_group},
    },
    include_bytes_from_project_path, include_str_from_project_path,
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AtlasData {
    #[serde(rename = "type")]
    font_type: String,
    distance_range: Option<f32>,
    distance_range_middle: Option<f32>,
    size: f32,
    width: u32,
    height: u32,
    y_origin: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetricData {
    em_size: u32,
    line_height: f32,
    ascender: f32,
    descender: f32,
    underline_y: f32,
    underline_thickness: f32,
}

#[derive(Serialize, Deserialize)]
struct Bounds {
    left: f32,
    bottom: f32,
    right: f32,
    top: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CharacterData {
    unicode: u32,
    advance: f32,
    plane_bounds: Option<Bounds>,
    atlas_bounds: Option<Bounds>,
}

#[derive(Serialize, Deserialize)]
struct FontInformation {
    atlas: AtlasData,
    metrics: MetricData,
    glyphs: Vec<CharacterData>,
    kerning: Vec<String>,
}

pub struct CharacterSpecification {
    pub advance: f32,
    pub size: Option<Vec2>,
    pub position: Vec2,
    pub uv_bounds: Vec4,
}

impl CharacterSpecification {
    fn create_char_spec_from_char_info(
        char_info: CharacterData,
        atlas_width: u32,
        atlas_height: u32,
    ) -> Self {
        let mut size = None;
        let mut position = Vec2::new(0.0, 0.0);
        if let Some(plane_bounds) = char_info.plane_bounds {
            let width = plane_bounds.right - plane_bounds.left;
            let height = plane_bounds.bottom - plane_bounds.top;
            size = Some(Vec2::new(width, height));

            let x = plane_bounds.left;
            let y = plane_bounds.top;
            position = Vec2::new(x, y);
        }

        let mut uv_bounds = Vec4::splat(0.0);
        if let Some(atlas_bounds) = char_info.atlas_bounds {
            uv_bounds = Vec4::new(
                atlas_bounds.left / atlas_width as f32,
                atlas_bounds.top / atlas_height as f32,
                atlas_bounds.right / atlas_width as f32,
                atlas_bounds.bottom / atlas_height as f32,
            );
        }

        Self {
            advance: char_info.advance,
            size,
            position,
            uv_bounds,
        }
    }
}

pub enum TextRenderMode {
    Bitmap,
    Sdf,
}

pub struct FontSpecification {
    _atlas: AtlasData,
    _metrics: MetricData,
    pub text_render_mode: TextRenderMode,
    pub glyphs: HashMap<char, CharacterSpecification>,
    _kerning: Vec<String>,
}

impl FontSpecification {
    fn create_font_spec_from_font_info(font_info: FontInformation) -> Self {
        let mut glyphs_hash_map = HashMap::new();
        for character_data in font_info.glyphs {
            let character = char::from_u32(character_data.unicode).unwrap();
            let character_spec = CharacterSpecification::create_char_spec_from_char_info(
                character_data,
                font_info.atlas.width,
                font_info.atlas.height,
            );
            glyphs_hash_map.insert(character, character_spec);
        }

        let text_render_mode = if font_info.atlas.font_type == "sdf" {
            TextRenderMode::Sdf
        } else {
            TextRenderMode::Bitmap
        };

        Self {
            _atlas: font_info.atlas,
            _metrics: font_info.metrics,
            text_render_mode,
            glyphs: glyphs_hash_map,
            _kerning: font_info.kerning,
        }
    }
}

pub fn load_font_from_file(font_name: &str) -> Result<FontSpecification, Box<dyn Error>> {
    let font_path = format!("res/fonts/{}", font_name);
    let file = File::open(font_path)?;
    let reader = BufReader::new(file);
    let font_info: FontInformation = serde_json::from_reader(reader)?;
    let font_spec = FontSpecification::create_font_spec_from_font_info(font_info);
    Ok(font_spec)
}

pub enum DefaultFonts {
    OpenSans,
    OpenSansSDF,
}

pub fn get_font_from_defaults(
    font: DefaultFonts,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (FontSpecification, Texture) {
    match font {
        DefaultFonts::OpenSans => {
            let font_info: FontInformation =
                serde_json::from_str(include_str_from_project_path!("/res/fonts/opensans.json"))
                    .unwrap();
            let font_spec = FontSpecification::create_font_spec_from_font_info(font_info);
            let texture_atlas = Texture::from_bytes_no_gamma_correction(
                device,
                queue,
                include_bytes_from_project_path!("/res/fonts/opensans.png"),
                "OpenSans Font Atlas Texture",
            );
            (font_spec, texture_atlas)
        }
        DefaultFonts::OpenSansSDF => {
            let font_info: FontInformation = serde_json::from_str(include_str_from_project_path!(
                "/res/fonts/opensans-sdf.json"
            ))
            .unwrap();
            let font_spec = FontSpecification::create_font_spec_from_font_info(font_info);
            let texture_atlas = Texture::from_bytes_no_gamma_correction(
                device,
                queue,
                include_bytes_from_project_path!("/res/fonts/opensans-sdf.png"),
                "OpenSansSDF Font Atlas Texture",
            );
            (font_spec, texture_atlas)
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FontAtlasTextureId(pub u32);

pub fn register_font(
    font_spec: FontSpecification,
    font_texture_atlas: Texture,
    gui_context: &mut GuiContext,
    gui_renderer: &mut GuiRenderer,
    device: &wgpu::Device,
    texture_bind_group_layout: &wgpu::BindGroupLayout,
) -> FontAtlasTextureId {
    gui_context.font_metrics.push(font_spec);
    let texture_atlas_bind_group = create_texture_bind_group(
        device,
        "",
        texture_bind_group_layout,
        &font_texture_atlas.view,
        &font_texture_atlas.sampler,
    );
    gui_renderer
        .font_atlas_bind_groups
        .push(texture_atlas_bind_group);

    debug_assert_eq!(
        gui_context.font_metrics.len(),
        gui_renderer.font_atlas_bind_groups.len()
    );

    FontAtlasTextureId(gui_context.font_metrics.len() as u32 - 1)
}
