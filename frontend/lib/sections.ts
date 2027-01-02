export const sections = [
  'world', 'india', 'politics', 'business', 'tech', 'sports', 'culture',
] as const;

export type Section = (typeof sections)[number];

export function sectionName(slug: string) {
  return slug === 'frontpage' ? 'Front page' : slug.charAt(0).toUpperCase() + slug.slice(1);
}
