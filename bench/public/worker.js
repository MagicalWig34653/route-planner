import { calibrate, plan } from './router.js';

const actions = { calibrate, plan };
globalThis.onmessage = async ({ data: { id, action, args } }) => {
  try {
    postMessage({ id, result: await actions[action](args) });
  } catch (error) {
    postMessage({ id, error: String(error?.message ?? error) });
  }
};
