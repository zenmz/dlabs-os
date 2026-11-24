// node --test — DChat message notification rules shared by the kernel notifier and DChat settings.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
    DEFAULT_NOTIFY_PREFS, MAX_MESSAGE_AGE_MS, claimMessage, describeMessage, isQuietMessage, messageFromChange,
    messageFromMailbox, messageId, notifyMode, readNotifyDirectory, readNotifyPrefs, writeNotifyDirectory, writeNotifyPrefs,
} from '../chatNotify.js';

function memoryStorage() {
    const map = new Map();
    return {
        getItem: (k) => (map.has(k) ? map.get(k) : null),
        setItem: (k, v) => map.set(k, String(v)),
    };
}

const t = (key, params) => (params ? `${key}${JSON.stringify(params)}` : key);
const NOW = 1_800_000_000_000;

const directory = {
    self: 'me',
    muted: ['t-muted'],
    conversations: { 't-group': { title: 'Tim', group: true }, 't-direct': { title: 'Ani', group: false } },
    names: { ani: 'Ani' },
};

test('change event msg key becomes a message, other keys are ignored', () => {
    const msg = messageFromChange({ topic: 't', key: 'msg:ani:123', value: JSON.stringify({ text: 'halo' }) });
    assert.deepEqual(msg, { topic: 't', author: 'ani', ts: 123, value: { text: 'halo' } });
    assert.equal(messageFromChange({ topic: 't', key: 'react:ani:123:me', value: '"👍"' }), null);
    assert.equal(messageFromChange({ topic: 't', key: 'msg:ani:123', value: null }), null);
});

test('an encrypted value never shows as text', () => {
    const msg = messageFromChange({ topic: 't-direct', key: 'msg:ani:1', value: 'enc1:AbCdEf==' });
    assert.deepEqual(msg.value, { locked: true });
    assert.equal(describeMessage(msg, directory, DEFAULT_NOTIFY_PREFS, t).body, 'p2pNotify.newMessage');
});

test('author ids containing colons keep the last segment as ts', () => {
    const msg = messageFromChange({ topic: 't', key: 'msg:a:b:9', value: { text: 'x' } });
    assert.equal(msg.author, 'a:b');
    assert.equal(msg.ts, 9);
});

test('mailbox msg and gmsg become messages with the value split out', () => {
    const one = messageFromMailbox({ type: 'msg', payload: { topic: 't', author: 'ani', ts: 5, text: 'hi' } });
    assert.deepEqual(one, { topic: 't', author: 'ani', ts: 5, value: { text: 'hi' } });
    const group = messageFromMailbox({ type: 'gmsg', payload: { topic: 'g', author: 'ani', ts: '6', file: { name: 'a.pdf' } } });
    assert.equal(group.ts, 6);
    assert.deepEqual(group.value, { file: { name: 'a.pdf' } });
    assert.equal(messageFromMailbox({ type: 'react', payload: { topic: 't', author: 'a', ts: 1 } }), null);
});

test('change and mailbox copies of one message share an id', () => {
    const a = messageFromChange({ topic: 't', key: 'msg:ani:7', value: { text: 'x' } });
    const b = messageFromMailbox({ type: 'msg', payload: { topic: 't', author: 'ani', ts: 7, text: 'x' } });
    assert.equal(messageId(a), messageId(b));
});

test('own, muted, system, edited and old messages stay quiet', () => {
    const base = { topic: 't-direct', author: 'ani', ts: NOW, value: { text: 'x' } };
    assert.equal(isQuietMessage(base, directory, NOW), false);
    assert.equal(isQuietMessage({ ...base, author: 'me' }, directory, NOW), true);
    assert.equal(isQuietMessage({ ...base, topic: 't-muted' }, directory, NOW), true);
    assert.equal(isQuietMessage({ ...base, value: { text: 'x', sys: { op: 'add' } } }, directory, NOW), true);
    assert.equal(isQuietMessage({ ...base, value: { text: 'x', edited: true } }, directory, NOW), true);
    assert.equal(isQuietMessage({ ...base, value: { deleted: true } }, directory, NOW), true);
    assert.equal(isQuietMessage({ ...base, ts: NOW - MAX_MESSAGE_AGE_MS - 1 }, directory, NOW), true);
});

test('direct message: sender as title, text as body', () => {
    const n = describeMessage({ topic: 't-direct', author: 'ani', ts: 1, value: { text: '  halo  ' } }, directory, DEFAULT_NOTIFY_PREFS, t);
    assert.deepEqual(n, { title: 'Ani', body: 'halo' });
});

test('group message: group and sender in the title, unknown sender as short id', () => {
    const n = describeMessage({ topic: 't-group', author: 'abcdef1234567890', ts: 1, value: { text: 'x' } }, directory, DEFAULT_NOTIFY_PREFS, t);
    assert.equal(n.title, 'Tim · abcdef12');
});

test('files, voice, invites and cards get a label', () => {
    const d = (value) => describeMessage({ topic: 't-direct', author: 'ani', ts: 1, value }, directory, DEFAULT_NOTIFY_PREFS, t).body;
    assert.equal(d({ file: { voice: true } }), 'p2pNotify.voice');
    assert.equal(d({ file: { media: 'image' } }), 'p2pNotify.photo');
    assert.equal(d({ file: { name: 'a.pdf' } }), 'p2pNotify.file{"name":"a.pdf"}');
    assert.equal(d({ invite: { title: 'Tim' } }), 'p2pNotify.invite{"title":"Tim"}');
    assert.equal(d({ card: {} }), 'p2pNotify.card');
    assert.equal(d({ locked: true }), 'p2pNotify.newMessage');
});

test('preview off hides the content, long text is cut', () => {
    const msg = { topic: 't-direct', author: 'ani', ts: 1, value: { text: 'x'.repeat(300) } };
    assert.equal(describeMessage(msg, directory, { ...DEFAULT_NOTIFY_PREFS, preview: false }, t).body, 'p2pNotify.newMessage');
    assert.equal(describeMessage(msg, directory, DEFAULT_NOTIFY_PREFS, t).body.length, 140);
});

test('notify mode: read conversation silent, other conversation sound, elsewhere notify', () => {
    assert.equal(notifyMode({ pageFocused: true, dchatFocused: true, viewingTopic: 'a' }, 'a'), 'none');
    assert.equal(notifyMode({ pageFocused: true, dchatFocused: true, viewingTopic: 'a' }, 'b'), 'sound');
    assert.equal(notifyMode({ pageFocused: true, dchatFocused: false, viewingTopic: 'a' }, 'a'), 'notify');
    assert.equal(notifyMode({ pageFocused: false, dchatFocused: true, viewingTopic: 'a' }, 'a'), 'notify');
});

test('only the first tab claims a message', () => {
    const s = memoryStorage();
    assert.equal(claimMessage(s, 'm1', NOW), true);
    assert.equal(claimMessage(s, 'm1', NOW + 100), false);
    assert.equal(claimMessage(s, 'm2', NOW + 200), true);
    assert.equal(claimMessage(s, 'm2', NOW + 20000), true);
});

test('prefs default on and keep unknown keys out', () => {
    const s = memoryStorage();
    assert.deepEqual(readNotifyPrefs(s), DEFAULT_NOTIFY_PREFS);
    writeNotifyPrefs(s, { sound: false, junk: 1 });
    assert.deepEqual(readNotifyPrefs(s), { desktop: true, sound: false, preview: true });
});

test('directory round-trips and survives garbage', () => {
    const s = memoryStorage();
    writeNotifyDirectory(s, directory);
    assert.deepEqual(readNotifyDirectory(s), directory);
    s.setItem('dlabsos.dchat.notify.directory', '{not json');
    assert.deepEqual(readNotifyDirectory(s), { self: null, muted: [], conversations: {}, names: {} });
});
