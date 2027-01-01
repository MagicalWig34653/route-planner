// Assistants somebody let into the account.
export type Access = 'read' | 'write' | 'admin';
export interface Connection { id: number; name: string; access: Access; created_at: string; last_used_at: string | null }

export const ACCESS: Record<Access, { text: string; hint: string; may: string }> = {
  read: { text: 'Nur ansehen', hint: 'Routen, Ordner und Training nachschlagen', may: 'Darf nur ansehen' },
  write: { text: 'Ansehen und ändern', hint: 'Dazu Training planen, umbenennen, einordnen, Links erstellen und löschen', may: 'Darf ansehen und ändern' },
  admin: { text: 'Auch den Server verwalten', hint: 'Dazu Zahlen ansehen und Leute einladen. Passwörter und Passkeys bekommt sie nie zu sehen.', may: 'Darf auch den Server verwalten' },
};
