import { startCallNotify } from './notify/calls.js';
import { startMessageNotify } from './notify/messages.js';

export function boot(ctx) {
    const stops = [startMessageNotify(ctx), startCallNotify(ctx)];
    return () => stops.forEach((stop) => stop?.());
}
