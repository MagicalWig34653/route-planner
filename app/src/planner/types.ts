export type LonLat = [lon: number, lat: number];
/** lon, lat and height in metres, null where nobody knows it. */
export type Coordinate = [lon: number, lat: number, height: number | null];
export type Bike = 'road' | 'gravel';
export type Surface = 'asphalt' | 'rough' | 'gravel' | 'unknown';

/** Holds from coordinate `start` to the start of the next section. */
export interface Section { start: number; surface: Surface; bigRoad: boolean; oneWay: boolean; steps: boolean }

/** Where a leg runs. Never changed in place. */
export interface Line {
  coordinates: Coordinate[];
  sections: Section[];
  /** "lat lon height" exactly as written in the opened file, one entry per coordinate. */
  verbatim?: string[];
}

export interface Point {
  id: string;
  at: LonLat;
  /** Placed by hand away from the known ways, so it is not moved onto one. */
  free?: boolean;
}

/**
 * The way from one point to the next. A leg with the same id always has the same line:
 * whatever changes the way makes a new leg, everything else keeps its id.
 */
export interface Leg {
  id: string;
  kind: 'routed' | 'drawn' | 'imported';
  /** Held legs keep their line and their two points, whatever happens around them. */
  held: boolean;
}

export interface Plan {
  name: string;
  bike: Bike;
  avoidBigRoads: boolean;
  points: Point[];
  /** Leg i goes from point i to the next point; in a closed loop the last one goes back to the start. */
  legs: Leg[];
  closed: boolean;
}

export type Lines = ReadonlyMap<string, Line>;
/** A new plan together with the lines that are already known for its new legs. */
export interface Change { plan: Plan; lines: [string, Line][] }
