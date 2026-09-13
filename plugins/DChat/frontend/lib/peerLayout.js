// peerLayout.js — bungkus d3-force jadi satu fungsi murni: hitung posisi node sekali (bukan
// animasi frame-by-frame) untuk graph "Peer Map". Dipisah dari PeerMap.svelte supaya gampang
// dites lepas dari Svelte/xyflow.

import { forceSimulation, forceManyBody, forceLink, forceCenter, forceCollide } from 'd3-force';

const TICKS = 300;
const CENTER_X = 400;
const CENTER_Y = 300;
const NODE_SPACING = 90;

/**
 * @param {{id:string}[]} nodeIds — daftar id node (mis. endpoint_id + 'self').
 * @param {{source:string, target:string}[]} edgeRefs — pasangan id yang tertaut.
 * @returns {Map<string,{x:number,y:number}>} posisi per id, siap dipetakan ke node xyflow.
 */
export function computeLayout(nodeIds, edgeRefs) {
    const sim = forceSimulation(nodeIds)
        .force('charge', forceManyBody().strength(-260))
        .force('link', forceLink(edgeRefs).id((d) => d.id).distance(140))
        .force('center', forceCenter(CENTER_X, CENTER_Y))
        .force('collide', forceCollide(NODE_SPACING / 2))
        .stop();

    for (let i = 0; i < TICKS; i++) sim.tick();

    const positions = new Map();
    for (const n of sim.nodes()) positions.set(n.id, { x: n.x, y: n.y });
    return positions;
}
