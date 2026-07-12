import { NextResponse } from 'next/server';
import { saveSynthesizedArticle } from '@/lib/server/queries';

export async function POST(request: Request) {
    try {
        const authHeader = request.headers.get('Authorization');
        const workerSecretKey = process.env.WORKER_SECRET_KEY;

        if (!workerSecretKey) {
            console.error('WORKER_SECRET_KEY is not configured');
            return NextResponse.json({ error: 'Server configuration error' }, { status: 500 });
        }

        if (authHeader !== `Bearer ${workerSecretKey}`) {
            console.error('Unauthorized webhook request');
            return NextResponse.json({ error: 'Unauthorized' }, { status: 401 });
        }

        const rawPayload = await request.json();
        const articles = Array.isArray(rawPayload) ? rawPayload : (rawPayload.articles || []);

        if (!Array.isArray(articles)) {
            return NextResponse.json({ error: 'Invalid payload format. Expected an array of articles.' }, { status: 400 });
        }

        console.log(`Received ${articles.length} synthesized articles from worker.`);

        let successCount = 0;
        let failCount = 0;

        for (const article of articles) {
            try {
                const saved = await saveSynthesizedArticle(article);
                if (saved) {
                    successCount++;
                    console.log(`Successfully saved article: ${article.title}`);
                } else {
                    failCount++;
                    console.error(`Failed to save article to database: ${article.title}`);
                }
            } catch (err: any) {
                failCount++;
                console.error(`Error saving article ${article.title}:`, err);
            }
        }

        // Trigger the Chief Editor GitHub Action
        const githubPat = process.env.GITHUB_PAT;
        if (githubPat) {
            try {
                console.log('Triggering Chief Editor GitHub Action...');
                const chiefEditorPayload = {
                    event_type: 'start-chief-editor',
                    client_payload: {}
                };
                const dispatchResponse = await fetch('https://api.github.com/repos/ActiveAngrily/news-aggregator-engine/dispatches', {
                    method: 'POST',
                    headers: {
                        'Accept': 'application/vnd.github.v3+json',
                        'Authorization': `token ${githubPat}`,
                        'Content-Type': 'application/json',
                    },
                    body: JSON.stringify(chiefEditorPayload)
                });
                
                if (!dispatchResponse.ok) {
                    console.error('Failed to trigger Chief Editor:', await dispatchResponse.text());
                } else {
                    console.log('Successfully triggered Chief Editor.');
                }
            } catch (dispatchErr) {
                console.error('Error triggering Chief Editor dispatch:', dispatchErr);
            }
        }

        return NextResponse.json({ 
            success: true, 
            message: `Processed ${articles.length} articles`,
            stats: { successful: successCount, failed: failCount }
        });

    } catch (error: any) {
        console.error('Webhook processing error:', error);
        return NextResponse.json({ error: error.message || 'Internal Server Error' }, { status: 500 });
    }
}
