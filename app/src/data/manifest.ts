/** What the server has to offer, written by tools/data/assemble.py. */
export interface Manifest {
  version: string;
  /** Map blocks as "x-y" of zoom 6. */
  blocks: string[];
  /** Road network files and their sizes in bytes. */
  roads: Record<string, number>;
  /** Regional search files as "8-x-y". */
  search: string[];
}

/** Address of a data file. The version makes every map edition a new address, so browsers may keep files for long. */
export const dataUrl = (path: string, version: string) => new URL(`/data/${path}?v=${version}`, self.location.origin).href;

export async function loadManifest(): Promise<Manifest> {
  const response = await fetch('/data/manifest.json');
  if (!response.ok) throw new Error(`manifest: ${response.status}`);
  return response.json();
}
