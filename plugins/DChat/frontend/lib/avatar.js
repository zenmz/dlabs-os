import { AVATAR_MAX } from './groupsys.js';

const SIZE = 256;

function loadImage(file) {
    return new Promise((resolve, reject) => {
        const url = URL.createObjectURL(file);
        const img = new Image();
        img.onload = () => { URL.revokeObjectURL(url); resolve(img); };
        img.onerror = () => { URL.revokeObjectURL(url); reject(new Error('gambar tidak bisa dibuka')); };
        img.src = url;
    });
}

// The photo lives inside the group doc, which never shrinks, so it is cropped square and squeezed under AVATAR_MAX.
export async function fileToAvatar(file) {
    const img = await loadImage(file);
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const canvas = document.createElement('canvas');
    canvas.width = SIZE;
    canvas.height = SIZE;
    canvas.getContext('2d').drawImage(
        img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, SIZE, SIZE,
    );
    for (const q of [0.85, 0.7, 0.55, 0.4]) {
        const data = canvas.toDataURL('image/jpeg', q);
        if (data.length <= AVATAR_MAX) return data;
    }
    throw new Error('foto terlalu besar');
}
