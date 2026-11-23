import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isReachableCandidate, waitFirstReachable, summarizeCandidates, sdpCandidateLines } from '../callIce.js';

const HOST = 'candidate:1 1 udp 2122260223 8289513b-f952-4b97-ab59-8ab74a085e2b.local 54454 typ host generation 0';
const SRFLX = 'candidate:2 1 udp 1686052607 103.137.111.221 54454 typ srflx raddr 0.0.0.0 rport 0 generation 0';
const RELAY = 'candidate:3 1 udp 41885439 203.0.113.9 50000 typ relay raddr 103.137.111.221 rport 54454';

function fakePc(state = 'gathering') {
    const pc = new EventTarget();
    pc.iceGatheringState = state;
    pc.emitCandidate = (candidate) => {
        const e = new Event('icecandidate');
        e.candidate = candidate === null ? null : { candidate };
        pc.dispatchEvent(e);
    };
    pc.complete = () => {
        pc.iceGatheringState = 'complete';
        pc.dispatchEvent(new Event('icegatheringstatechange'));
    };
    return pc;
}

test('only public and relayed candidates count as reachable', () => {
    assert.equal(isReachableCandidate({ candidate: HOST }), false);
    assert.equal(isReachableCandidate({ candidate: SRFLX }), true);
    assert.equal(isReachableCandidate({ candidate: RELAY }), true);
    assert.equal(isReachableCandidate(null), false);
});

test('candidate summary counts types and hidden LAN addresses in an SDP', () => {
    const sdp = ['v=0', `a=${HOST}`, `a=${SRFLX}`, 'a=end-of-candidates', `a=${RELAY}`].join('\r\n');
    assert.deepEqual(summarizeCandidates(sdpCandidateLines(sdp)), { host: 1, mdns: 1, srflx: 1, relay: 1 });
    assert.deepEqual(summarizeCandidates(sdpCandidateLines('v=0\r\no=- 1 2 IN IP4 127.0.0.1')), {});
    assert.deepEqual(summarizeCandidates([HOST, HOST]), { host: 2, mdns: 2 });
});

test('a host candidate alone does not release the answer, the first public one does', async () => {
    const pc = fakePc();
    const started = Date.now();
    const waiting = waitFirstReachable(pc, 5000);
    pc.emitCandidate(HOST);
    setTimeout(() => pc.emitCandidate(SRFLX), 20);

    assert.equal(await waiting, 'reachable');
    assert.ok(Date.now() - started < 1000, 'must not wait for the timeout once a public address exists');
});

test('gathering that completes without a public address still releases the answer', async () => {
    const pc = fakePc();
    const waiting = waitFirstReachable(pc, 5000);
    pc.emitCandidate(HOST);
    pc.complete();
    assert.equal(await waiting, 'complete');
});

test('the wait is bounded when no public address ever arrives', async () => {
    const pc = fakePc();
    assert.equal(await waitFirstReachable(pc, 30), 'timeout');
});

test('already-complete gathering resolves immediately and listeners are removed afterwards', async () => {
    assert.equal(await waitFirstReachable(fakePc('complete'), 5000), 'complete');

    const pc = fakePc();
    const removed = [];
    const original = pc.removeEventListener.bind(pc);
    pc.removeEventListener = (type, fn) => { removed.push(type); original(type, fn); };
    const waiting = waitFirstReachable(pc, 5000);
    pc.emitCandidate(SRFLX);
    await waiting;
    assert.deepEqual(removed.sort(), ['icecandidate', 'icegatheringstatechange']);
});
