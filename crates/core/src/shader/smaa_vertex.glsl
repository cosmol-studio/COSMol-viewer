out vec2 v_uv;
out vec2 v_pixel;
out vec4 v_offsets[3];
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    v_uv = 0.5 * p + 0.5;
    gl_Position = vec4(p, 0, 1);
#if PASS == 0
    SMAAEdgeDetectionVS(v_uv, v_offsets);
#elif PASS == 1
    SMAABlendingWeightCalculationVS(v_uv, v_pixel, v_offsets);
#else
    SMAANeighborhoodBlendingVS(v_uv, v_offsets[0]);
#endif
}
