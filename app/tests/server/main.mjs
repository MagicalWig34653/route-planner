// node tests/server/main.mjs            test data that comes with the repository
// DATA=/folder node tests/server/main.mjs   data laid out by tools/data/assemble.py
import { startAppServer } from './server.mjs';

const { port } = await startAppServer({ port: Number(process.env.PORT ?? 8090), ...(process.env.DATA && { data: process.env.DATA }) });
console.log(`http://127.0.0.1:${port}`);
