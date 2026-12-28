// Dates, sizes and countries the way people write them.
const date = new Intl.DateTimeFormat('de-DE', { day: 'numeric', month: 'long', year: 'numeric' });
const month = new Intl.DateTimeFormat('de-DE', { month: 'long', year: 'numeric', timeZone: 'UTC' });
const relative = new Intl.RelativeTimeFormat('de-DE', { numeric: 'auto' });
const countries = new Intl.DisplayNames(['de'], { type: 'region' });

export const day = (iso: string) => date.format(new Date(iso));
export const monthName = (text: string) => month.format(new Date(`${text}-01T00:00:00Z`));

/** "heute", "vor 3 Tagen", later the date. */
export function ago(iso: string, now = new Date()) {
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((start(new Date(iso)) - start(now)) / 864e5);
  return Math.abs(days) <= 14 ? relative.format(days, 'day') : day(iso);
}

export const country = (code: string) => (code === 'ZZ' ? 'Land unbekannt' : countries.of(code) ?? code);

export function size(bytes: number) {
  const units = ['Byte', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (bytes >= 1000 && i < units.length - 1) {
    bytes /= 1000;
    i++;
  }
  return `${bytes.toLocaleString('de-DE', { maximumFractionDigits: i > 1 && bytes < 100 ? 1 : 0 })} ${units[i]}`;
}

export const count = (n: number, one: string, many: string) => `${n.toLocaleString('de-DE')} ${n === 1 ? one : many}`;
