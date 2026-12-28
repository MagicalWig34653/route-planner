/** Map colours for light and dark. Every surface also has its own line pattern, see style.ts. */
export interface Palette {
  ground: string; farm: string; meadow: string; park: string; heath: string; rock: string; forest: string; urban: string;
  water: string; stream: string; contour: string; contourText: string;
  shadow: string; highlight: string;
  quiet: string; road: string; roadEdge: string; bigRoad: string; bigRoadEdge: string; rail: string; railGap: string; ferry: string; border: string;
  asphalt: string; rough: string; gravel: string; unknown: string;
  national: string; regional: string; local: string; nationalText: string; regionalText: string; localText: string;
  text: string; streetText: string; peakText: string; stopText: string; waterText: string; halo: string; badge: string; badgeText: string;
}

export const light: Palette = {
  ground: '#f8f5ec', farm: '#f5f0de', meadow: '#e8f0d6', park: '#deedc9', heath: '#e0eacd', rock: '#eae4d7', forest: '#cfe3bf', urban: '#eee8df',
  water: '#a5d6e2', stream: '#82c3d4', contour: '#b08a5a', contourText: '#7a5a30',
  shadow: '#6b6250', highlight: '#fffdf4',
  quiet: '#cfc4b3', road: '#ffffff', roadEdge: '#cbbfae', bigRoad: '#fbe3a4', bigRoadEdge: '#b8a179', rail: '#8f8a86', railGap: '#ffffff', ferry: '#2f7f95', border: '#5a554e',
  asphalt: '#00606e', rough: '#6d5bd0', gravel: '#b4531a', unknown: '#7d7a76',
  national: '#d6336c', regional: '#e8a100', local: '#3f9d5a', nationalText: '#a81e4f', regionalText: '#7a5400', localText: '#1a6130',
  text: '#0d3b45', streetText: '#45413b', peakText: '#6b3f16', stopText: '#0d5c8a', waterText: '#0b5f86', halo: '#fffdf7', badge: '#00606e', badgeText: '#ffffff',
};

export const dark: Palette = {
  ground: '#10262c', farm: '#13292e', meadow: '#142e2c', park: '#163430', heath: '#15302d', rock: '#1d3034', forest: '#123a30', urban: '#1b3138',
  water: '#0b4a5c', stream: '#1c6a7e', contour: '#8f7650', contourText: '#d3b98f',
  shadow: '#02090b', highlight: '#33545c',
  quiet: '#3a4f54', road: '#51686e', roadEdge: '#0a1c21', bigRoad: '#8a7640', bigRoadEdge: '#0a1c21', rail: '#7f8c8f', railGap: '#10262c', ferry: '#6fb9cc', border: '#b7c3c3',
  asphalt: '#4fd0dd', rough: '#b3a5ff', gravel: '#ff9a5c', unknown: '#aab3b3',
  national: '#ff5f95', regional: '#f2b632', local: '#53c476', nationalText: '#ff9dbf', regionalText: '#ffd277', localText: '#93e3ab',
  text: '#f6efdf', streetText: '#d5dcdb', peakText: '#eec79c', stopText: '#9fd4f5', waterText: '#8fd8f0', halo: '#0a1c21', badge: '#4fd0dd', badgeText: '#07252b',
};
