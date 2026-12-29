// Choices that stay on this device.
import type { MapKind } from './map/style';

interface Settings { map: MapKind; satelliteAccepted: boolean; routesAsList: boolean }
const KEY = 'settings', defaults: Settings = { map: 'bike', satelliteAccepted: false, routesAsList: false };

function stored(): Partial<Settings> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}');
  } catch {
    return {};
  }
}

export const settings: Settings = $state({ ...defaults, ...stored() });

export function saveSettings(change: Partial<Settings>) {
  Object.assign(settings, change);
  try {
    localStorage.setItem(KEY, JSON.stringify(settings));
  } catch { /* private mode: the choice lasts until the page closes */ }
}
