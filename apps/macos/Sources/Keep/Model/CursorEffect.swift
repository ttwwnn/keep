import Foundation

/// An effect drawn where the cursor jumps, after the Rex's eight: libghostty runs it as a custom shader (Ghostty's
/// `custom-shader`, GLSL with the cursor's own uniforms) over the terminal it has drawn.
///
/// Off unless the person picks one (palette ▸ Cursor effect…): colour on the screen is information (PRODUCT.md), and
/// this is a liking, not something every terminal should wear. Each draws for a fraction of a second after the cursor
/// moves more than a letter's width — a line, a jump, a pane's worth — and only in the pane with the keyboard; the
/// rest of the time the screen is exactly as libghostty drew it. The shaders are Keep's own, checked by
/// tools/atalhos-test.sh against the prefix libghostty compiles them with.
enum CursorEffect: String, CaseIterable {
    case warp, sweep, comet, blaze, tapered, rainbow, gradient, frozen

    var title: String { rawValue.prefix(1).uppercased() + rawValue.dropFirst() }

    /// What it looks like, in its row.
    var detail: String {
        switch self {
        case .warp: return "the text ripples out from where the cursor lands"
        case .sweep: return "the cursor's path, swept and fading"
        case .comet: return "a glowing head and a tail"
        case .blaze: return "a trail of fire"
        case .tapered: return "a trail that thins away from the cursor"
        case .rainbow: return "a trail in every colour"
        case .gradient: return "a trail from the theme's blue to the cursor's colour"
        case .frozen: return "frost on the path, thawing"
        }
    }

    /// The shader, whole: what the eight share, then this one's `mainImage`.
    var source: String { Self.shared + body }

    /// Written where libghostty reads it, and the line that tells it to.
    func configLines(writingInto directory: URL) -> [String] {
        let file = directory.appendingPathComponent("cursor-\(rawValue).glsl")
        guard (try? source.write(to: file, atomically: true, encoding: .utf8)) != nil else { return [] }
        return ["custom-shader = \(file.path)"]
    }

    private static let shared = """
        // Keep's cursor effects (apps/macos/Sources/Keep/Model/CursorEffect.swift), as libghostty runs a custom
        // shader: its prefix declares the uniforms and calls mainImage. In pixels, y growing upwards; a cursor's xy
        // is its left, top corner and zw its size.

        vec2 keepCenter(vec4 c) { return vec2(c.x + c.z * 0.5, c.y - c.w * 0.5); }

        // The signed distance from p to a box of half size b around the origin.
        float keepBox(vec2 p, vec2 b) {
            vec2 d = abs(p) - b;
            return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
        }

        // How far along a-b (0 to 1) the point nearest p is.
        float keepAlong(vec2 p, vec2 a, vec2 b) {
            vec2 ab = b - a;
            return clamp(dot(p - a, ab) / max(dot(ab, ab), 0.0001), 0.0, 1.0);
        }

        // How much of an effect lasting `life` seconds is left: 1 the moment the cursor jumped, 0 once it is over.
        // Nothing for a pane without the keyboard, for a cursor never seen before, or for a move of a letter or a
        // line (typing, the arrows), which would make the screen shimmer under every key.
        float keepLeft(float life) {
            if (iFocus == 0 || iPreviousCursor.w <= 0.0) return 0.0;
            vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);
            if (distance(a, b) < max(iCurrentCursor.z, iCurrentCursor.w) * 1.2) return 0.0;
            return clamp(1.0 - (iTime - iTimeCursorChange) / life, 0.0, 1.0);
        }

        // Whether p is under the cursor itself, which is left as the terminal drew it.
        bool keepOnCursor(vec2 p) {
            return keepBox(p - keepCenter(iCurrentCursor), iCurrentCursor.zw * 0.5) < 0.0;
        }

        vec3 keepHue(float h) {
            return clamp(abs(mod(h * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0, 0.0, 1.0);
        }

        float keepNoise(vec2 p) {
            return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
        }

        // The box the cursor swept going from a to b, as seen from p: how far along (x) and how far outside (y).
        vec2 keepSwept(vec2 p, vec2 a, vec2 b) {
            float t = keepAlong(p, a, b);
            return vec2(t, keepBox(p - mix(a, b, t), iCurrentCursor.zw * 0.5));
        }

        """

    private var body: String {
        switch self {
        case .warp:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float life = 0.45;
                    float left = keepLeft(life);
                    if (left <= 0.0) return;
                    float cell = iCurrentCursor.w;
                    vec2 from = fragCoord - keepCenter(iCurrentCursor);
                    float dist = length(from);
                    // A ring running out from where the cursor landed, pushing the text it crosses.
                    float ring = (1.0 - left) * life * cell * 40.0;
                    float wave = exp(-pow((dist - ring) / cell, 2.0)) * left;
                    vec2 push = dist > 0.0 ? from / dist * wave * cell * 0.3 : vec2(0.0);
                    fragColor = texture(iChannel0, (fragCoord - push) / iResolution.xy);
                }

                """
        case .sweep:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.3);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 swept = keepSwept(fragCoord, keepCenter(iPreviousCursor), keepCenter(iCurrentCursor));
                    float alpha = (1.0 - smoothstep(-0.5, 0.5, swept.y)) * left * (0.25 + 0.55 * swept.x);
                    fragColor.rgb = mix(fragColor.rgb, iCurrentCursorColor.rgb, alpha);
                }

                """
        case .comet:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.35);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);
                    float t = keepAlong(fragCoord, a, b);
                    float off = distance(fragCoord, mix(a, b, t));
                    float width = max(iCurrentCursor.w * 0.35 * t, 1.0);
                    float tail = exp(-off * off / (width * width)) * t * t;
                    float glow = exp(-distance(fragCoord, b) / (iCurrentCursor.w * 0.6)) * 0.6;
                    vec3 colour = mix(iCurrentCursorColor.rgb, vec3(1.0), 0.4 * glow);
                    fragColor.rgb = mix(fragColor.rgb, colour, clamp((tail + glow) * left, 0.0, 0.85));
                }

                """
        case .blaze:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.4);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);
                    float t = keepAlong(fragCoord, a, b);
                    float width = iCurrentCursor.w * 0.5 * (0.3 + 0.7 * t);
                    float flicker = keepNoise(floor(fragCoord / 3.0) + floor(iTime * 30.0));
                    float off = distance(fragCoord, mix(a, b, t)) + flicker * width * 0.5;
                    float heat = (1.0 - smoothstep(width * 0.4, width, off)) * t;
                    vec3 fire = mix(vec3(0.85, 0.15, 0.0), vec3(1.0, 0.8, 0.2), heat);
                    fragColor.rgb = mix(fragColor.rgb, fire, clamp(heat * left * 1.2, 0.0, 0.9));
                }

                """
        case .tapered:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.3);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);
                    float t = keepAlong(fragCoord, a, b);
                    float radius = mix(0.5, iCurrentCursor.w * 0.5, t) * (0.4 + 0.6 * left);
                    float off = distance(fragCoord, mix(a, b, t)) - radius;
                    float alpha = (1.0 - smoothstep(-0.75, 0.75, off)) * left * t;
                    fragColor.rgb = mix(fragColor.rgb, iCurrentCursorColor.rgb, alpha * 0.8);
                }

                """
        case .rainbow:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.35);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 swept = keepSwept(fragCoord, keepCenter(iPreviousCursor), keepCenter(iCurrentCursor));
                    float alpha = (1.0 - smoothstep(-0.5, 0.5, swept.y)) * left * (0.3 + 0.5 * swept.x);
                    vec3 colour = keepHue(fract(swept.x * 0.8 + iTime * 0.5));
                    fragColor.rgb = mix(fragColor.rgb, colour, alpha);
                }

                """
        case .gradient:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.35);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 swept = keepSwept(fragCoord, keepCenter(iPreviousCursor), keepCenter(iCurrentCursor));
                    float alpha = (1.0 - smoothstep(-0.5, 0.5, swept.y)) * left * (0.3 + 0.5 * swept.x);
                    vec3 colour = mix(iPalette[4], iCurrentCursorColor.rgb, swept.x);
                    fragColor.rgb = mix(fragColor.rgb, colour, alpha);
                }

                """
        case .frozen:
            return """
                void mainImage(out vec4 fragColor, in vec2 fragCoord) {
                    fragColor = texture(iChannel0, fragCoord / iResolution.xy);
                    float left = keepLeft(0.6);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 swept = keepSwept(fragCoord, keepCenter(iPreviousCursor), keepCenter(iCurrentCursor));
                    float crystal = step(0.55, keepNoise(floor(fragCoord / 2.0)));
                    float frost = (1.0 - smoothstep(-1.0, 3.0, swept.y - 2.0)) * mix(0.35, 0.8, crystal);
                    vec3 ice = vec3(0.78, 0.92, 1.0);
                    fragColor.rgb = mix(fragColor.rgb, ice, clamp(frost * left * (1.0 - 0.5 * swept.x), 0.0, 0.85));
                }

                """
        }
    }
}
