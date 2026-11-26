import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { splitBytes, formatBytes, formatRate, statusFor, formatDuration } from '../../../widgets/Metrics/frontend/metricsFormat.js';

describe('metrics widget formatting', () => {
    it('scales bytes 1024-based and keeps the unit separate', () => {
        assert.deepEqual(splitBytes(512), { value: '512', unit: 'B' });
        assert.deepEqual(splitBytes(1536), { value: '1.5', unit: 'KB' });
        assert.deepEqual(splitBytes(16 * 1024 ** 3), { value: '16.0', unit: 'GB' });
        assert.equal(formatBytes(250 * 1024 ** 3), '250 GB');
        assert.deepEqual(splitBytes(null), { value: '—', unit: '' });
    });

    it('formats throughput per second and tolerates missing samples', () => {
        assert.equal(formatRate(2.4 * 1024 ** 2), '2.4 MB/s');
        assert.equal(formatRate(0), '0 B/s');
        assert.equal(formatRate(undefined), '—');
    });

    it('maps percentages to tones at the shared thresholds', () => {
        assert.equal(statusFor(null).tone, 'neutral');
        assert.equal(statusFor(40).tone, 'success');
        assert.equal(statusFor(75).tone, 'warn');
        assert.equal(statusFor(90).tone, 'danger');
    });

    it('renders durations compactly', () => {
        assert.equal(formatDuration(40), '40s');
        assert.equal(formatDuration(180), '3m');
        assert.equal(formatDuration(3900), '1h 5m');
    });
});
