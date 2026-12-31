import { getLive } from '@/lib/api';

export const dynamic = 'force-dynamic';

export async function GET(_request: Request, { params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  const result = await getLive(id);
  const headers = { 'Cache-Control': 'no-store' };
  if (result.status === 'ok') return Response.json(result, { headers });
  if (result.status === 'missing') return Response.json(result, { status: 404, headers });
  if (result.status === 'withdrawn') return Response.json(result, { status: 410, headers });
  return Response.json(result, { status: 503, headers });
}
