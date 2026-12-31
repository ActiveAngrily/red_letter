// Only accept publisher-managed IDs, or explicitly mirrored local illustrations.
const managed = /^\/v1\/media\/ma_[0-9a-f]{64}\?candidate=im_[0-9a-f]{64}$/;
export const photoWidths = [128, 256, 384, 512, 768, 1024, 1536] as const;

export function photoSources(path: string) {
  if (!managed.test(path)) return undefined;
  return photoWidths.map((width) => `${path}&w=${width} ${width}w`).join(', ');
}

export function safeMediaPath(value?: string | null): string | undefined {
  if (!value) return;
  if (managed.test(value)) return value;
  if (
    /^\/media\/[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(value) &&
    !value.split('/').some((part) => part === '.' || part === '..')
  )
    return value;
}

export function mediaPath(value: string, origin?: string): string | undefined {
  if (!origin) return;
  try {
    const url = new URL(value);
    const allowed = new URL(origin);
    if (
      !['http:', 'https:'].includes(url.protocol) ||
      url.origin !== allowed.origin ||
      url.username ||
      url.password ||
      url.hash ||
      allowed.username ||
      allowed.password
    )
      return;
    return safeMediaPath(url.pathname + url.search);
  } catch {
    return;
  }
}
