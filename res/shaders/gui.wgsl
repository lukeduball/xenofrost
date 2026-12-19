struct ScreenSizeUniform {
    logical_size: vec2<f32>,
    _padding: vec2<f32>
}

@group(0) @binding(0) var<uniform> screen_size: ScreenSizeUniform;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) fill_color: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) corner_radii: vec4<f32>,
    @location(6) border_width: f32,
    @location(7) @interpolate(flat) mode: u32
};

struct InstanceInput {
    @location(0) position: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv_bounds: vec4<f32>,
    @location(3) fill_color: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) corner_radii: vec4<f32>,
    @location(6) border_width: f32,
    @location(7) mode: u32,
};

var<private> VERTICES: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2(0.0, 0.0),
    vec2(0.0, 1.0),
    vec2(1.0, 0.0),
    vec2(1.0, 1.0),
);

var<private> INDICES: array<u32, 6> = array<u32, 6>(
    0, 1, 2,
    1, 3, 2
);

@vertex
fn vs_main(
    instance: InstanceInput,
    @builtin(vertex_index) vertex_index : u32
) -> VertexOutput {
    var out: VertexOutput;
    let index = INDICES[vertex_index];

    let pixel_position = instance.position + VERTICES[index] * instance.size;

    let ndc_x = (pixel_position.x / screen_size.logical_size.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (pixel_position.y / screen_size.logical_size.y) * 2.0;

    out.clip_position = vec4(ndc_x, ndc_y, 0.0, 1.0);
    
    out.local_pos = (VERTICES[index].xy - 0.5) * instance.size;
    out.half_size = instance.size * 0.5;
    out.uv = mix(instance.uv_bounds.xy, instance.uv_bounds.zw, VERTICES[index]);
    out.fill_color = instance.fill_color;
    out.border_color = instance.border_color;
    out.corner_radii = instance.corner_radii;
    out.border_width = instance.border_width;
    out.mode = instance.mode;

    return out;
}

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, radii: vec4<f32>) -> f32 {
    // Select radius based on quadrant: radii = [tl, tr, br, bl]
    let r_top = select(radii.x, radii.y, p.x > 0.0);
    let r_bot = select(radii.w, radii.z, p.x > 0.0);
    let r = select(r_top, r_bot, p.y > 0.0);

    let q = abs(p) - half_size + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

@group(1) @binding(0)
var font_texture: texture_2d<f32>;
@group(1) @binding(1)
var font_texture_sampler: sampler;

@group(2) @binding(0)
var texture: texture_2d<f32>;
@group(2) @binding(1)
var texture_sampler: sampler;

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Bitmap Glyph Atlas Mode
    if (in.mode == 2u) {
        let alpha = textureSampleLevel(font_texture, font_texture_sampler, in.uv, 0.0).r;
        return vec4<f32>(in.fill_color.rgb, in.fill_color.a * alpha);
    }

    // SDF Bitmap Glyph Atlas Mode
    if (in.mode == 3u) {
        let distance = textureSampleLevel(font_texture, font_texture_sampler, in.uv, 0.0).r;
        let aa = fwidth(distance);
        let alpha = smoothstep(-aa, aa, distance);
        return vec4<f32>(in.fill_color.rgb, in.fill_color.a * alpha);
    }

    // The base fill is set by the texture if the mode is 1. Any other mode uses the fill color
    var base_fill = in.fill_color;
    if (in.mode == 1u) {
        base_fill = base_fill * textureSampleLevel(texture, texture_sampler, in.uv, 0.0);
    }

    let distance = sd_rounded_box(in.local_pos, in.half_size, in.corner_radii);
    let aa = fwidth(distance);

    let outer_alpha = 1.0 - smoothstep(-aa, aa, distance);
    if (outer_alpha <= 0.0) {
        discard;
    }

    var color = base_fill;
    if (in.border_width > 0.0) {
        let border_blend = smoothstep(-in.border_width - aa, -in.border_width + aa, distance);
        color = mix(base_fill, in.border_color, border_blend);
    }

    return vec4<f32>(color.rgb, color.a * outer_alpha);
}