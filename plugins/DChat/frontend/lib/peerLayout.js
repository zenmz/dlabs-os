// Wraps d3-force into one pure function: computes node positions once (not frame-by-frame animation) for the "Peer Map" graph. Kept apart from PeerMap.svelte so it is testable without Svelte/xyflow.

import { forceSimulation, forceManyBody, forceLink, forceCenter, forceCollide } from 'd3-force';

const TICKS = 300;
const CENTER_X = 400;
const CENTER_Y = 300;
const NODE_SPACING = 90;

/**
 * @param {{id:string}[]} nodeIds node ids (e.g. endpoint_id + 'self').
 * @param {{source:string, target:string}[]} edgeRefs linked id pairs.
 * @returns {Map<string,{x:number,y:number}>} position per id, ready to map onto xyflow nodes.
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
