precision highp float;
precision highp int;

#ifdef USE_MULTISAMPLE_SILHOUETTES
uniform highp sampler2DMS u_texture;
uniform int u_sample_index;
#else
uniform highp sampler2D u_texture;
#endif
uniform bool u_outline;
uniform ivec2 u_origin;
uniform vec3 u_color;
uniform float u_width;
uniform float u_depth_jump;
uniform vec3 u_projection_depth;
uniform float u_sample_spacing;

#ifdef USE_DEPTH_CULLING
uniform highp usampler2D u_minimum_depth;
uniform int u_cull_radius;
uniform int u_cull_shift;
#endif

#ifdef USE_SCOPED_SILHOUETTES
#ifdef USE_MULTISAMPLE_SILHOUETTES
uniform highp usampler2DMS u_style_tags;
#else
uniform highp usampler2D u_style_tags;
#endif
uniform highp sampler2D u_styles;
uniform int u_style_columns;
uniform float u_scene_depth;
uniform float u_min_depth_jump;
uniform float u_width_scale;
#endif

out vec4 frag_color;

float eye_depth(float depth) {
    // Orthographic depth is linear. Perspective depth requires a reciprocal.
    if (u_projection_depth.z == 1.0) {
        return (u_projection_depth.y - (2.0 * depth - 1.0)) / u_projection_depth.x;
    }
    return u_projection_depth.y / (2.0 * depth - 1.0 + u_projection_depth.x);
}

#ifdef USE_DEPTH_CULLING
bool has_depth_candidate(ivec2 pixel, ivec2 last, float center, float center_eye_depth) {
    // At most 3x3 tiles conservatively cover the search square and every MSAA
    // sample. A nearer minimum only admits work; the exact edge rules remain below.
    ivec2 lo = max(pixel - ivec2(u_cull_radius), ivec2(0)) >> ivec2(u_cull_shift);
    ivec2 hi = min(pixel + ivec2(u_cull_radius), last) >> ivec2(u_cull_shift);
    uint center_bits = floatBitsToUint(center);
#ifdef USE_SCOPED_SILHOUETTES
    float jump = u_min_depth_jump * u_scene_depth;
#else
    float jump = u_depth_jump;
#endif
    for (int y = lo.y; y <= hi.y; ++y) {
        for (int x = lo.x; x <= hi.x; ++x) {
            uint nearest = texelFetch(u_minimum_depth, ivec2(x, y), 0).r;
            if (nearest >= center_bits) continue;
            // Background edges have no depth-jump threshold. Accept as soon as
            // any tile can meet the smallest active style's threshold.
            if (center >= 1.0 || !(center_eye_depth - eye_depth(uintBitsToFloat(nearest)) < jump)) return true;
        }
    }
    return false;
}
#endif

void main() {
    ivec2 pixel = ivec2(gl_FragCoord.xy) - u_origin;
#ifdef USE_MULTISAMPLE_SILHOUETTES
    // The draw's sample mask selects the same sample in the output attachment.
    int sample_index = u_sample_index;
    ivec2 last = textureSize(u_texture) - ivec2(1);
#else
    int sample_index = 0;
    if (!u_outline) {
        frag_color = texelFetch(u_texture, pixel, 0);
        return;
    }

    ivec2 last = textureSize(u_texture, 0) - ivec2(1);
#endif
    float center = texelFetch(u_texture, pixel, sample_index).r;
    float center_eye_depth = center < 1.0 ? eye_depth(center) : 0.0;
#ifdef USE_DEPTH_CULLING
    if (u_cull_shift > 0 && !has_depth_candidate(pixel, last, center, center_eye_depth)) discard;
#endif
    float nearest = center;
    float coverage = 0.0;
    vec3 color = u_color;
    float outer_radius = ceil(u_width);
    int radius = int(outer_radius);
    float radius_squared = outer_radius * outer_radius;
    // Use a disk-shaped neighborhood and draw on the farther side of a depth edge.
    for (int y = -radius; y <= radius; ++y) {
        for (int x = -radius; x <= radius; ++x) {
            float distance_squared = float(x * x + y * y);
            if (distance_squared > radius_squared) continue;
            ivec2 offset = ivec2(round(vec2(float(x), float(y)) * u_sample_spacing));
            ivec2 sample_pixel = clamp(pixel + offset, ivec2(0), last);
            float depth = texelFetch(u_texture, sample_pixel, sample_index).r;
            if (depth >= center || (coverage == 1.0 && depth >= nearest)) continue;
            float width = u_width;
            float jump = u_depth_jump;
            vec3 edge_color = u_color;
#ifdef USE_SCOPED_SILHOUETTES
            // The near side owns the line, including edges over the background.
            int tag = int(texelFetch(u_style_tags, sample_pixel, sample_index).r);
            ivec2 entry = ivec2(2 * (tag % u_style_columns), tag / u_style_columns);
            vec4 style = texelFetch(u_styles, entry, 0);
            if (style.a == 0.0) continue;
            width = min(style.a * u_width_scale, u_width);
            float style_radius = ceil(width);
            if (distance_squared > style_radius * style_radius) continue;
            edge_color = style.rgb;
#endif
            // Blend between the two neighboring integer radii, even below one pixel.
            float inner_radius = floor(width);
            float alpha = distance_squared <= inner_radius * inner_radius ? 1.0 : fract(width);
            if (alpha < coverage || (alpha == coverage && depth >= nearest)) continue;
#ifdef USE_SCOPED_SILHOUETTES
            jump = texelFetch(u_styles, entry + ivec2(1, 0), 0).r * u_scene_depth;
#endif
            if (center < 1.0 && center_eye_depth - eye_depth(depth) < jump) continue;
            nearest = depth;
            coverage = alpha;
            color = edge_color;
#ifndef USE_SCOPED_SILHOUETTES
            // A uniform style cannot change color, and full coverage cannot increase.
            // Scoped styles must keep searching for the nearest owning style.
            if (coverage == 1.0) {
                frag_color = vec4(color, coverage);
                return;
            }
#endif
        }
    }

    if (coverage == 0.0) discard;
    frag_color = vec4(color, coverage);
}
