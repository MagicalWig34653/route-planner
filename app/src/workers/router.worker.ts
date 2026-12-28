// Finds the way for one leg. Runs apart from the page, so the map stays smooth.
import { dataUrl, type Manifest } from '../data/manifest';
import type { Bike, Line, LonLat } from '../planner/types';
import { configure, plan, prefetch } from './router/router.js';
import { serve } from './rpc';

const actions = {
  open({ roads, version }: Manifest) {
    configure({ address: (name) => dataUrl(`roads/${name}.rd5`, version), sizes: roads });
  },
  prefetch: (points: number[]) => prefetch(points),
  async leg(from: LonLat, to: LonLat, bike: Bike, avoidBigRoads: boolean): Promise<Line> {
    const { coordinates, sections } = await plan({ points: [...from, ...to], bike, avoidBigRoads });
    return { coordinates, sections };
  },
};
export type RouterActions = typeof actions;
serve(actions);
