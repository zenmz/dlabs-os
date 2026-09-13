<script>
    // PeerSigil — sidik identitas MESH GENERATIF dari endpoint_id. Deterministik: id yang sama
    // selalu menghasilkan glyph yang sama → berfungsi sebagai fingerprint kunci visual (mirip
    // SSH randomart / Signal safety number): kalau kunci di-spoof, sigil-nya kelihatan beda.
    // Hue dibatasi ke ARC AURORA (biru DLabs · lembayung ungu · oranye Repsol) supaya kohesif —
    // tak ada hijau/pink liar. Murni presentational: tanpa state, tanpa p2p. Pengganti Avatar.
    export let id = '';
    export let size = 40;
    export let variant = 'peer'; // 'peer' | 'self' | 'group'

    // Anchor hue aurora.
    const AURORA = [202, 262, 24]; // biru · ungu · oranye

    // FNV-1a → seed 32-bit stabil dari string.
    function seedOf(str) {
        let h = 2166136261 >>> 0;
        const s = str || 'anon';
        for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619) >>> 0; }
        return h >>> 0;
    }
    // PRNG xorshift32 dari seed (deterministik).
    function rng(seed) {
        let x = seed || 0x9e3779b9;
        return () => { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; x >>>= 0; return x / 4294967296; };
    }

    // uid gradient stabil per (id,variant,size) — cukup membedakan <defs> antar sigil berbeda;
    // dua sigil identik yang berbagi uid tak masalah (stops-nya sama persis, deterministik).
    const uid = 'sg' + seedOf(id + ':' + variant + ':' + size).toString(36);

    $: model = build(id, variant);

    function build(pid, v) {
        const seed = seedOf(pid);
        const r = rng(seed);
        const hueA = (AURORA[seed % AURORA.length] + (r() * 26 - 13) + 360) % 360;
        const hueB = (AURORA[(seed >> 3) % AURORA.length] + (r() * 20 - 10) + 360) % 360;

        if (v === 'group') {
            // Grup = tiga hub tri-warna aurora dalam formasi segitiga + link (bukan satu identitas).
            const rot = r() * Math.PI * 2;
            const hubs = [0, 1, 2].map((i) => {
                const ang = rot + (i / 3) * Math.PI * 2;
                return { x: 50 + Math.cos(ang) * 24, y: 50 + Math.sin(ang) * 24, hue: AURORA[i] };
            });
            const links = [
                { x1: hubs[0].x, y1: hubs[0].y, x2: hubs[1].x, y2: hubs[1].y },
                { x1: hubs[1].x, y1: hubs[1].y, x2: hubs[2].x, y2: hubs[2].y },
                { x1: hubs[2].x, y1: hubs[2].y, x2: hubs[0].x, y2: hubs[0].y },
            ];
            return { hueA, hueB, group: true, hubs, links, nodes: [] };
        }

        const n = 3 + Math.floor(r() * 3); // 3..5 node luar
        const base = r() * Math.PI * 2;
        const nodes = [];
        for (let i = 0; i < n; i++) {
            const ang = base + (i / n) * Math.PI * 2 + (r() - 0.5) * 0.5;
            const rad = 26 + r() * 12;
            nodes.push({ x: 50 + Math.cos(ang) * rad, y: 50 + Math.sin(ang) * rad, r: 3 + r() * 2.4 });
        }
        const links = nodes.map((nd) => ({ x1: 50, y1: 50, x2: nd.x, y2: nd.y }));
        const chordCount = Math.floor(r() * 2) + (n > 3 ? 1 : 0);
        for (let c = 0; c < chordCount; c++) {
            const a = nodes[Math.floor(r() * n)], b = nodes[Math.floor(r() * n)];
            if (a !== b) links.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y });
        }
        return { hueA, hueB, group: false, hubs: [], nodes, links };
    }
</script>

<svg
    class="dcv-sigil {variant}"
    viewBox="0 0 100 100"
    width={size}
    height={size}
    role="img"
    aria-label={variant === 'self' ? 'Sidik identitas kamu' : variant === 'group' ? 'Sidik identitas grup' : 'Sidik identitas peer'}
>
    <defs>
        <linearGradient id="{uid}" x1="0" y1="0" x2="1" y2="1">
            {#if variant === 'self'}
                <stop offset="0%" stop-color="hsl(202 82% 52%)" />
                <stop offset="52%" stop-color="hsl(262 74% 62%)" />
                <stop offset="100%" stop-color="hsl(24 100% 50%)" />
            {:else}
                <stop offset="0%" stop-color="hsl({model.hueA} 74% 56%)" />
                <stop offset="100%" stop-color="hsl({model.hueB} 74% 58%)" />
            {/if}
        </linearGradient>
    </defs>

    <!-- field (tint identitas samar, jadi bentuk chip avatar) -->
    <circle cx="50" cy="50" r="49" fill="hsl({model.hueA} 66% 54% / 0.12)" />

    <!-- link mesh -->
    {#each model.links as l}
        <line x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} stroke="url(#{uid})" stroke-width="1.7" stroke-linecap="round" opacity="0.5" />
    {/each}

    {#if model.group}
        {#each model.hubs as hb}
            <circle cx={hb.x} cy={hb.y} r="8" fill="hsl({hb.hue} 78% 55%)" />
        {/each}
    {:else}
        {#each model.nodes as nd}
            <circle cx={nd.x} cy={nd.y} r={nd.r} fill="hsl({model.hueA} 72% 58%)" />
        {/each}
        <circle cx="50" cy="50" r="7" fill="url(#{uid})" />
    {/if}

    {#if variant === 'self'}
        <circle cx="50" cy="50" r="45" fill="none" stroke="url(#{uid})" stroke-width="2.5" opacity="0.55" />
    {/if}
</svg>

<style>
    @layer dlabsos.components {
        .dcv-sigil { display: block; flex-shrink: 0; border-radius: var(--dlabsos-radius-full); }
    }
</style>
