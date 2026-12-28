// Files inside JSON. (Uint8Array.toBase64 is still missing in browsers we support.)
export function toBase64(bytes: Uint8Array) {
  let text = '';
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}
export const toBytes = (base64: string) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
