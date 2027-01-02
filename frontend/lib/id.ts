export const idPattern = /^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/;

export function isId(value: unknown): value is string {
  return typeof value === 'string' && idPattern.test(value);
}
