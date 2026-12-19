// The island's clear glass, drawn from a capture of the screen behind it.
// (Tuned with the test bench in examples/mac_glass.rs.)
//
// Each shape is a slab with rounded edges: flat in the middle, curving down
// to the rim over `bevel` px. Through the middle you see what's behind,
// blurred to soft shapes and a little more colourful. Through the curved edge the
// view bends outward like a lens, red and blue slightly apart. Over bright
// backgrounds the edge shows by shade instead of light. The tint, lit rim,
// sheen and shadow are drawn on top by the compositor or the web view.
//
// Everything is in physical px of the island window, whose top-left sits at
// `origin` in the captured screen. Outside the shapes the plain (blurred)
// screen is drawn: the compositor's clip decides what shows.

cbuffer Lens : register(b0)
{
    float2 origin;      // island window top-left in the capture, px
    float2 screenSize;  // capture size, px
    float4 rects[2];    // per shape: centre x, centre y, half width, half height
    float4 corners[2];  // per shape: top radius, bottom radius, corner power, on (0/1)
    float bevel;
    float refraction;
    float blurRadius;
    float chroma;
    float saturation;
    float glassLight;   // 0 = dark glass, 1 = light glass (over bright things)
    float lightAngle;   // radians: the direction toward the light (y down)
    float scale;        // px per logical px
    float tint;         // the Glass tint setting: 0.1 clear to 0.9 dense
    float edgeLight;    // strength of the lit edge (0 = none)
};

Texture2D screen : register(t0);
SamplerState linearClamp : register(s0);

float4 vs(uint id : SV_VertexID) : SV_Position
{
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
}

// Signed distance to one shape (negative inside). The top and bottom have
// their own radius; corners are a p-norm (2 = circle; 2.45 over 1.18 r
// traces Apple's continuous corner, see liquid.rs lens_corner).
float shapeDistance(float2 p, float4 rect, float4 corner)
{
    float2 rel = p - rect.xy;
    float r = rel.y < 0 ? corner.x : corner.y;
    r = min(r, min(rect.z, rect.w));
    float2 q = abs(rel) - (rect.zw - r);
    float2 k = max(q, 0.0);
    float power = max(corner.z, 1.0);
    float outer = pow(pow(k.x, power) + pow(k.y, power), 1.0 / power);
    return outer + min(max(q.x, q.y), 0.0) - r;
}

float distanceAt(float2 p)
{
    float d = 1e6;
    [unroll] for (int i = 0; i < 2; i++)
    {
        if (corners[i].w > 0.5)
            d = min(d, shapeDistance(p, rects[i], corners[i]));
    }
    return d;
}

float2 outward(float2 p)
{
    float e = 0.75;
    float2 g = float2(distanceAt(p + float2(e, 0)) - distanceAt(p - float2(e, 0)),
                      distanceAt(p + float2(0, e)) - distanceAt(p - float2(0, e)));
    float len = length(g);
    return len > 1e-5 ? g / len : float2(0, -1);
}

// The screen behind, blurred over a disc of `blurRadius` px: 16 taps in a
// Vogel spiral, read from a smaller copy of the screen (a mip level) so each
// tap is itself an average and a wide blur stays smooth, not grainy.
float3 behind(float2 px)
{
    float2 uv = (origin + px) / screenSize;
    if (blurRadius < 0.25)
        return screen.SampleLevel(linearClamp, uv, 0).rgb;
    const int TAPS = 16;
    const float GOLDEN = 2.39996323;
    float lod = log2(max(blurRadius / 3.0, 1.0));
    float3 sum = 0;
    [unroll] for (int i = 0; i < TAPS; i++)
    {
        float r = sqrt((i + 0.5) / TAPS) * blurRadius;
        float a = i * GOLDEN;
        sum += screen.SampleLevel(linearClamp, uv + float2(cos(a), sin(a)) * r / screenSize, lod).rgb;
    }
    return sum / TAPS;
}

float4 ps(float4 position : SV_Position) : SV_Target
{
    float2 p = position.xy;
    float d = distanceAt(p);
    float depth = max(-d, 0.0);
    float2 n = outward(p);

    // The curved edge: 1 at the rim, 0 where the flat middle begins, and
    // nothing outside the glass.
    float edge = d < 0.0 ? 1.0 - saturate(depth / max(bevel, 1.0)) : 0.0;
    float bend = refraction * edge * edge * edge;

    float3 color;
    if (chroma > 0.0 && bend > 0.01)
    {
        color.r = behind(p + n * bend * (1.0 + chroma)).r;
        color.g = behind(p + n * bend).g;
        color.b = behind(p + n * bend * (1.0 - chroma)).b;
    }
    else
    {
        color = behind(p + n * bend);
    }

    // The material, as Apple builds its glass: not a grey veil laid over the
    // screen (that leaves the screen's contrast, so text shows through, and
    // washes colour out evenly), but the screen's colour lifted and its
    // brightness squeezed into a narrow band: contrast collapses, so detail
    // vanishes, while colour survives. Dark glass keeps the band low, light
    // glass keeps it high; the tint narrows it.
    float lum = dot(color, float3(0.2126, 0.7152, 0.0722));
    float3 chromaPart = (color - lum) * saturation;
    float keep = 0.55 - 0.45 * tint;
    float darkBand = (0.13 - 0.09 * tint) + keep * lum;
    float lightBand = (0.99 - 0.05 * tint) - keep * 0.9 * (1.0 - lum);
    color = lerp(darkBand, lightBand, glassLight) + chromaPart * (0.95 - 0.35 * tint);

    // Over something bright, light can't make the edge show, so it shows by
    // shade: the curved edge dims a little, and the rim away from the light
    // reads as a thin grey line.
    float2 toLight = float2(cos(lightAngle), sin(lightAngle));
    float facing = dot(n, toLight);
    float rimBand = d < 0.0 ? saturate(1.0 - depth / (1.6 * scale)) : 0.0;
    float bright = smoothstep(0.55, 0.95, lum);
    float shade = 0.10 * edge * edge + 0.22 * rimBand * saturate(0.75 - facing);
    color *= 1.0 - bright * shade;

    // The lit edge, as on Apple's glass: a crisp hairline just inside the
    // rim, brightest where it faces the light, with a fainter glint on the
    // opposite side, and a little light spilling in across the curve.
    if (d < 0.0)
    {
        float hairline = saturate(1.0 - abs(depth - 0.8 * scale) / (1.4 * scale));
        float lit = pow(saturate(facing), 0.8) + 0.5 * pow(saturate(-facing), 1.2) + 0.12;
        float spill = pow(saturate(1.0 - depth / (12.0 * scale)), 3.0) * saturate(facing) * 0.16;
        float k = saturate(edgeLight * hairline * lit + spill * (1.0 - 0.6 * glassLight));
        color += (1.0 - color) * k;
    }

    return float4(saturate(color), 1.0);
}
