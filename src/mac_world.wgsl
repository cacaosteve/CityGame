struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

struct FragmentOut {
    @location(0) color: vec4<f32>,
    @location(1) palette_index: vec4<u32>,
};

struct PaletteLookup {
    colors: array<vec4<f32>, 256>,
};

@vertex
fn vs_main(input: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(input.position, 0.0, 1.0);
    out.uv = input.uv;
    out.color = input.color;
    return out;
}

@group(0) @binding(0) var sprite_texture: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;
@group(1) @binding(0) var sprite_indices: texture_2d<f32>;
@group(1) @binding(1) var<uniform> palette_lookup: PaletteLookup;

@fragment
fn fs_main(input: VertexOut) -> FragmentOut {
    let texel = textureSample(sprite_texture, sprite_sampler, input.uv);
    if texel.a < 0.5 {
        discard;
    }
    let source = textureLoad(
        sprite_indices,
        vec2<i32>(input.uv * vec2<f32>(textureDimensions(sprite_indices))),
        0,
    );
    var out: FragmentOut;
    let source_known = source.g > 0.5 && texel.a >= 0.999;
    let index = u32(round(source.r * 255.0));
    let animated = (index >= 155u && index <= 203u) || (index >= 224u && index <= 238u);
    let known_for_shadow = source_known
        && all(input.color == vec4<f32>(1.0));
    out.color = select(
        texel * input.color,
        palette_lookup.colors[index] * input.color,
        source_known && animated,
    );
    out.palette_index = vec4<u32>(index, select(0u, 1u, known_for_shadow), 0u, 255u);
    return out;
}
