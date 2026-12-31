import { getCatchUp } from '@/lib/api';
export const dynamic = 'force-dynamic';
export async function GET() {
  const result = await getCatchUp();
  if (result.status === 'ok')
    return Response.json(result.data, { headers: { 'Cache-Control': 'no-store' } });
  if (result.status === 'empty')
    return new Response(null, { status: 204, headers: { 'Cache-Control': 'no-store' } });
  return Response.json(
    { error: 'Briefing temporarily unavailable' },
    { status: 503, headers: { 'Cache-Control': 'no-store' } },
  );
}
