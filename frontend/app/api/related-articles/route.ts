import { getLive } from '@/lib/api';

export const dynamic = 'force-dynamic';

export async function GET(request: Request) {
  const id = new URL(request.url).searchParams.get('id') || '';
  const result = await getLive(id);
  const headers = { 'Cache-Control': 'no-store' };
  if (result.status !== 'ok')
    return Response.json(
      { error: 'Related articles temporarily unavailable' },
      { status: 503, headers },
    );
  return Response.json(
    { revision: result.data.revision, ids: result.data.relatedArticles.map((article) => article.id) },
    { headers },
  );
}
