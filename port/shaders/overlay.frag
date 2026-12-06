#version 330 core
// an RGBA sprite in a drawable-pixel rect, after the scene upscaler
// sharp bilinear: blend only across 1/prescale of a source texel, so an integer scale stays crisp
// and a fractional one (a Retina window that is not a whole multiple of 640x480) does not go soft
uniform sampler2D src;
uniform vec2 origin;    // rect origin in framebuffer pixels (bottom-left)
uniform vec2 size;      // rect size in framebuffer pixels
uniform vec2 src_size;  // sprite size in texels
out vec4 frag;
void main() {
    vec2 uv = (gl_FragCoord.xy - origin) / size;
    uv.y = 1.0 - uv.y;
    float prescale = max(floor(max(size.x / src_size.x, size.y / src_size.y) + 0.001), 1.0);
    vec2 tex = uv * src_size - 0.5;
    vec2 w = clamp((fract(tex) - 0.5) * prescale + 0.5, 0.0, 1.0);
    vec2 p = (floor(tex) + w + 0.5) / src_size;
    frag = texture(src, p);
}
