import { createPluginContext } from '@dlabsos/kernel/lib/createPluginContext.js';

// dialogs (ctx.ui.dialog) still take data via props: their portal is outside this tree, so getContext cannot reach it
export const { provide: provideDmarket, use: useDmarket } = createPluginContext('dmarket');
