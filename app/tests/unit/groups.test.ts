import { describe, expect, it } from 'vitest';
import { spotChoice } from '../../src/groups/words';
import type { Spot } from '../../src/rides/meeting';

const spot = (at_m: number, kind: Spot['kind'] = 'point', name = ''): Spot => ({ at_m, kind, name, at: [10.7, 51.84] });

describe('the choices of a meeting point', () => {
  it('tells bare points apart by how far they are, not by one shared title', () => {
    expect([2000, 3000].map((at) => spotChoice(spot(at)))).toEqual([{ text: '2,0 km nach deinem Start' }, { text: '3,0 km nach deinem Start' }]);
  });
  it('names a known place and says how far it is', () => {
    expect(spotChoice(spot(2000, 'town', 'Silstedt'))).toEqual({ text: 'Ortsmitte Silstedt', hint: '2,0 km nach deinem Start' });
  });
});
