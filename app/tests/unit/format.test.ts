import { expect, test } from 'vitest';
import { ago, count, country, size } from '../../src/account/format';

test('days the way people say them', () => {
  const now = new Date(2026, 11, 28, 0, 30);
  expect(ago(new Date(2026, 11, 28, 0, 5).toISOString(), now)).toBe('heute');
  expect(ago(new Date(2026, 11, 27, 23, 59).toISOString(), now)).toBe('gestern');
  expect(ago(new Date(2026, 11, 20, 12).toISOString(), now)).toBe('vor 8 Tagen');
  expect(ago(new Date(2026, 9, 3, 12).toISOString(), now)).toBe('3. Oktober 2026');
});

test('sizes, countries, numbers', () => {
  expect([0, 999, 1_300_000, 48_200_000_000, 310_000_000].map(size)).toEqual(['0 Byte', '999 Byte', '1,3 MB', '48,2 GB', '310 MB']);
  expect([country('PT'), country('ZZ')]).toEqual(['Portugal', 'Land unbekannt']);
  expect([count(1, 'Konto', 'Konten'), count(1200, 'Konto', 'Konten')]).toEqual(['1 Konto', '1.200 Konten']);
});
