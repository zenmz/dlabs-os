// Mean perceived brightness (0..1) of RGBA pixels, Rec. 709 weights on gamma-encoded values; transparent pixels are skipped.
export function luminanceOf(pixels) {
    let sum = 0;
    let count = 0;
    for (let i = 0; i < pixels.length; i += 4) {
        if (pixels[i + 3] === 0) continue;
        sum += (0.2126 * pixels[i] + 0.7152 * pixels[i + 1] + 0.0722 * pixels[i + 2]) / 255;
        count += 1;
    }
    return count ? sum / count : null;
}

// Above the midpoint so mid-tone photos get light text, which carries a shadow and stays readable on them.
export const LIGHT_WALLPAPER_MIN = 0.58;

export function toneFor(luminance) {
    if (luminance === null || luminance === undefined) return null;
    return luminance >= LIGHT_WALLPAPER_MIN ? 'light' : 'dark';
}

// Unsplash serves any width on request; a thumbnail is plenty for an average and avoids decoding the 2400px original twice.
export function analysisUrl(url) {
    try {
        const u = new URL(url);
        if (u.hostname === 'images.unsplash.com') {
            u.searchParams.set('w', '64');
            u.searchParams.set('q', '40');
        }
        return u.toString();
    } catch {
        return url;
    }
}
