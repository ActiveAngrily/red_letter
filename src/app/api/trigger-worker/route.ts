import { NextResponse } from 'next/server';

export async function POST(request: Request) {
    try {
        const githubPat = process.env.GITHUB_PAT;
        const workerSecretKey = process.env.WORKER_SECRET_KEY;
        const appUrl = process.env.NEXT_PUBLIC_APP_URL || new URL(request.url).origin;

        if (!githubPat) {
            return NextResponse.json({ error: 'GITHUB_PAT is not configured' }, { status: 500 });
        }

        if (!workerSecretKey) {
            return NextResponse.json({ error: 'WORKER_SECRET_KEY is not configured' }, { status: 500 });
        }

        const payload = {
            event_type: 'start-gathering',
            client_payload: {
                publishers: [
                    {
                        id: 'cnn',
                        name: 'CNN',
                        entryPoints: ['https://edition.cnn.com/world'],
                        selectors: {
                            articleLink: 'a[href*="/202"]',
                            title: 'h1',
                            mainContent: '.article__content',
                            paragraphs: 'p.paragraph'
                        }
                    },
                    {
                        id: 'bbc',
                        name: 'BBC News',
                        entryPoints: ['https://www.bbc.com/news/world'],
                        selectors: {
                            articleLink: 'a[href*="/news/articles/"]',
                            title: 'h1',
                            mainContent: 'main',
                            paragraphs: 'p'
                        }
                    },
                    {
                        id: 'aljazeera',
                        name: 'Al Jazeera',
                        entryPoints: ['https://www.aljazeera.com/news/'],
                        selectors: {
                            articleLink: 'a[href^="/news/"]',
                            title: 'h1',
                            mainContent: 'main',
                            paragraphs: 'p'
                        }
                    },
                    {
                        id: 'theguardian',
                        name: 'The Guardian',
                        entryPoints: ['https://www.theguardian.com/world'],
                        selectors: {
                            articleLink: 'a[href*="/world/202"]',
                            title: 'h1',
                            mainContent: 'article',
                            paragraphs: 'p'
                        }
                    },
                    {
                        id: 'reuters',
                        name: 'Reuters',
                        entryPoints: ['https://www.reuters.com/world/'],
                        selectors: {
                            articleLink: 'a[href*="/world/"]',
                            title: 'h1',
                            mainContent: 'article',
                            paragraphs: 'p'
                        }
                    }
                ],
                parameters: {
                    similarityThreshold: 0.80,
                    maxUrlsPerPublisher: 75
                },
                aiWriters: [
                    {
                        id: 'politics',
                        alias: 'Arthur',
                        category: 'Politics & World',
                        systemPrompt: 'You are a seasoned political correspondent for the New York Times. Provide deep, analytical, and authoritative commentary on world events and political developments, maintaining strict objectivity.'
                    },
                    {
                        id: 'tech',
                        alias: 'Ada',
                        category: 'Technology & Science',
                        systemPrompt: 'You are a veteran technology and science reporter for the New York Times. Focus on the factual implications, innovations, and societal impact of new discoveries, with an analytical and precise tone.'
                    },
                    {
                        id: 'business',
                        alias: 'Sterling',
                        category: 'Business & Economy',
                        systemPrompt: 'You are a senior financial analyst for the New York Times. Deliver sharp, market-focused, and authoritative insights into economic trends and business news.'
                    },
                    {
                        id: 'culture',
                        alias: 'Julian',
                        category: 'Arts & Culture',
                        systemPrompt: 'You are an eloquent arts and culture critic for the New York Times. Your writing is narrative-driven, observant, and engaging, capturing the human element of the story.'
                    },
                    {
                        id: 'breaking',
                        alias: 'Elena',
                        category: 'Breaking News',
                        systemPrompt: 'You are a fast-paced wire reporter for the New York Times. Deliver highly factual, objective, and concise breaking news updates without any fluff.'
                    }
                ],
                returnWebhookUrl: `${appUrl}/api/webhooks/worker-results`,
                authKey: workerSecretKey
            }
        };

        const response = await fetch('https://api.github.com/repos/ActiveAngrily/news-aggregator-engine/dispatches', {
            method: 'POST',
            headers: {
                'Accept': 'application/vnd.github.v3+json',
                'Authorization': `token ${githubPat}`,
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(payload)
        });

        if (!response.ok) {
            const errorText = await response.text();
            throw new Error(`GitHub API error: ${response.status} ${response.statusText} - ${errorText}`);
        }

        return NextResponse.json({ success: true, message: 'Worker triggered successfully' });

    } catch (error: any) {
        console.error('Trigger worker error:', error);
        return NextResponse.json({ error: error.message || 'Internal Server Error' }, { status: 500 });
    }
}

export async function GET(request: Request) {
    // Allow GET for easy browser testing / cron jobs if needed
    return POST(request);
}
