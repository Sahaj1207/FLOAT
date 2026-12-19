// Liquid glass, drawn from a capture of the screen behind the window.
//
// The glass is a slab with rounded edges: flat in the middle, curving down
// to the rim over `bevel` px. Through the flat middle you see what's behind,
// lightly blurred and a little more colourful. Through the curved edge the
// view bends outward like a lens, so things just outside the glass appear
// inside its rim, with red and blue bending slightly differently. Light from
// `lightAngle` catches the rim on the near side and, more faintly, the far
// side. Outside the glass there's a soft shadow.
//
// Everything is in physical pixels of the window, whose top-left sits at
// `origin` in the captured screen. The output is premultiplied alpha.

cbuffer Glass : register(b0)
{
    float2 origin;      // window top-left in the capture, px
    float2 screenSize;  // capture size, px
    float2 center;      // shape centre in the window, px
    float2 halfSize;    // shape half width / height, px
    float radius;       // corner radius, px
    float cornerPower;  // 2 = circular corners, ~4 = Apple's continuous corners
    float bevel;        // depth of the curved edge, px
    float refraction;   // how far the edge bends the view, px
    float blurRadius;   // px
    float chroma;       // colour split at the edge, 0..1 of refraction
    float saturation;   // 1 = unchanged
    float lightAngle;   // radians, the direction light comes from
    float4 tint;        // rgb, a = amount
    float scale;        // px per logical px
    float rimStrength;
    float shadowStrength;
    float brightness;   // added light, 0..
};

Texture2D screen : register(t0);
SamplerState linearClamp : register(s0);

struct VsOut
{
    float4 pos : SV_Position;
};

VsOut vs(uint id : SV_VertexID)
{
    // One triangle that covers the window.
    float2 uv = float2((id << 1) & 2, id & 2);
    VsOut o;
    o.pos = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

// Signed distance to the rounded rectangle (negative inside). Corners use a
// p-norm: 2 is a circle, higher approaches Apple's continuous (squircle) corner.
float shape(float2 p)
{
    float r = min(radius, min(halfSize.x, halfSize.y));
    float2 q = abs(p - center) - (halfSize - r);
    float2 k = max(q, 0.0);
    float corner = pow(pow(k.x, cornerPower) + pow(k.y, cornerPower), 1.0 / cornerPower);
    return corner + min(max(q.x, q.y), 0.0) - r;
}

float2 outward(float2 p)
{
    float e = 0.75;
    float2 g = float2(shape(p + float2(e, 0)) - shape(p - float2(e, 0)),
                      shape(p + float2(0, e)) - shape(p - float2(0, e)));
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

float4 ps(VsOut input) : SV_Target
{
    float2 p = input.pos.xy;
    float d = shape(p);
    float coverage = saturate(0.5 - d);

    // Outside: only the soft shadow, a little below the glass.
    float shadowDistance = max(shape(p - float2(0, 5 * scale)), 0.0);
    float shadow = shadowStrength * exp(-shadowDistance / (11.0 * scale)) * (1.0 - coverage);
    if (coverage <= 0.0)
        return float4(0, 0, 0, shadow);

    float depth = max(-d, 0.0);
    float2 n = outward(p);

    // The curved edge: 0 at the rim, 1 where the flat middle begins.
    float x = saturate(depth / max(bevel, 1.0));
    float edge = 1.0 - x;
    float bend = refraction * edge * edge * edge;

    float3 color;
    if (chroma > 0.0)
    {
        color.r = behind(p + n * bend * (1.0 + chroma)).r;
        color.g = behind(p + n * bend).g;
        color.b = behind(p + n * bend * (1.0 - chroma)).b;
    }
    else
    {
        color = behind(p + n * bend);
    }

    // A touch more colourful and brighter, like Apple's glass.
    float lum = dot(color, float3(0.2126, 0.7152, 0.0722));
    color = lerp(lum.xxx, color, saturation);
    color = color + brightness;
    color = lerp(color, tint.rgb, tint.a);

    // Light: a thin bright rim where the edge faces the light, a fainter one
    // on the far side, and a soft glow inside the curved edge.
    float2 light = float2(cos(lightAngle), sin(lightAngle));
    float facing = dot(n, -light);
    float rimBand = saturate(1.0 - depth / (1.6 * scale));
    float rim = rimBand * (0.18 + 0.82 * pow(saturate(facing), 1.6) + 0.5 * pow(saturate(-facing), 2.5));
    float glow = edge * edge * edge * 0.10 * (0.4 + 0.6 * saturate(facing));

    // Over something bright, light can't make the edge show, so it shows by
    // shade instead: the curved edge dims a little, and the rim away from
    // the light reads as a thin grey line, as on Apple's glass over white.
    float bright = smoothstep(0.55, 0.95, dot(color, float3(0.2126, 0.7152, 0.0722)));
    float shade = 0.10 * edge * edge + 0.22 * rimBand * saturate(0.75 - facing);
    color *= 1.0 - bright * shade;
    color += (rim * rimStrength * (1.0 - 0.6 * bright) + glow * (1.0 - bright)).xxx;

    color = saturate(color);
    float alpha = coverage + shadow;
    return float4(color * coverage, alpha);
}
