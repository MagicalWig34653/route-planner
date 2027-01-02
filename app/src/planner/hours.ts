// Opening hours as OpenStreetMap writes them, with German words for the days.
const WORDS: Record<string, string> = {
  Tu: 'Di', We: 'Mi', Th: 'Do', Su: 'So', PH: 'Feiertage', SH: 'Schulferien', off: 'geschlossen', closed: 'geschlossen',
  Mar: 'März', May: 'Mai', Oct: 'Okt', Dec: 'Dez',
};

export const germanHours = (hours: string) => hours.replace(/\b(Tu|We|Th|Su|PH|SH|off|closed|Mar|May|Oct|Dec)\b/g, (word) => WORDS[word]).replace(/;\s*/g, '; ');
