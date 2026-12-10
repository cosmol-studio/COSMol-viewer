precision highp float;
precision highp int;
uniform sampler2D u_color;
uniform vec2 u_output_size;
uniform ivec2 u_origin;
out vec4 FragColor;
void main() {
    ivec2 source_size = textureSize(u_color, 0);
    vec2 ratio = vec2(source_size) / u_output_size;
    vec2 low = vec2(ivec2(gl_FragCoord.xy) - u_origin) * ratio;
    vec2 high = low + ratio;
    ivec2 start = ivec2(floor(low));
    vec4 color = vec4(0);
    // A scale <= 4 can overlap at most five texels per axis, including fractional scales.
    for (int y = 0; y < 5; ++y) {
        float wy = max(0.0, min(high.y, float(start.y + y + 1)) - max(low.y, float(start.y + y)));
        if (wy == 0.0) continue;
        for (int x = 0; x < 5; ++x) {
            float wx = max(0.0, min(high.x, float(start.x + x + 1)) - max(low.x, float(start.x + x)));
            if (wx == 0.0) continue;
            color += wx * wy * texelFetch(u_color, clamp(start + ivec2(x, y), ivec2(0), source_size - 1), 0);
        }
    }
    // Scene colors are premultiplied; filter RGBA together to avoid transparent fringes.
    FragColor = color / (ratio.x * ratio.y);
}
