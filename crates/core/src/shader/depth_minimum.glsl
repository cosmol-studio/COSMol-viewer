precision highp float;
precision highp int;

#ifdef USE_MULTISAMPLE_SILHOUETTES
uniform highp sampler2DMS u_depth;
uniform int u_samples;
#else
uniform highp sampler2D u_depth;
#endif

layout(location = 0) out highp uint FragColor;

void main() {
#ifdef USE_MULTISAMPLE_SILHOUETTES
    ivec2 last = textureSize(u_depth) - ivec2(1);
#else
    ivec2 last = textureSize(u_depth, 0) - ivec2(1);
#endif
    ivec2 origin = ivec2(gl_FragCoord.xy) * 2;
    float nearest = 1.0;
    for (int y = 0; y < 2; ++y) {
        for (int x = 0; x < 2; ++x) {
            ivec2 pixel = min(origin + ivec2(x, y), last);
#ifdef USE_MULTISAMPLE_SILHOUETTES
            for (int sample_index = 0; sample_index < u_samples; ++sample_index) {
                nearest = min(nearest, texelFetch(u_depth, pixel, sample_index).r);
            }
#else
            nearest = min(nearest, texelFetch(u_depth, pixel, 0).r);
#endif
        }
    }
    // Positive normalized depth has the same ordering as its unsigned float bits.
    // Integer storage preserves exact comparisons without float-render-target extensions.
    FragColor = floatBitsToUint(nearest);
}
