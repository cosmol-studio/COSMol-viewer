precision highp float;
precision highp int;

uniform highp usampler2D u_minimum;
layout(location = 0) out highp uint FragColor;

void main() {
    ivec2 last = textureSize(u_minimum, 0) - ivec2(1);
    ivec2 origin = ivec2(gl_FragCoord.xy) * 2;
    uint nearest = texelFetch(u_minimum, min(origin, last), 0).r;
    nearest = min(nearest, texelFetch(u_minimum, min(origin + ivec2(1, 0), last), 0).r);
    nearest = min(nearest, texelFetch(u_minimum, min(origin + ivec2(0, 1), last), 0).r);
    nearest = min(nearest, texelFetch(u_minimum, min(origin + ivec2(1, 1), last), 0).r);
    FragColor = nearest;
}
