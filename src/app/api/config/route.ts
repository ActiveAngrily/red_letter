import { NextResponse } from 'next/server';
import payloadData from '@/config/payloadData.json';

export async function GET(request: Request) {
    try {
        const { searchParams } = new URL(request.url);
        const branch = searchParams.get('branch') || 'main';
        
        // If branch=staging is explicitly passed, force staging. Otherwise check Vercel env.
        const isProduction = branch === 'staging' ? false : (branch === 'main' || process.env.VERCEL_ENV === 'production' || process.env.NODE_ENV === 'production');
        
        const allPublishers = payloadData.publishers || [];
        
        // Staging only gets a small subset of publishers
        const targetPublishers = isProduction 
            ? allPublishers 
            : allPublishers.filter((p: any) => ['cnn', 'bbc', 'reuters', 'theguardian', 'aljazeera'].includes(p.id));
            
        const targetBranch = isProduction ? 'main' : 'staging';
        const collectionId = isProduction ? 'articles' : 'articles_staging';
        const maxUrlsPerPublisher = isProduction ? 60 : 5;

        const payload = {
            publishers: targetPublishers,
            parameters: {
                similarityThreshold: 0.82,
                maxUrlsPerPublisher,
                collectionId
            },
            aiWriters: (payloadData as any).aiWriters || [],
            returnWebhookUrl: (payloadData as any).returnWebhookUrl || '',
            authKey: process.env.WORKER_SECRET_KEY || (payloadData as any).authKey || ''
        };

        return NextResponse.json(payload);

    } catch (error: any) {
        console.error('Config API error:', error);
        return NextResponse.json({ error: error.message || 'Internal Server Error' }, { status: 500 });
    }
}