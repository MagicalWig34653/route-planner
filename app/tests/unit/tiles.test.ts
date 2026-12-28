import { expect, test } from 'vitest';
import { fileOf } from '../../src/map/files';

const blocks = new Set(['33-21', '34-21']);

test('low zooms come from the overview file', () => {
  expect(fileOf('detail', 5, 16, 10, blocks)).toBe('map/overview.pmtiles');
  expect(fileOf('cover', 5, 16, 10, blocks)).toBeNull();
});

test('every other tile comes from the block of zoom 6 it lies in', () => {
  expect(fileOf('detail', 6, 33, 21, blocks)).toBe('map/detail-33-21.pmtiles');
  expect(fileOf('detail', 14, 8683, 5426, blocks)).toBe('map/detail-33-21.pmtiles');
  expect(fileOf('cover', 11, 34 * 32, 21 * 32, blocks)).toBe('map/cover-34-21.pmtiles');
});

test('asks for nothing outside the area', () => {
  expect(fileOf('detail', 9, 0, 0, blocks)).toBeNull();
});
