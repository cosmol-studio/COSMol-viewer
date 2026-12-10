uniform sampler2D u_color;
uniform sampler2D u_edges;
uniform sampler2D u_area;
uniform sampler2D u_search;
in vec2 v_uv;
in vec2 v_pixel;
in vec4 v_offsets[3];
out vec4 FragColor;

#if PASS == 0
float rgba_delta(vec4 a, vec4 b) {
    vec4 d = abs(a - b);
    return max(max(d.r, d.g), max(d.b, d.a));
}
#endif
void main() {
#if PASS == 0
    // Reference SMAA color-edge detection extended to premultiplied RGBA.
    // Alpha detects black silhouettes against transparent black as well.
    vec4 c = texture(u_color, v_uv);
    vec4 delta = vec4(rgba_delta(c, texture(u_color, v_offsets[0].xy)),
                      rgba_delta(c, texture(u_color, v_offsets[0].zw)),
                      rgba_delta(c, texture(u_color, v_offsets[1].xy)),
                      rgba_delta(c, texture(u_color, v_offsets[1].zw)));
    vec2 edges = step(vec2(SMAA_THRESHOLD), delta.xy);
    if (dot(edges, vec2(1)) == 0.0) discard;
    float maximum = max(max(delta.x, delta.y), max(delta.z, delta.w));
    maximum = max(maximum, rgba_delta(c, texture(u_color, v_offsets[2].xy)));
    maximum = max(maximum, rgba_delta(c, texture(u_color, v_offsets[2].zw)));
    edges *= step(vec2(maximum), SMAA_LOCAL_CONTRAST_ADAPTATION_FACTOR * delta.xy);
    FragColor = vec4(edges, 0, 0);
#elif PASS == 1
    FragColor = SMAABlendingWeightCalculationPS(v_uv, v_pixel, v_offsets, u_edges, u_area, u_search, vec4(0));
#else
    FragColor = SMAANeighborhoodBlendingPS(v_uv, v_offsets[0], u_color, u_edges);
#endif
}
