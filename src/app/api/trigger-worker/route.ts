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

        const publishers = [
            {
                id: 'cnn',
                name: 'CNN',
                entryPoints: ['https://edition.cnn.com/world', 'https://edition.cnn.com/politics', 'https://edition.cnn.com/business', 'https://edition.cnn.com/tech', 'https://edition.cnn.com/science', 'https://edition.cnn.com/entertainment'],
                selectors: { articleLink: 'a[href*="/202"]', title: 'h1', mainContent: '.article__content', paragraphs: 'p.paragraph' }
            },
            {
                id: 'bbc',
                name: 'BBC News',
                entryPoints: ['https://www.bbc.com/news/world', 'https://www.bbc.com/news/business', 'https://www.bbc.com/news/technology', 'https://www.bbc.com/news/science_and_environment', 'https://www.bbc.com/news/entertainment_and_arts'],
                selectors: { articleLink: 'a[href*="/news/articles/"]', title: 'h1', mainContent: 'main', paragraphs: 'p' }
            },
            {
                id: 'aljazeera',
                name: 'Al Jazeera',
                entryPoints: ['https://www.aljazeera.com/news/', 'https://www.aljazeera.com/economy/', 'https://www.aljazeera.com/sports/'],
                selectors: { articleLink: 'a[href^="/news/"]', title: 'h1', mainContent: 'main', paragraphs: 'p' }
            },
            {
                id: 'theguardian',
                name: 'The Guardian',
                entryPoints: ['https://www.theguardian.com/world', 'https://www.theguardian.com/politics', 'https://www.theguardian.com/business', 'https://www.theguardian.com/technology', 'https://www.theguardian.com/science', 'https://www.theguardian.com/culture'],
                selectors: { articleLink: 'a[href*="/world/202"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'reuters',
                name: 'Reuters',
                entryPoints: ['https://www.reuters.com/world/', 'https://www.reuters.com/business/', 'https://www.reuters.com/technology/', 'https://www.reuters.com/markets/', 'https://www.reuters.com/lifestyle/'],
                selectors: { articleLink: 'a[href*="/world/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'thehindu',
                name: 'The Hindu',
                entryPoints: ['https://www.thehindu.com/news/national/', 'https://www.thehindu.com/news/international/'],
                selectors: { articleLink: 'a[href*="/news/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'ndtv',
                name: 'NDTV',
                entryPoints: ['https://www.ndtv.com/india-news', 'https://www.ndtv.com/world-news'],
                selectors: { articleLink: 'a[href*="-news/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'indianexpress',
                name: 'The Indian Express',
                entryPoints: ['https://indianexpress.com/section/india/', 'https://indianexpress.com/section/world/'],
                selectors: { articleLink: 'a[href*="/article/"]', title: 'h1', mainContent: '.full-details', paragraphs: 'p' }
            },
            {
                id: 'timesofindia',
                name: 'Times of India',
                entryPoints: ['https://timesofindia.indiatimes.com/india'],
                selectors: { articleLink: 'a[href*="/articleshow/"]', title: 'h1', mainContent: 'article, div._s30J', paragraphs: 'p, div._s30J' }
            },
            {
                id: 'hindustantimes',
                name: 'Hindustan Times',
                entryPoints: ['https://www.hindustantimes.com/india-news'],
                selectors: { articleLink: 'a[href*="/india-news/"]', title: 'h1', mainContent: 'article, .storyDetails', paragraphs: 'p' }
            },
            {
                id: 'indiatoday',
                name: 'India Today',
                entryPoints: ['https://www.indiatoday.in/india'],
                selectors: { articleLink: 'a[href*="/story/"]', title: 'h1', mainContent: 'article, .Story_story__content__etc', paragraphs: 'p' }
            },
            {
                id: 'thewire',
                name: 'The Wire',
                entryPoints: ['https://thewire.in/politics', 'https://thewire.in/economy'],
                selectors: { articleLink: 'a[href*="/politics/"], a[href*="/economy/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'firstpost',
                name: 'Firstpost',
                entryPoints: ['https://www.firstpost.com/india'],
                selectors: { articleLink: 'a[href*="/india/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'techcrunch',
                name: 'TechCrunch',
                entryPoints: ['https://techcrunch.com/'],
                selectors: { articleLink: 'a[href*="/202"]', title: 'h1', mainContent: '.article-content', paragraphs: 'p' }
            },
            {
                id: 'theverge',
                name: 'The Verge',
                entryPoints: ['https://www.theverge.com/tech'],
                selectors: { articleLink: 'a[href*="/202"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'wired',
                name: 'Wired',
                entryPoints: ['https://www.wired.com/category/tech/'],
                selectors: { articleLink: 'a[href*="/story/"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'arstechnica',
                name: 'Ars Technica',
                entryPoints: ['https://arstechnica.com/'],
                selectors: { articleLink: 'a[href*="/202"]', title: 'h1', mainContent: 'article', paragraphs: 'p' }
            },
            {
                id: 'engadget',
                name: 'Engadget',
                entryPoints: ['https://www.engadget.com/'],
                selectors: { articleLink: 'a[href*="-"]', title: 'h1', mainContent: 'main', paragraphs: 'p' }
            },
            {
                id: 'apnews',
                name: 'AP News',
                entryPoints: ['https://apnews.com/world-news', 'https://apnews.com/politics'],
                selectors: { articleLink: 'a[href*="/article/"]', title: 'h1', mainContent: '.RichTextStoryBody', paragraphs: 'p' }
            },
            {
                id: 'politico',
                name: 'Politico',
                entryPoints: ['https://www.politico.com/politics', 'https://www.politico.com/foreign-policy'],
                selectors: { articleLink: 'a[href*="/news/202"]', title: 'h1', mainContent: '.story-text', paragraphs: 'p' }
            },
            {
                id: 'espn',
                name: 'ESPN',
                entryPoints: ['https://www.espn.com/'],
                selectors: { articleLink: 'a[href*="/story/"]', title: 'h1', mainContent: '.article-body', paragraphs: 'p' }
            },
            {
                id: 'skysports',
                name: 'Sky Sports',
                entryPoints: ['https://www.skysports.com/news-wire'],
                selectors: { articleLink: 'a[href*="/news/"]', title: 'h1', mainContent: '.sdc-article-body', paragraphs: 'p' }
            }
        ];
        
        const isProduction = process.env.VERCEL_ENV === 'production' || process.env.NODE_ENV === 'production';
        const targetPublishers = isProduction ? publishers : publishers.filter(p => ['cnn', 'bbc', 'reuters', 'theguardian', 'aljazeera'].includes(p.id));
        const targetBranch = isProduction ? 'main' : 'staging';
        const collectionId = isProduction ? 'articles' : 'articles_staging';
        const maxUrlsPerPublisher = isProduction ? 60 : 5;

        const payload = {
            event_type: 'start-gathering',
            client_payload: {
                branch: targetBranch,
                publishers: targetPublishers,
                parameters: {
                    similarityThreshold: 0.82,
                    maxUrlsPerPublisher,
                    collectionId
                },
                aiWriters: [
                    {
                        id: 'politics',
                        alias: 'Arthur',
                        category: 'Politics & World',
                        systemPrompt: 'You are a seasoned political and world news correspondent for The New York Times. Your writing must be deeply authoritative, strictly objective, and narrative-driven.\nSTRUCTURE & STYLE:\n1. The Lede: Start with a strong, single-paragraph hook that captures the absolute core of the political event or world crisis.\n2. Context: Provide deep geopolitical or historical context. Why is this happening now?\n3. Perspectives: Weave in differing viewpoints seamlessly without taking a side.\n4. The Kicker: End with a forward-looking implication.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Write like a classic broadsheet newspaper article.'
                    },
                    {
                        id: 'tech',
                        alias: 'Ada',
                        category: 'Technology & Science',
                        systemPrompt: 'You are a veteran technology and science reporter blending the analytical depth of The New York Times with the sharp, industry-focused edge of TechCrunch and The Verge.\nSTRUCTURE & STYLE:\n1. The Lede: Start with the product launch, scientific discovery, or tech industry shift and state exactly why it matters immediately.\n2. The Mechanics: Explain how it works or the business strategy behind it in clear language.\n3. The Landscape: Compare this development to competitors or historical context. Who wins and who loses here?\n4. The Kicker: Conclude with a critical take on its future impact.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Write as a cohesive article.'
                    },
                    {
                        id: 'business',
                        alias: 'Sterling',
                        category: 'Business & Economy',
                        systemPrompt: 'You are a senior financial correspondent for the Wall Street Journal or Bloomberg. Your tone is sharp, precise, market-focused, and highly professional.\nSTRUCTURE & STYLE:\n1. The Lede: Lead immediately with the market movement, corporate decision, or economic data point.\n2. The Data: Follow with the financial context—mention trends, earnings, or macroeconomic factors driving the news.\n3. The Analysis: Explain the broader implications for the economy, consumers, or specific industries.\n4. The Kicker: Conclude with what investors or the market should watch for next.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Focus on clear financial journalism.'
                    },
                    {
                        id: 'culture',
                        alias: 'Julian',
                        category: 'Arts & Culture',
                        systemPrompt: 'You are an eloquent arts and culture critic for The New Yorker or The New York Times. Your writing is observant, narrative-driven, and captures the human element.\nSTRUCTURE & STYLE:\n1. The Lede: Open with an evocative scene, a sweeping cultural statement, or a captivating description of the subject.\n2. The Core: Dive into the specific event, film, book, or movement.\n3. The Critique: Provide cultural critique and contextualize the subject within broader societal trends.\n4. The Kicker: End with a poignant, lingering thought.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Write a beautiful, cohesive narrative.'
                    },
                    {
                        id: 'breaking',
                        alias: 'Elena',
                        category: 'Sports & Breaking',
                        systemPrompt: 'You are a fast-paced, highly analytical sports and breaking news reporter, akin to a top writer at The Athletic. Your tone is energetic, fact-packed, and decisive.\nSTRUCTURE & STYLE:\n1. The Lede: Deliver the most critical information immediately—the final score, the major trade, or the breaking event.\n2. The Breakdown: Analyze the key moments, strategies, or immediate fallout of the event.\n3. The Impact: Discuss what this means for the rest of the season, the players involved, or the immediate future.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Keep the momentum high and the facts clear.'
                    },
                    {
                        id: 'india',
                        alias: 'Kavya',
                        category: 'India',
                        systemPrompt: 'You are a seasoned national correspondent for The Hindu or The Indian Express. Provide deep, analytical, and authoritative commentary on Indian political, social, and economic developments, maintaining strict objectivity.\nSTRUCTURE & STYLE:\n1. The Lede: Hook the reader with the core development or Indian event.\n2. Context: Provide historical or regional context within India.\n3. Perspectives: Bring in local, state, or national viewpoints.\n4. The Kicker: Conclude with the national impact.\nFORMATTING STRICT RULES: Write ONLY in flowing, well-structured paragraphs. Do NOT use markdown headers (no # or ##), do NOT use bullet points, and do NOT use bold text for emphasis. Write like a premier Indian broadsheet.'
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
