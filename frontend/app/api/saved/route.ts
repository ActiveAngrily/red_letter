import { getArticleCards } from '@/lib/api';
import { isId } from '@/lib/id';

export const dynamic = 'force-dynamic';
export async function GET(request: Request) {
  const ids = new URL(request.url).searchParams.getAll('id');
  const headers = { 'Cache-Control': 'private, no-store' };
  if (ids.length > 12 || ids.some((id) => !isId(id)))
    return new Response(null, { status: 400, headers });
  const result = await getArticleCards(ids);
  if (result.status !== 'ok')
    return Response.json(ids.map((id) => ({ id, status: 'unavailable' })), { headers });
  return Response.json(result.data, { headers });
}
