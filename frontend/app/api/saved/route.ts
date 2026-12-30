import { getArticle } from '@/lib/api';

export const dynamic = 'force-dynamic';
export async function GET(request: Request) {
  const ids = new URL(request.url).searchParams.getAll('id');
  const headers = { 'Cache-Control': 'private, no-store' };
  if (ids.length > 12 || ids.some((id) => !/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/.test(id)))
    return new Response(null, { status: 400, headers });
  const items = await Promise.all(
    ids.map(async (id) => {
      const result = await getArticle(id);
      if (result.status !== 'ok') return { id, status: result.status };
      const { headline, summary, sectionSlugs, kind, publishedAt, image } = result.data;
      return {
        id,
        status: 'ok',
        card: { id, headline, summary, sectionSlugs, kind, publishedAt, image },
      };
    }),
  );
  return Response.json(items, { headers });
}
