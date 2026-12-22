use glam::Vec2;
use image::GenericImageView;
use wgpu::BindGroupDescriptor;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct TextureId(pub u32);

pub struct TextureCoordUtil {
    width: u32,
    height: u32,
}

impl TextureCoordUtil {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn get_texture_coord_from_pixels(&self, x_pixel: u32, y_pixel: u32) -> Vec2 {
        Vec2 {
            x: x_pixel as f32 / self.width as f32,
            y: y_pixel as f32 / self.height as f32,
        }
    }
}

pub struct TextureAtlasUtil {
    atlas_width: u32,
    atlas_height: u32,
    texture_coord_util: TextureCoordUtil,
}

impl TextureAtlasUtil {
    pub fn new(
        atlas_width: u32,
        atlas_height: u32,
        texture_width: u32,
        texture_height: u32,
    ) -> Self {
        Self {
            atlas_width,
            atlas_height,
            texture_coord_util: TextureCoordUtil::new(texture_width, texture_height),
        }
    }

    pub fn get_texture_coords_from_atlas_coords(
        &self,
        atlas_x_index: u32,
        atlas_y_index: u32,
    ) -> Vec2 {
        self.texture_coord_util.get_texture_coord_from_pixels(
            self.atlas_width * atlas_x_index,
            self.atlas_height * atlas_y_index,
        )
    }

    pub fn get_atlas_size_in_tex_coords(&self) -> Vec2 {
        self.texture_coord_util
            .get_texture_coord_from_pixels(self.atlas_width, self.atlas_width)
    }
}

pub struct Texture {
    pub _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub width: u32,
    pub height: u32,
}

impl Texture {
    pub fn from_bytes(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        label: &str,
    ) -> Self {
        let img = image::load_from_memory(bytes).unwrap();
        Self::from_image(
            device,
            queue,
            &img,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            Some(label),
        )
    }

    pub fn from_bytes_no_gamma_correction(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        label: &str,
    ) -> Self {
        let img = image::load_from_memory(bytes).unwrap();
        Self::from_image(
            device,
            queue,
            &img,
            wgpu::TextureFormat::Rgba8Unorm,
            Some(label),
        )
    }

    pub fn from_bytes_with_texture_format(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        texture_format: wgpu::TextureFormat,
        label: &str,
    ) -> Self {
        let img = image::load_from_memory(bytes).unwrap();
        Self::from_image(device, queue, &img, texture_format, Some(label))
    }

    pub fn from_image(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        img: &image::DynamicImage,
        texture_format: wgpu::TextureFormat,
        label: Option<&str>,
    ) -> Self {
        let rbga = img.to_rgba8();
        let dimensions = img.dimensions();

        let size = wgpu::Extent3d {
            width: dimensions.0,
            height: dimensions.1,
            depth_or_array_layers: 1,
        };

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        queue.write_texture(
            wgpu::ImageCopyTexture {
                aspect: wgpu::TextureAspect::All,
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
            },
            &rbga,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * dimensions.0),
                rows_per_image: Some(dimensions.1),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        Self {
            _texture: texture,
            view,
            sampler,
            width: dimensions.0,
            height: dimensions.1,
        }
    }
}

pub fn create_texture_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Texture Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

    texture_bind_group_layout
}

pub fn create_texture_bind_group(
    device: &wgpu::Device,
    label: &str,
    bind_group_layout: &wgpu::BindGroupLayout,
    texture_view: &wgpu::TextureView,
    texture_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let texture_bind_group = device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout: bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(texture_sampler),
            },
        ],
    });

    texture_bind_group
}
