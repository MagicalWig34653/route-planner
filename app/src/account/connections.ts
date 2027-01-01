// Assistants somebody let into the account.
export type Access = 'read' | 'write' | 'admin';
export interface Connection { id: number; name: string; access: Access; created_at: string; last_used_at: string | null }

export const ACCESS: Record<Access, { text: string; hint: string; may: string }> = {
  read: { text: 'Nur ansehen', hint: 'Routen, Ordner, Training und Ausfahrten nachschlagen, auch Namen und Treffpunkte der Mitfahrenden', may: 'Darf nur ansehen' },
  write: { text: 'Ansehen und ändern', hint: 'Dazu Training planen, umbenennen, einordnen, Links erstellen und löschen', may: 'Darf ansehen und ändern' },
  admin: { text: 'Auch den Server verwalten', hint: 'Dazu Zahlen ansehen und Leute einladen. Die KI sieht auch Namen und E-Mail-Adressen aller Konten. Passwörter und Passkeys bekommt sie nie zu sehen.', may: 'Darf auch den Server verwalten' },
};
