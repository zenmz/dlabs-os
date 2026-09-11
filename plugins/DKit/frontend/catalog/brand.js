// Katalog kategori "Brand" — komponen identitas DLabsOS (logo, latar brand).
import { DlabsLogo, BrandBackdrop } from '@dlabsos/ui';

export default [
    {
        id: 'dlabslogo',
        name: 'DlabsLogo',
        category: 'brand',
        layer: 'component',
        description: 'Wordmark iDLABS resmi (resources/assets/logo-*.png). Theme-aware: crossfade halus logo terang↔gelap mengikuti body[data-theme]. height mengatur tinggi (lebar auto).',
        backedBy: ['resources/assets/logo-light.png', 'resources/assets/logo-dark.png'],
        rootClass: 'dlabs-logo-wrap',
        component: DlabsLogo,
        variants: [
            { label: 'Default', props: { height: '2rem' } },
            { label: 'Besar', props: { height: '3.2rem' } },
        ],
        props: [
            { name: 'height', type: 'string (rem/px)', default: "'2rem'" },
            { name: 'alt', type: 'string', default: "'DLabsOS'" },
        ],
    },
    {
        id: 'brandbackdrop',
        name: 'BrandBackdrop',
        category: 'brand',
        layer: 'component',
        description: 'Latar "aurora" brand yang mengalir — empat cahaya (biru+hijau dari mark logo, cyan+pink iridescent) morph pelan; base terang↔gelap crossfade (theme-aware). Untuk onboarding/splash/layar identitas. Isi container ber-position (position:relative).',
        backedBy: ['--dlabsos-blue-rgb', '--dlabsos-green-rgb'],
        rootClass: 'brand-backdrop',
        component: BrandBackdrop,
        variants: [
            { label: 'Aurora', props: {} },
        ],
        props: [],
    },
];
